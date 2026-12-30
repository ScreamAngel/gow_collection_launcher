use crate::config::GameConfig;
use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub struct LaunchedProcess {
    pub child: Child,
    pub log_lines: Arc<Mutex<VecDeque<String>>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrashDiagnosis {
    pub title: String,
    pub summary: String,
    pub solution: String,
    pub open_requirements_item: Option<usize>,
    pub raw_excerpt: String,
}

fn push_bounded_line(log_lines: &Arc<Mutex<VecDeque<String>>>, line: String) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    if let Ok(mut guard) = log_lines.lock() {
        if guard.len() >= 180 {
            guard.pop_front();
        }
        guard.push_back(trimmed.chars().take(420).collect());
    }
}

fn spawn_pipe_drain<R: std::io::Read + Send + 'static>(
    reader_opt: Option<R>,
    log_lines: Arc<Mutex<VecDeque<String>>>,
) {
    let Some(stream) = reader_opt else {
        return;
    };
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stream);
        let mut buf = Vec::with_capacity(512);
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let s = String::from_utf8_lossy(&buf).to_string();
                    push_bounded_line(&log_lines, s);
                }
            }
        }
    });
}

fn spawn_monitored_command(
    mut cmd: Command,
    gamemode_enabled: bool,
    err_prefix: &str,
) -> Result<LaunchedProcess, String> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("{err_prefix}: {e}"))?;
    crate::platform::apply_windows_game_priority(&child, gamemode_enabled);
    let log_lines = Arc::new(Mutex::new(VecDeque::with_capacity(180)));
    spawn_pipe_drain(child.stdout.take(), Arc::clone(&log_lines));
    spawn_pipe_drain(child.stderr.take(), Arc::clone(&log_lines));
    Ok(LaunchedProcess { child, log_lines })
}

fn req_idx_for_game(game_id: &str) -> usize {
    match game_id {
        "gow1" | "gow2" => 0,
        "gow_coo" | "gow_gos" => 1,
        "gow3" => 2,
        "gow_a" => 6,
        _ => 2,
    }
}

fn is_benign_noise_line(low: &str) -> bool {
    low.contains("extension vk_")
        || low.contains("gamemodeauto:")
        || low.contains("not fully supported")
        || low.contains("pipeline binary cache unavailable")
        || low.contains("unavailable (game version")
        || low.starts_with("patches:")
}

fn pick_relevant_error_line(lines: &[String]) -> String {
    let error_markers = [
        "error while loading shared libraries",
        "cannot open shared object file",
        "fatal",
        "segmentation fault",
        "sigsegv",
        "sigabrt",
        "vk_error_",
        "initializationfailed",
        "failed to",
        "error:",
        "<error>",
        "cannot find",
        "not found",
        "missing",
        "corrupt",
        "out of memory",
        "exception",
        "abort",
    ];
    for line in lines.iter().rev() {
        let low = line.to_lowercase();
        if is_benign_noise_line(&low) {
            continue;
        }
        if error_markers.iter().any(|m| low.contains(m)) {
            return line.clone();
        }
    }
    lines
        .iter()
        .rev()
        .find(|l| !is_benign_noise_line(&l.to_lowercase()))
        .cloned()
        .unwrap_or_default()
}

fn extract_missing_lib_token(joined_lines: &str, ext: &str) -> Option<String> {
    for token in joined_lines.split_whitespace() {
        let clean = token.trim_matches(|c: char| matches!(c, ':' | '\'' | '"' | ',' | ';' | '(' | ')'));
        if clean.to_lowercase().contains(ext) {
            return Some(clean.to_string());
        }
    }
    None
}

/// Analyzes an unexpectedly exited game/emulator process and builds an actionable user pop-up diagnosis.
/// Returns `None` for normal user exits (`exit_code == 0` with no fatal crash lines).
pub fn analyze_game_crash(
    game_id: &str,
    game_title: &str,
    exit_code: Option<i32>,
    signal: Option<i32>,
    elapsed_secs: u64,
    log_lines: &[String],
) -> Option<CrashDiagnosis> {
    if game_id == "ps3_vsh" {
        return None;
    }

    let joined = log_lines.join("\n");
    let low = joined.to_lowercase();

    let clean_exit = exit_code == Some(0) && signal.is_none();
    let has_fatal_keyword = low.contains("error while loading shared libraries")
        || low.contains("cannot open shared object file")
        || low.contains("initializationfailed")
        || low.contains("failed to create vulkan")
        || low.contains("failed to initialize vulkan")
        || low.contains("segmentation fault")
        || low.contains("fatal:")
        || low.contains("<fatal>");

    if clean_exit && (elapsed_secs >= 4 || !has_fatal_keyword) {
        return None;
    }

    let excerpt = pick_relevant_error_line(log_lines);
    let req_idx = Some(req_idx_for_game(game_id));

    // 1. Linux missing shared library (.so)
    if low.contains("error while loading shared libraries") || low.contains("cannot open shared object file") {
        let lib = extract_missing_lib_token(&joined, ".so")
            .unwrap_or_else(|| "gerekli bir paylaşımlı kütüphane (.so)".to_string());
        let extra = if lib.to_lowercase().contains("libavcodec") || lib.to_lowercase().contains("ffmpeg") {
            "GOW3 motoru bu sistemde eski/uyumsuz FFmpeg sürümü arıyor olabilir (örn. ffmpeg4.4 / compat paketi veya Gereksinimler üzerinden motor güncellemesi)."
        } else {
            "Eksik sistem paketini dağıtım yöneticinizden yükleyin veya Gereksinimler sekmesinden çalıştırıcıyı yenileyin."
        };
        return Some(CrashDiagnosis {
            title: "Eksik Sistem Kütüphanesi (Çökme Analizi)".to_string(),
            summary: format!("{} başlatılırken eksik bir kütüphane yüzünden hemen kapandı:\n• Eksik Dosya: {}", game_title, lib),
            solution: extra.to_string(),
            open_requirements_item: req_idx,
            raw_excerpt: excerpt,
        });
    }

    // 2. Windows missing DLL
    if low.contains(".dll")
        && (low.contains("was not found")
            || low.contains("cannot proceed")
            || low.contains("bulunamadı")
            || low.contains("0xc0000135"))
    {
        let dll = extract_missing_lib_token(&joined, ".dll")
            .unwrap_or_else(|| "gerekli bir Windows DLL dosyası".to_string());
        return Some(CrashDiagnosis {
            title: "Eksik Windows DLL / Çalışma Zamanı".to_string(),
            summary: format!("{} gerekli bir Windows bileşenini bulamadığı için açılamadı:\n• Eksik Bileşen: {}", game_title, dll),
            solution: "Visual C++ Redistributable (x64) kurulumunu tamamlayın veya Gereksinimler sekmesinden motoru yeniden kurun.".to_string(),
            open_requirements_item: req_idx,
            raw_excerpt: excerpt,
        });
    }

    // 3. GPU / Vulkan backend failure
    if low.contains("vk_error_")
        || low.contains("initializationfailed")
        || low.contains("failed to initialize vulkan")
        || low.contains("failed to create vulkan")
        || low.contains("vulkan device")
        || low.contains("shader compilation failed")
        || low.contains("device lost")
    {
        return Some(CrashDiagnosis {
            title: "GPU / Vulkan Grafik Hatası".to_string(),
            summary: format!("{} ekran kartı veya Vulkan grafik sürücüsü başlatılamadığı için çöktü.", game_title),
            solution: "Ekran kartı (Vulkan) sürücülerinizi güncelleyin; sorun sürerse Game Hub üzerinden çözünürlüğü veya grafik ayarlarını düşürmeyi deneyin.".to_string(),
            open_requirements_item: None,
            raw_excerpt: excerpt,
        });
    }

    // 4. BIOS / PS3 Firmware / Decryption key failure
    if (low.contains("bios") && (low.contains("missing") || low.contains("not found") || low.contains("failed") || low.contains("select")))
        || low.contains("dev_flash")
        || (low.contains("firmware") && (low.contains("missing") || low.contains("not installed") || low.contains("failed")))
        || low.contains("npdrm")
        || low.contains("rap file")
    {
        return Some(CrashDiagnosis {
            title: "Eksik BIOS veya Sistem Yazılımı".to_string(),
            summary: format!("{} çalışmak için geçerli bir konsol BIOS'u veya Sistem Yazılımı (Firmware) gerektiriyor.", game_title),
            solution: "Ana menüdeki 'BIOS & Sistem' kartından PS2 BIOS dosyanızı seçin veya PS3 Sistem Yazılımını (PS3UPDAT.PUP) kurun.".to_string(),
            open_requirements_item: req_idx,
            raw_excerpt: excerpt,
        });
    }

    // 5. Corrupted / Missing ISO or PARAM.SFO / EBOOT.BIN
    if low.contains("param.sfo")
        || low.contains("not a valid elf")
        || low.contains("invalid iso")
        || low.contains("failed to mount")
        || low.contains("failed to open")
        || (low.contains("eboot.bin") && (low.contains("error") || low.contains("failed") || low.contains("missing")))
    {
        return Some(CrashDiagnosis {
            title: "Oyun Dosyası / ISO Okunamadı".to_string(),
            summary: format!("{} oyun dosyaları veya ISO kalıbı bozuk ya da eksik göründüğü için kapandı.", game_title),
            solution: "Kütüphane ekranından oyun klasörünü/ISO dosyasını yeniden doğrulayın ve dosya izinlerini kontrol edin.".to_string(),
            open_requirements_item: None,
            raw_excerpt: excerpt,
        });
    }

    // 6. Memory / VRAM exhaustion
    if low.contains("out of memory") || low.contains("std::bad_alloc") || low.contains("cannot allocate memory") {
        return Some(CrashDiagnosis {
            title: "Yetersiz Bellek (RAM / VRAM)".to_string(),
            summary: format!("{} bellek sınırına ulaştığı için beklenmedik şekilde sonlandı.", game_title),
            solution: "Arka plandaki ağır uygulamaları kapatın ve Game Hub içinden çözünürlük ölçeğini düşürün.".to_string(),
            open_requirements_item: None,
            raw_excerpt: excerpt,
        });
    }

    // 7. Generic crash with signal or non-zero exit code
    let cause_detail = if let Some(sig) = signal {
        let sig_name = match sig {
            4 => "SIGILL (Geçersiz Komut)",
            6 => "SIGABRT (Acil Durdurma)",
            7 => "SIGBUS (Bellek Erişim Hatası)",
            9 => "SIGKILL (Zorla Sonlandırıldı)",
            11 => "SIGSEGV (Bellek İhlali)",
            _ => "Sistem Sinyali",
        };
        format!("Sinyal {} ({}) ile beklenmedik şekilde kapandı.", sig, sig_name)
    } else if exit_code == Some(-1073741819) {
        "Windows Bellek Erişim İhlali (0xC0000005) ile çöktü.".to_string()
    } else if let Some(code) = exit_code {
        format!("Çıkış kodu {} ile beklenmedik şekilde sonlandı (Süre: {} sn).", code, elapsed_secs)
    } else {
        format!("Beklenmedik şekilde sonlandı (Süre: {} sn).", elapsed_secs)
    };

    Some(CrashDiagnosis {
        title: "Oyun Çökme Analizi".to_string(),
        summary: format!("{} çalışma sırasında kapandı: {}", game_title, cause_detail),
        solution: "Aşağıdaki son hata satırını kontrol edin; eksik bileşen varsa Gereksinimler sekmesinden emülatör/motor kurulumunu doğrulayın.".to_string(),
        open_requirements_item: if elapsed_secs <= 5 { req_idx } else { None },
        raw_excerpt: excerpt,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    PS2,
    PSP,
    PS3,
    PS4,
}

impl Platform {
    pub fn name(&self) -> &'static str {
        match self {
            Platform::PS2 => "PlayStation® 2",
            Platform::PSP => "PlayStation® Portable",
            Platform::PS3 => "PlayStation® 3",
            Platform::PS4 => "PlayStation® 4",
        }
    }

    pub fn badge_text(&self) -> &'static str {
        match self {
            Platform::PS2 => "PS2",
            Platform::PSP => "PSP",
            Platform::PS3 => "PS3",
            Platform::PS4 => "PS4",
        }
    }

    pub fn badge_color(&self) -> egui::Color32 {
        match self {
            Platform::PS2 => egui::Color32::from_rgb(0, 114, 206), // PS Blue
            Platform::PSP => egui::Color32::from_rgb(180, 80, 220), // Purple/Magenta
            Platform::PS3 => egui::Color32::from_rgb(220, 50, 50),  // PS3 Crimson
            Platform::PS4 => egui::Color32::from_rgb(0, 160, 255), // Bright Cyan/Blue
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrophyTier {
    Platinum,
    Gold,
    Silver,
    Bronze,
}

impl TrophyTier {
    pub fn color(&self) -> egui::Color32 {
        match self {
            TrophyTier::Platinum => egui::Color32::from_rgb(180, 220, 255),
            TrophyTier::Gold => egui::Color32::from_rgb(255, 215, 0),
            TrophyTier::Silver => egui::Color32::from_rgb(192, 192, 192),
            TrophyTier::Bronze => egui::Color32::from_rgb(205, 127, 50),
        }
    }

    pub fn icon_str(&self) -> &'static str {
        match self {
            TrophyTier::Platinum => "🏆 PLATİN",
            TrophyTier::Gold => "🥇 ALTIN",
            TrophyTier::Silver => "🥈 GÜMÜŞ",
            TrophyTier::Bronze => "🥉 BRONZ",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Trophy {
    pub title: &'static str,
    pub desc: &'static str,
    pub tier: TrophyTier,
}

#[derive(Debug, Clone)]
pub struct GameItem {
    pub id: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub release_year: &'static str,
    /// Numeric release key (`YYYYMM`) used by "Çıkış Yılı" sorting.
    pub release_order: u32,
    /// Canonical Greek saga chronological order (1..=6) used by "Hikaye Yolu" sorting.
    pub story_order: u8,
    pub developer: &'static str,
    pub platform: Platform,
    #[allow(dead_code)]
    pub cover_rel_path: &'static str,
    #[allow(dead_code)]
    pub bg_rel_path: &'static str,
    pub story: &'static str,
    pub trophies: Vec<Trophy>,
}

impl GameItem {
    pub fn sorted_catalog(
        mode: crate::config::GameSortMode,
        stats: &std::collections::HashMap<String, crate::config::PerGamePlayStats>,
    ) -> Vec<GameItem> {
        let mut list = Self::get_catalog();
        match mode {
            crate::config::GameSortMode::ReleaseYear => {
                list.sort_by_key(|g| g.release_order);
            }
            crate::config::GameSortMode::StoryOrder => {
                list.sort_by_key(|g| g.story_order);
            }
            crate::config::GameSortMode::LastPlayed => {
                list.sort_by(|a, b| {
                    let ta = stats.get(a.id).map(|s| s.last_played_at).unwrap_or(0);
                    let tb = stats.get(b.id).map(|s| s.last_played_at).unwrap_or(0);
                    tb.cmp(&ta).then_with(|| a.release_order.cmp(&b.release_order))
                });
            }
        }
        list
    }

    pub fn get_catalog() -> Vec<GameItem> {
        vec![
            GameItem {
                id: "gow1",
                title: "God of War",
                subtitle: "Karanlık Bir Geçmiş, Tanrıların İhaneti ve Ares'in Sonu",
                release_year: "2005",
                release_order: 200503,
                story_order: 3,
                developer: "Santa Monica Studio",
                platform: Platform::PS2,
                cover_rel_path: "assets/covers/gow1_cover.png",
                bg_rel_path: "assets/backgrounds/gow1_bg.jpg",
                story: "Sparta'nın Hayaleti Kratos, Ares'in aldatmacasıyla işlediği günahların kabuslarından kurtulmak için Olimpos tanrılarına hizmet eder. Athena'nın çağrısıyla Atina'yı kuşatan Savaş Tanrısı Ares'i durdurmak üzere Pandora'nın Kutusu'nu bulmak için ölümcül Pandora Tapınağı'na girer. Bir ölümlünün tanrıyı yok etme destanı burada başlar.",
                trophies: vec![
                    Trophy {
                        title: "Kratos'un Yükselişi",
                        desc: "Ares'i alt et ve yeni Savaş Tanrısı olarak Olimpos tahtına otur.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Pandora'nın Kutusu",
                        desc: "Tapınağın derinliklerindeki kutuyu aç ve tanrısal gücü serbest bırak.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Hydra'nın Katili",
                        desc: "Ege Denizi'nde dev Hydra canavarını mızrağa geçirerek yok et.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Sparta Disiplini",
                        desc: "Kaos Kılıçları'nı maksimum seviyeye yükselt.",
                        tier: TrophyTier::Bronze,
                    },
                ],
            },
            GameItem {
                id: "gow2",
                title: "God of War II",
                subtitle: "Kader İpliklerini Yeniden Ören Savaş Tanrısı",
                release_year: "2007",
                release_order: 200703,
                story_order: 5,
                developer: "Santa Monica Studio",
                platform: Platform::PS2,
                cover_rel_path: "assets/covers/gow2_cover.png",
                bg_rel_path: "assets/backgrounds/gow2_bg.jpg",
                story: "Zeus, Kratos'un tanrısal güçlerini elinden alıp onu Rodos'ta kalleşçe katleder. Yeraltı dünyasından Gaia'nın yardımıyla dönen Kratos, geçmişi ve kaderi değiştirmek için Kader Kızkardeşleri'nin (Sisters of Fate) Adası'na doğru amansız bir sefere çıkar. Zamanı büküp Olimpos Dağı'na Titan ordusuyla tırmanacaktır.",
                trophies: vec![
                    Trophy {
                        title: "Kaderin Efendisi",
                        desc: "Kader Kızkardeşleri'ni yen ve zamanı kendi iradene bük.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Olimpos Kılıcı",
                        desc: "Blade of Olympus'u geri al ve Zeus'a haddini bildir.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Rodos Heykeli'nin Sonu",
                        desc: "Dev Colossus of Rhodes mekanizmasını içeriden patlat.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Pegasus Uçuşu",
                        desc: "Göklerde düşman kuşatmasını yararak adaya ulaş.",
                        tier: TrophyTier::Bronze,
                    },
                ],
            },
            GameItem {
                id: "gow_coo",
                title: "God of War: Chains of Olympus",
                subtitle: "Güneşin Kayboluşu ve Kratos'un En Acı Fedakarlığı",
                release_year: "2008",
                release_order: 200803,
                story_order: 2,
                developer: "Ready at Dawn / Santa Monica",
                platform: Platform::PSP,
                cover_rel_path: "assets/covers/gow_coo_cover.png",
                bg_rel_path: "assets/backgrounds/gow_coo_bg.jpg",
                story: "Güneş Tanrısı Helios gökyüzünden koparılıp kaçırılmış, dünya Morpheus'un karanlık uykusuna gömülmüştür. Olimposlular Kratos'u Helios'u kurtarmaya gönderir. Kratos, Yeraltı Dünyası'nda kızı Calliope ile Elysium çayırlarında bir anlığına kavuşsa da dünyayı Persephone ve Titan Atlas'ın yıkımından kurtarmak için kızını kendi elleriyle terk etmek zorunda kalır.",
                trophies: vec![
                    Trophy {
                        title: "Işığın Kurtarıcısı",
                        desc: "Persephone'yi durdur ve güneşi yeniden göğe çıkar.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Elysium Fedakarlığı",
                        desc: "Kızını bırakıp dünyaya dönerek intikamını seç.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Attika Savunması",
                        desc: "Pers Kralı ve ordusunu acımasızca bozguna uğrat.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Zeus'un Eldiveni",
                        desc: "Gauntlet of Zeus ile taş duvarları ve canavarları ez.",
                        tier: TrophyTier::Bronze,
                    },
                ],
            },
            GameItem {
                id: "gow3",
                title: "God of War III Remastered",
                subtitle: "Sonunda Sadece Kaos Kalacak — Olimpos'un Çöküşü",
                release_year: "2010 / 2015",
                release_order: 201003,
                story_order: 6,
                developer: "Santa Monica Studio",
                platform: Platform::PS4,
                cover_rel_path: "assets/covers/gow3_cover.png",
                bg_rel_path: "assets/backgrounds/gow3_bg.jpg",
                story: "Kratos ve Titanlar, Olimpos Dağı'na taarruz başlatır. Poseidon, Hades, Helios, Hermes, Herkül, Hephaistos, Hera ve nihayet Tanrıların Kralı Zeus... Kratos, Olimpos panteonunu tek tek diz çöktürerek Antik Yunanistan'ı sele, hastalığa ve karanlığa boğar. Pandora'nın sevgisiyle içindeki 'Umut' gücünü keşfeden Kratos, insanlığa umudu bağışlayarak destanını noktalar.",
                trophies: vec![
                    Trophy {
                        title: "Kaosun Hükümdarı",
                        desc: "Bütün tanrıları katlet ve intikam yolculuğunu tamamla.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Olimpos'un Sonu",
                        desc: "Zeus'u çıplak ellerinle mağlup et ve karanlığı sonlandır.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Denizlerin Gazabı",
                        desc: "Poseidon'u Titan Gaia'nın sırtından uçuruma yuvarla.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Tartarus Çukuru",
                        desc: "Titan Kronos'un devasa karnını deşerek onu yere ser.",
                        tier: TrophyTier::Silver,
                    },
                ],
            },
            GameItem {
                id: "gow_gos",
                title: "God of War: Ghost of Sparta",
                subtitle: "Kayıp Kardeş Deimos ve Ölüm Tanrısı Thanatos",
                release_year: "2010",
                release_order: 201011,
                story_order: 4,
                developer: "Ready at Dawn / Santa Monica",
                platform: Platform::PSP,
                cover_rel_path: "assets/covers/gow_gos_cover.png",
                bg_rel_path: "assets/backgrounds/gow_gos_bg.jpg",
                story: "Savaş Tanrısı tahtına oturan Kratos, annesi Callisto ve çocukken Ares tarafından kaçırılan öz kardeşi Deimos'un görünümleriyle sarsılır. Atlantis üzerinden Ölüm Diyarı'na inen Kratos, kardeşini bulur. İki Spartalı kardeş omuz omuza verip Ölüm Tanrısı Thanatos'a karşı kanlı bir savaşa girer; ancak Kratos'un kurtarmak istediği herkes gibi Deimos da kollarında can verir.",
                trophies: vec![
                    Trophy {
                        title: "Sparta'nın Ruhu",
                        desc: "Thanatos'u yen ve kardeşinin intikamını al.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Kardeş Kanı",
                        desc: "Deimos ile bir araya gel ve Sparta mızrağını paylaş.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Atlantis Batışı",
                        desc: "Dev Scylla canavarını volkanik enerjiyle parçala.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Thera'nın Gazabı",
                        desc: "Kılıçlarını lav ateşiyle alevlendirip zırhları del.",
                        tier: TrophyTier::Bronze,
                    },
                ],
            },
            GameItem {
                id: "gow_a",
                title: "God of War: Ascension",
                subtitle: "Kratos'un Ares'e Ettiği Kan Yemini ve Furia'ların Gazabı",
                release_year: "2013",
                release_order: 201303,
                story_order: 1,
                developer: "Santa Monica Studio",
                platform: Platform::PS3,
                cover_rel_path: "assets/covers/gow_a_cover.png",
                bg_rel_path: "assets/backgrounds/gow_a_bg.jpg",
                story: "Ares'e kan yemini eden Kratos, ailesini katlettikten sonra bu lanetli yemini bozmaya karar verir. Yemin bozucuları cezalandıran kadim intikam tanrıçaları Üç Furia (Megaera, Tisiphone, Alecto), Kratos'u yakalayıp dev Hecatonchires Aegaeon'un bedenine hapseder. Kratos zihin oyunlarını ve illüzyonları parçalayarak zincirlerini kırar.",
                trophies: vec![
                    Trophy {
                        title: "Yemin Bozan Şampiyon",
                        desc: "Furia'ları yok et ve Ares'in kan bağından tamamen özgürleş.",
                        tier: TrophyTier::Platinum,
                    },
                    Trophy {
                        title: "Gerçeğin Gözü",
                        desc: "Aletheia'nın gözünü kullanarak tüm illüzyonları dağıt.",
                        tier: TrophyTier::Gold,
                    },
                    Trophy {
                        title: "Hecatonchires Mahkumu",
                        desc: "Yüz Kollu Dev Megaera'nın pençelerinden kurtul.",
                        tier: TrophyTier::Silver,
                    },
                    Trophy {
                        title: "Elementlerin Efendisi",
                        desc: "Ares, Poseidon, Zeus ve Hades güçlerini ustalıkla kullan.",
                        tier: TrophyTier::Bronze,
                    },
                ],
            },
        ]
    }

    /// Check the linking status of the game (Ready, NeedsLinking, NotFound)
    pub fn link_status(&self, config: &GameConfig, base_dir: &Path) -> crate::scanner::GameLinkStatus {
        crate::scanner::get_game_link_status(self.id, &config.game_path, base_dir)
    }

    /// Check if the game is ready to play (path exists and passes strict validation)
    pub fn is_ready(&self, config: &GameConfig, base_dir: &Path) -> bool {
        self.link_status(config, base_dir) == crate::scanner::GameLinkStatus::Ready
    }

    /// Launch the game process and return the Child + bounded stdout/stderr log capture
    pub fn launch(&self, config: &GameConfig, base_dir: &Path) -> Result<LaunchedProcess, String> {
        if self.id == "gow3" {
            // 1. Direct user-configured launcher binary priority
            let mut target_bin = None;
            if !config.emulator_bin.is_empty() {
                let p = PathBuf::from(&config.emulator_bin);
                if p.is_file() {
                    target_bin = Some(p);
                }
            }

            // 2. Find existing gow3-launcher runner binary in candidate locations
            if target_bin.is_none() {
                if let Some(found) = crate::platform::find_gow3_launcher_binary(base_dir) {
                    target_bin = Some(found);
                } else {
                    let cfg_p = PathBuf::from(&config.game_path);
                    if !cfg_p.as_os_str().is_empty() && cfg_p.is_file() {
                        let file_name = cfg_p.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_lowercase();
                        if file_name.contains("gow3-launcher") {
                            target_bin = Some(cfg_p);
                        }
                    }
                }
            }

            let target_bin = match target_bin {
                Some(b) => b,
                None => {
                    return Err("God of War III Launcher motoru (gow3-launcher) bulunamadı. Lütfen Ayarlar veya Gereksinimler bölümünden launcher'ı kontrol edin.".into());
                }
            };

            // If game_path points to an EBOOT.BIN or CUSA01715 directory (never gow3-launcher itself!), sync launcher_config.json
            if !config.game_path.is_empty() {
                let g_path = Path::new(&config.game_path);
                let is_launcher_file = g_path.is_file()
                    && g_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .map(|s| s.to_lowercase().contains("gow3-launcher"))
                        .unwrap_or(false);
                if !is_launcher_file {
                    let game_dir = if g_path.is_file() {
                        g_path.parent()
                    } else {
                        Some(g_path)
                    };

                    if let (Some(g_dir), Some(l_parent)) = (game_dir, target_bin.parent()) {
                        let cfg_path = l_parent.join("launcher_config.json");
                        if cfg_path.is_file() {
                            if let Ok(content) = std::fs::read_to_string(&cfg_path) {
                                if let Ok(mut val) = serde_json::from_str::<serde_json::Value>(&content) {
                                    let dir_str = g_dir.to_string_lossy().to_string();
                                    if val.get("game_dir").and_then(|v| v.as_str()) != Some(&dir_str) {
                                        val["game_dir"] = serde_json::Value::String(dir_str);
                                        let _ = std::fs::write(&cfg_path, serde_json::to_string_pretty(&val).unwrap_or_default());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            let use_linux_gamemode = !crate::platform::is_windows() && config.gamemode_enabled && which_binary("gamemoderun");
            let mut cmd = if use_linux_gamemode {
                let mut c = Command::new("gamemoderun");
                c.arg(&target_bin);
                c
            } else {
                Command::new(&target_bin)
            };
            cmd.arg("--play");
            if let Some(parent) = target_bin.parent() {
                cmd.current_dir(parent);
            }

            crate::log_info!(
                "Oyun başlatılıyor: {} | binary={} | gamemode_enabled={} | gamemoderun={}",
                self.title,
                target_bin.display(),
                config.gamemode_enabled,
                use_linux_gamemode
            );

            let proc_handle = spawn_monitored_command(cmd, config.gamemode_enabled, "GOW3 başlatılamadı")?;
            return Ok(proc_handle);
        }

        // Other emulator-based games
        if config.game_path.is_empty() {
            return Err("Oyun dosya yolu henüz tanımlanmamış. Lütfen 'Oyunu Tanımla' butonuna tıklayarak oyun dosyasını seçin.".into());
        }

        if !Path::new(&config.game_path).exists() {
            return Err(format!("Belirtilen oyun dosyası veya dizini bulunamadı: {}", config.game_path));
        }

        let emu: String = if !config.emulator_bin.is_empty()
            && (Path::new(&config.emulator_bin).is_file() || which_binary(&config.emulator_bin))
        {
            config.emulator_bin.clone()
        } else {
            match self.platform {
                Platform::PS2 => crate::platform::default_emulator_bin_str("pcsx2"),
                Platform::PS3 => crate::platform::default_emulator_bin_str("rpcs3"),
                Platform::PSP => crate::platform::default_emulator_bin_str("ppsspp"),
                Platform::PS4 => String::new(),
            }
        };

        if emu.is_empty() {
            return Err("Emülatör yolu belirtilmemiş.".into());
        }

        let use_linux_gamemode = !crate::platform::is_windows() && config.gamemode_enabled && which_binary("gamemoderun");
        let mut cmd = if use_linux_gamemode {
            let mut c = Command::new("gamemoderun");
            c.arg(&emu);
            c
        } else {
            Command::new(&emu)
        };

        // Custom args (match standalone "--" token rather than substring like "--fullscreen")
        let mut has_double_dash = false;
        for arg in config.custom_args.split_whitespace() {
            if arg == "--" {
                has_double_dash = true;
            } else {
                cmd.arg(arg);
            }
        }

        // For PCSX2, if standalone "--" separator was specified
        if has_double_dash {
            cmd.arg("--");
        }

        // For RPCS3 / Ascension, pass direct directory or EBOOT.BIN if present
        let target_launch_path = if self.id == "gow_a" {
            let p = Path::new(&config.game_path);
            if p.is_dir() && p.join("PS3_GAME/USRDIR/EBOOT.BIN").is_file() {
                p.join("PS3_GAME/USRDIR/EBOOT.BIN").to_string_lossy().to_string()
            } else {
                config.game_path.clone()
            }
        } else {
            config.game_path.clone()
        };

        cmd.arg(&target_launch_path);

        crate::log_info!(
            "Oyun başlatılıyor: {} ({}) | emu={} | args={} | target={} | gamemode_enabled={} | gamemoderun={}",
            self.title,
            self.platform.name(),
            emu,
            config.custom_args,
            target_launch_path,
            config.gamemode_enabled,
            use_linux_gamemode
        );

        let proc_handle = spawn_monitored_command(
            cmd,
            config.gamemode_enabled,
            &format!("Emülatör başlatılamadı ({}: {})", self.platform.name(), emu),
        )?;

        Ok(proc_handle)
    }

    /// Open GOW3 Advanced Launcher GUI
    pub fn open_gow3_advanced_launcher(base_dir: &Path, config: &GameConfig) -> Result<(), String> {
        let is_launcher_file = |p: &Path| -> bool {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| {
                        let low = s.to_lowercase();
                        low.contains("gow3-launcher")
                    })
                    .unwrap_or(false)
        };

        let target_bin = if !config.emulator_bin.is_empty() && Path::new(&config.emulator_bin).is_file() {
            PathBuf::from(&config.emulator_bin)
        } else if let Some(found) = crate::platform::find_gow3_launcher_binary(base_dir) {
            found
        } else if !config.game_path.is_empty() && is_launcher_file(Path::new(&config.game_path)) {
            PathBuf::from(&config.game_path)
        } else {
            return Err("God of War III Launcher (gow3-launcher) bulunamadı.".into());
        };

        let mut cmd = Command::new(&target_bin);
        if let Some(parent) = target_bin.parent() {
            cmd.current_dir(parent);
        }

        cmd.spawn().map_err(|e| format!("GOW3 Launcher açılamadı: {}", e))?;
        Ok(())
    }
}

pub fn which_binary(name: &str) -> bool {
    crate::platform::which_binary(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_analyze_crash_detects_missing_shared_library_ignoring_benign_warnings() {
        let logs = vec![
            "GPU [Render.Vulkan] <Warning> Extension VK_AMD_shader_trinary_minmax unavailable.".to_string(),
            "Patches: 30 writes from ['Frame Rate Patch - 144 FPS']".to_string(),
            "gow3-probe: error while loading shared libraries: libavcodec.so.60: cannot open shared object file: No such file or directory".to_string(),
        ];
        let diag = analyze_game_crash("gow3", "God of War® III Remastered", Some(127), None, 1, &logs)
            .expect("Must diagnose missing libavcodec.so.60");
        assert!(diag.title.contains("Eksik Sistem Kütüphanesi"));
        assert!(diag.summary.contains("libavcodec.so.60"));
        assert!(diag.raw_excerpt.contains("libavcodec.so.60"));
        assert_eq!(diag.open_requirements_item, Some(2));
    }

    #[test]
    fn test_analyze_crash_detects_vulkan_bios_and_ignores_clean_exit() {
        let normal = analyze_game_crash("gow2", "God of War® II", Some(0), None, 120, &[]);
        assert!(normal.is_none());

        let vulkan = analyze_game_crash(
            "gow3",
            "God of War® III Remastered",
            Some(1),
            None,
            2,
            &["FATAL: Failed to initialize Vulkan device (VK_ERROR_INCOMPATIBLE_DRIVER)".to_string()],
        )
        .unwrap();
        assert!(vulkan.title.contains("Vulkan"));

        let bios = analyze_game_crash(
            "gow1",
            "God of War®",
            Some(1),
            None,
            1,
            &["PCSX2 Error: BIOS image not found in bios folder".to_string()],
        )
        .unwrap();
        assert!(bios.title.contains("BIOS"));
        assert_eq!(bios.open_requirements_item, Some(0));
    }
}
