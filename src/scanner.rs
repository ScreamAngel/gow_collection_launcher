use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

static LINK_STATUS_CACHE: OnceLock<Mutex<HashMap<(String, String, PathBuf), (Instant, GameLinkStatus)>>> = OnceLock::new();

pub fn invalidate_link_status_cache() {
    if let Some(cache) = LINK_STATUS_CACHE.get() {
        if let Ok(mut guard) = cache.lock() {
            guard.clear();
        }
    }
}

/// Status of the game's file/folder path linking
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameLinkStatus {
    /// Game file/directory is linked, exists, and passed format validation
    Ready,
    /// Path has not been linked yet (empty)
    NeedsLinking,
    /// Path was set but the target file/folder does not exist or failed validation
    NotFound,
}

impl GameLinkStatus {
    pub fn text(&self) -> &'static str {
        match self {
            GameLinkStatus::Ready => "HAZIR",
            GameLinkStatus::NeedsLinking => "BAĞLANTI GEREKLİ",
            GameLinkStatus::NotFound => "DOSYA BULUNAMADI",
        }
    }

    pub fn color(&self) -> egui::Color32 {
        match self {
            GameLinkStatus::Ready => egui::Color32::from_rgb(46, 204, 113),
            GameLinkStatus::NeedsLinking => egui::Color32::from_rgb(243, 156, 18),
            GameLinkStatus::NotFound => egui::Color32::from_rgb(231, 76, 60),
        }
    }

    pub fn bg_color(&self) -> egui::Color32 {
        match self {
            GameLinkStatus::Ready => egui::Color32::from_rgba_unmultiplied(12, 45, 22, 230),
            GameLinkStatus::NeedsLinking => egui::Color32::from_rgba_unmultiplied(50, 30, 8, 230),
            GameLinkStatus::NotFound => egui::Color32::from_rgba_unmultiplied(50, 15, 15, 230),
        }
    }

    pub fn icon(&self) -> &'static str {
        match self {
            GameLinkStatus::Ready => "●",
            GameLinkStatus::NeedsLinking => "⚠",
            GameLinkStatus::NotFound => "✖",
        }
    }
}

/// Checks if a directory contains a valid God of War III PS4 structure
pub fn is_valid_gow3_dir(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }

    let eboot = if path.join("eboot.bin").is_file() {
        path.join("eboot.bin")
    } else if path.join("EBOOT.BIN").is_file() {
        path.join("EBOOT.BIN")
    } else {
        return false;
    };

    if let Ok(meta) = fs::metadata(&eboot) {
        if meta.len() < 500_000 {
            return false;
        }
    } else {
        return false;
    }

    let sfo_candidates = [
        path.join("sce_sys/param.sfo"),
        path.join("sce_sys/PARAM.SFO"),
        path.join("SCE_SYS/param.sfo"),
        path.join("SCE_SYS/PARAM.SFO"),
    ];

    let has_sfo = sfo_candidates.iter().any(|s| s.is_file());
    let has_structure = path.join("sce_module").is_dir()
        || path.join("SCE_MODULE").is_dir()
        || path.join("Project.gp4").is_file()
        || path.join("ENGLISH").is_dir()
        || path.join("EXEC").is_dir();

    has_sfo || has_structure
}

/// Reads bytes from a file inside an uncompressed ISO9660 `.iso` or CISO `.cso` image.
pub fn read_disc_image_file(disc_path: &Path, path_parts: &[&str]) -> Option<Vec<u8>> {
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};

    let mut f = File::open(disc_path).ok()?;
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic).ok()?;

    let is_cso = &magic == b"CISO";
    if is_cso {
        let mut hdr = [0u8; 24];
        f.seek(SeekFrom::Start(0)).ok()?;
        f.read_exact(&mut hdr).ok()?;
        let total_bytes = u64::from_le_bytes(hdr[8..16].try_into().ok()?);
        let block_size = u32::from_le_bytes(hdr[16..20].try_into().ok()?) as usize;
        if block_size < 2048 || block_size > 65536 || total_bytes == 0 {
            return None;
        }
        let num_blocks = ((total_bytes + block_size as u64 - 1) / block_size as u64) as usize;
        if num_blocks == 0 || num_blocks > 2_000_000 {
            return None;
        }
        let mut index_bytes = vec![0u8; (num_blocks + 1) * 4];
        f.read_exact(&mut index_bytes).ok()?;
        let align = hdr[21];
        if align >= 64 {
            return None;
        }

        let read_sector = |sector_idx: u64, out_len: usize, file: &mut File| -> Option<Vec<u8>> {
            let byte_off = sector_idx * 2048;
            let mut result = Vec::with_capacity(out_len);
            let mut cur = byte_off;
            while result.len() < out_len {
                let blk = (cur / block_size as u64) as usize;
                let in_blk_off = (cur % block_size as u64) as usize;
                if blk >= num_blocks {
                    break;
                }
                let idx0 = u32::from_le_bytes(index_bytes[blk * 4..blk * 4 + 4].try_into().ok()?);
                let idx1 = u32::from_le_bytes(index_bytes[(blk + 1) * 4..(blk + 1) * 4 + 4].try_into().ok()?);
                let is_plain = (idx0 & 0x8000_0000) != 0;
                let pos0 = ((idx0 & 0x7FFF_FFFF) as u64) << align;
                let pos1 = ((idx1 & 0x7FFF_FFFF) as u64) << align;
                if pos1 < pos0 || (pos1 - pos0) > (block_size as u64 * 2) {
                    return None;
                }
                let raw_len = (pos1 - pos0) as usize;
                file.seek(SeekFrom::Start(pos0)).ok()?;
                let mut compressed = vec![0u8; raw_len];
                file.read_exact(&mut compressed).ok()?;
                let blk_data = if is_plain {
                    compressed
                } else {
                    miniz_oxide::inflate::decompress_to_vec(&compressed).ok()?
                };
                if in_blk_off >= blk_data.len() {
                    break;
                }
                let take = (out_len - result.len()).min(blk_data.len() - in_blk_off);
                result.extend_from_slice(&blk_data[in_blk_off..in_blk_off + take]);
                cur += take as u64;
            }
            if result.len() == out_len { Some(result) } else { None }
        };

        let pvd = read_sector(16, 2048, &mut f)?;
        if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
            return None;
        }
        let mut cur_lba = u32::from_le_bytes(pvd[158..162].try_into().ok()?) as u64;
        let mut cur_size = u32::from_le_bytes(pvd[166..170].try_into().ok()?) as u64;
        for part in path_parts {
            if cur_size == 0 || cur_size > 8 * 1024 * 1024 {
                return None;
            }
            let dir_data = read_sector(cur_lba, cur_size as usize, &mut f)?;
            let (next_lba, next_size) = find_dir_entry_in_bytes(&dir_data, part)?;
            cur_lba = next_lba;
            cur_size = next_size;
        }
        if cur_size == 0 || cur_size > 16 * 1024 * 1024 {
            return None;
        }
        return read_sector(cur_lba, cur_size as usize, &mut f);
    }

    // Standard ISO9660
    f.seek(SeekFrom::Start(16 * 2048)).ok()?;
    let mut pvd = [0u8; 2048];
    f.read_exact(&mut pvd).ok()?;
    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        return None;
    }
    let mut cur_lba = u32::from_le_bytes(pvd[158..162].try_into().ok()?) as u64;
    let mut cur_size = u32::from_le_bytes(pvd[166..170].try_into().ok()?) as u64;
    for part in path_parts {
        if cur_size == 0 || cur_size > 8 * 1024 * 1024 {
            return None;
        }
        f.seek(SeekFrom::Start(cur_lba * 2048)).ok()?;
        let mut dir_data = vec![0u8; cur_size as usize];
        f.read_exact(&mut dir_data).ok()?;
        let (next_lba, next_size) = find_dir_entry_in_bytes(&dir_data, part)?;
        cur_lba = next_lba;
        cur_size = next_size;
    }
    if cur_size == 0 || cur_size > 16 * 1024 * 1024 {
        return None;
    }
    f.seek(SeekFrom::Start(cur_lba * 2048)).ok()?;
    let mut out = vec![0u8; cur_size as usize];
    f.read_exact(&mut out).ok()?;
    Some(out)
}

fn find_dir_entry_in_bytes(dir_data: &[u8], target: &str) -> Option<(u64, u64)> {
    let mut pos = 0usize;
    while pos < dir_data.len() {
        let rec_len = dir_data[pos] as usize;
        if rec_len == 0 {
            let next_sec = ((pos / 2048) + 1) * 2048;
            if next_sec >= dir_data.len() {
                break;
            }
            pos = next_sec;
            continue;
        }
        if pos + rec_len > dir_data.len() || rec_len < 34 {
            break;
        }
        let rec = &dir_data[pos..pos + rec_len];
        let ext_lba = u32::from_le_bytes(rec[2..6].try_into().ok()?) as u64;
        let ext_len = u32::from_le_bytes(rec[10..14].try_into().ok()?) as u64;
        let name_len = rec[32] as usize;
        if 33 + name_len <= rec.len() && name_len > 0 {
            let raw_name = &rec[33..33 + name_len];
            if raw_name != [0] && raw_name != [1] {
                let name_str = String::from_utf8_lossy(raw_name);
                let clean = name_str.split(';').next().unwrap_or(&name_str);
                if clean.eq_ignore_ascii_case(target) {
                    return Some((ext_lba, ext_len));
                }
            }
        }
        pos += rec_len;
    }
    None
}

fn normalize_serial(raw: &str) -> String {
    raw.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .flat_map(|c| c.to_uppercase())
        .collect()
}

fn has_iso9660_pvd(path: &Path) -> bool {
    use std::fs::File;
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = File::open(path) else { return false };
    let mut magic = [0u8; 4];
    if f.read_exact(&mut magic).is_ok() && &magic == b"CISO" {
        return true;
    }
    if f.seek(SeekFrom::Start(16 * 2048)).is_err() {
        return false;
    }
    let mut pvd = [0u8; 6];
    f.read_exact(&mut pvd).is_ok() && pvd[0] == 1 && &pvd[1..6] == b"CD001"
}

fn expected_game_name_for_serial(norm_serial: &str) -> Option<&'static str> {
    if matches!(
        norm_serial,
        "SCUS97399" | "SCUS97465" | "SCES53133" | "SCES53134" | "SCES53135"
            | "SCPS15091" | "SCPS19306" | "SLPM67010" | "SLPM66295" | "SCAJ20137" | "SCKA20046"
    ) {
        return Some("God of War (PS2)");
    }
    if matches!(
        norm_serial,
        "SCUS97481" | "SCUS97482" | "SCES54203" | "SCES54204" | "SCES54205"
            | "SCPS15121" | "SLPM67025" | "SLPM55006" | "SCAJ20193" | "SCKA20105" | "TCES54203"
    ) {
        return Some("God of War II (PS2)");
    }
    if matches!(
        norm_serial,
        "UCUS98653" | "UCUS98687" | "UCES00842" | "ULES00842" | "UCJS10084"
            | "ULJM05348" | "UCAS40198" | "NPUH10002"
    ) {
        return Some("God of War: Chains of Olympus (PSP)");
    }
    if matches!(
        norm_serial,
        "UCUS98737" | "UCES01401" | "UCES01473" | "ULES01473" | "NPUG80541"
            | "NPEG00044" | "NPJH50362" | "UCAS40319" | "NPUH10099" | "NPJH50455"
    ) {
        return Some("God of War: Ghost of Sparta (PSP)");
    }
    if matches!(
        norm_serial,
        "BCUS98232" | "BCES01741" | "BCES01742" | "BCJS37011" | "BCAS20269"
            | "NPUA80918" | "NPEA00445"
    ) {
        return Some("God of War: Ascension (PS3)");
    }
    if matches!(
        norm_serial,
        "CUSA01623" | "CUSA01715" | "CUSA01725" | "CUSA02300" | "CUSA01741"
    ) {
        return Some("God of War III Remastered (PS4)");
    }
    None
}

fn game_id_from_serial(norm_serial: &str) -> Option<&'static str> {
    if matches!(
        norm_serial,
        "SCUS97399" | "SCUS97465" | "SCES53133" | "SCES53134" | "SCES53135"
            | "SCPS15091" | "SCPS19306" | "SLPM67010" | "SLPM66295" | "SCAJ20137" | "SCKA20046"
    ) {
        return Some("gow1");
    }
    if matches!(
        norm_serial,
        "SCUS97481" | "SCUS97482" | "SCES54203" | "SCES54204" | "SCES54205"
            | "SCPS15121" | "SLPM67025" | "SLPM55006" | "SCAJ20193" | "SCKA20105" | "TCES54203"
    ) {
        return Some("gow2");
    }
    if matches!(
        norm_serial,
        "UCUS98653" | "UCUS98687" | "UCES00842" | "ULES00842" | "UCJS10084"
            | "ULJM05348" | "UCAS40198" | "NPUH10002"
    ) {
        return Some("gow_coo");
    }
    if matches!(
        norm_serial,
        "UCUS98737" | "UCES01401" | "UCES01473" | "ULES01473" | "NPUG80541"
            | "NPEG00044" | "NPJH50362" | "UCAS40319" | "NPUH10099" | "NPJH50455"
    ) {
        return Some("gow_gos");
    }
    if matches!(
        norm_serial,
        "BCUS98232" | "BCES01741" | "BCES01742" | "BCJS37011" | "BCAS20269"
            | "NPUA80918" | "NPEA00445"
    ) {
        return Some("gow_a");
    }
    if matches!(
        norm_serial,
        "CUSA01623" | "CUSA01715" | "CUSA01725" | "CUSA02300" | "CUSA01741"
    ) {
        return Some("gow3");
    }
    None
}

fn detect_ps2_serial(path: &Path) -> Option<String> {
    let cnf = read_disc_image_file(path, &["SYSTEM.CNF"])?;
    let text = String::from_utf8_lossy(&cnf);
    for line in text.lines() {
        let up = line.to_uppercase();
        if up.contains("BOOT2") || up.contains("BOOT") {
            if let Some(pos) = up.find("CDROM0:\\").or_else(|| up.find("CDROM0:/")) {
                let rest = &up[pos + 8..];
                let token = rest.split(';').next().unwrap_or(rest).trim();
                let norm = normalize_serial(token);
                if norm.len() >= 8 {
                    return Some(norm);
                }
            }
        }
    }
    None
}

fn detect_psp_serial(path: &Path) -> Option<String> {
    if let Some(umd) = read_disc_image_file(path, &["UMD_DATA.BIN"]) {
        let text = String::from_utf8_lossy(&umd);
        if let Some(id_part) = text.split('|').next() {
            let norm = normalize_serial(id_part);
            if norm.len() >= 8 {
                return Some(norm);
            }
        }
    }
    if let Some(sfo_bytes) = read_disc_image_file(path, &["PSP_GAME", "PARAM.SFO"]) {
        if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_bytes(&sfo_bytes) {
            let norm = normalize_serial(&sfo.title_id);
            if !norm.is_empty() {
                return Some(norm);
            }
        }
    }
    None
}

/// Strict per-game PS2 validator: ensures GOW1 slot only accepts God of War (PS2) and GOW2 slot only accepts God of War II (PS2).
pub fn validate_ps2_path_for_id(game_id: &str, path: &Path) -> Result<PathBuf, String> {
    let base_ok = validate_ps2_path(path)?;
    if has_iso9660_pvd(path) {
        let serial = detect_ps2_serial(path).ok_or_else(|| {
            "Bu ISO içinde geçerli bir PlayStation 2 oyun kimliği (SYSTEM.CNF) okunamadı.".to_string()
        })?;
        let detected_id = game_id_from_serial(&serial);
        if detected_id != Some(game_id) {
            let target_name = if game_id == "gow1" { "God of War (PS2)" } else { "God of War II (PS2)" };
            let actual_name = expected_game_name_for_serial(&serial)
                .map(|n| format!("{} ({})", n, serial))
                .unwrap_or_else(|| format!("Başka bir oyun ({})", serial));
            return Err(format!(
                "Yanlış oyun dosyası seçildi!\nSeçilen dosya: {}\nBu yuva yalnızca '{}' kabul eder.",
                actual_name, target_name
            ));
        }
    }
    Ok(base_ok)
}

/// Strict per-game PSP validator: ensures Chains of Olympus & Ghost of Sparta cannot be swapped or mixed with other games.
pub fn validate_psp_path_for_id(game_id: &str, path: &Path) -> Result<PathBuf, String> {
    let base_ok = validate_psp_path(path)?;
    if has_iso9660_pvd(path) {
        let serial = detect_psp_serial(path).ok_or_else(|| {
            "Bu PSP imajı içinde geçerli bir oyun kimliği (UMD_DATA.BIN / PARAM.SFO) okunamadı.".to_string()
        })?;
        let detected_id = game_id_from_serial(&serial);
        if detected_id != Some(game_id) {
            let target_name = if game_id == "gow_coo" {
                "God of War: Chains of Olympus (PSP)"
            } else {
                "God of War: Ghost of Sparta (PSP)"
            };
            let actual_name = expected_game_name_for_serial(&serial)
                .map(|n| format!("{} ({})", n, serial))
                .unwrap_or_else(|| format!("Başka bir PSP oyunu ({})", serial));
            return Err(format!(
                "Yanlış oyun dosyası seçildi!\nSeçilen dosya: {}\nBu yuva yalnızca '{}' kabul eder.",
                actual_name, target_name
            ));
        }
    }
    Ok(base_ok)
}

/// Strict validator for God of War 1 & 2 (PCSX2 format: .iso, .chd, .bin)
pub fn validate_ps2_path(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Dosya bulunamadı: {}", path.display()));
    }
    if !path.is_file() {
        return Err("God of War 1 / 2 için geçerli bir disk imaj dosyası (.iso, .chd, .bin) seçilmelidir (Klasör desteklenmez).".into());
    }

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if ext != "iso" && ext != "chd" && ext != "bin" {
        return Err(format!(
            "Geçersiz dosya formatı ('.{}')! PCSX2 için yalnızca .iso, .chd veya .bin disk imaj dosyaları kabul edilir.",
            ext
        ));
    }

    if let Ok(meta) = fs::metadata(path) {
        if meta.len() < 1024 * 1024 {
            return Err("Seçilen PS2 disk imaj dosyası bozuk veya boyutu çok küçük (<1MB).".into());
        }
    }

    Ok(path.to_path_buf())
}

/// Strict validator for God of War PSP games (PPSSPP format: .iso, .cso)
pub fn validate_psp_path(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Dosya bulunamadı: {}", path.display()));
    }
    if !path.is_file() {
        return Err("PSP oyunları için geçerli bir disk imaj dosyası (.iso veya .cso) seçilmelidir (Klasör desteklenmez).".into());
    }

    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    if ext != "iso" && ext != "cso" {
        return Err(format!(
            "Geçersiz dosya formatı ('.{}')! PPSSPP için yalnızca .iso veya .cso disk imaj dosyaları kabul edilir.",
            ext
        ));
    }

    if let Ok(meta) = fs::metadata(path) {
        if meta.len() < 1024 * 1024 {
            return Err("Seçilen PSP disk imaj dosyası bozuk veya boyutu çok küçük (<1MB).".into());
        }
    }

    Ok(path.to_path_buf())
}

/// Strict validator for God of War 3 (EBOOT.BIN or PS4 Game Directory)
pub fn validate_gow3_path(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Belirtilen yol bulunamadı: {}", path.display()));
    }

    if path.is_file() {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if file_name == "gow3-launcher" || file_name == "gow3-launcher.exe" || file_name == "gow3-launcher-win.exe" {
            return Ok(path.to_path_buf());
        }

        if file_name != "eboot.bin" {
            return Err(format!(
                "Geçersiz dosya ('{}')! God of War III için yalnızca 'EBOOT.BIN' ikili dosyası seçilmelidir.",
                file_name
            ));
        }

        if let Ok(meta) = fs::metadata(path) {
            if meta.len() < 500_000 {
                return Err("Geçersiz EBOOT.BIN dosyası: Dosya boyutu God of War III için çok küçük (<500KB).".into());
            }
        }

        if let Some(parent) = path.parent() {
            if is_valid_gow3_dir(parent) {
                verify_gow3_param_sfo(parent)?;
                return Ok(path.to_path_buf());
            } else {
                return Err("Seçilen EBOOT.BIN geçerli bir God of War III PS4 dizin yapısında değil (sce_sys veya oyun yapısı eksik).".into());
            }
        }

        return Ok(path.to_path_buf());
    }

    if path.is_dir() {
        if is_valid_gow3_dir(path) {
            verify_gow3_param_sfo(path)?;
            let eboot = if path.join("eboot.bin").is_file() {
                path.join("eboot.bin")
            } else if path.join("EBOOT.BIN").is_file() {
                path.join("EBOOT.BIN")
            } else {
                path.to_path_buf()
            };
            return Ok(eboot);
        } else {
            return Err("Geçersiz God of War III dizini: Dizin içinde EBOOT.BIN veya PS4 oyun yapısı bulunamadı.".into());
        }
    }

    Err("God of War III için geçerli bir EBOOT.BIN dosyası veya oyun dizini seçilmelidir.".into())
}

fn verify_gow3_param_sfo(dir: &Path) -> Result<(), String> {
    let sfo_candidates = [
        dir.join("sce_sys/param.sfo"),
        dir.join("sce_sys/PARAM.SFO"),
        dir.join("SCE_SYS/param.sfo"),
        dir.join("SCE_SYS/PARAM.SFO"),
    ];
    for c in &sfo_candidates {
        if c.is_file() {
            if let Ok(bytes) = fs::read(c) {
                if bytes.starts_with(b"\x00PSF") {
                    if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_bytes(&bytes) {
                        let norm = normalize_serial(&sfo.title_id);
                        let title_up = sfo.title.to_uppercase();
                        let is_gow3_title = title_up.contains("GOD OF WAR III") || title_up.contains("GOD OF WAR 3");
                        if !norm.is_empty() && game_id_from_serial(&norm) != Some("gow3") && !is_gow3_title {
                            return Err(format!(
                                "Yanlış PS4 oyunu seçildi ({} - {}). Bu yuva yalnızca God of War III Remastered kabul eder.",
                                sfo.title, sfo.title_id
                            ));
                        }
                    }
                }
            }
            break;
        }
    }
    Ok(())
}

fn verify_ascension_param_sfo(dir_or_iso: &Path) -> Result<(), String> {
    let sfo_opt = if dir_or_iso.is_file() {
        read_disc_image_file(dir_or_iso, &["PS3_GAME", "PARAM.SFO"])
            .and_then(|b| crate::param_sfo::ParamSfo::parse_bytes(&b).ok())
    } else {
        let p1 = dir_or_iso.join("PS3_GAME/PARAM.SFO");
        let p2 = dir_or_iso.join("ps3_game/param.sfo");
        let p3 = dir_or_iso.join("PARAM.SFO");
        [p1, p2, p3]
            .into_iter()
            .find(|p| p.is_file())
            .and_then(|p| crate::param_sfo::ParamSfo::parse_file(&p).ok())
    };

    if let Some(sfo) = sfo_opt {
        let norm = normalize_serial(&sfo.title_id);
        let title_up = sfo.title.to_uppercase();
        if !norm.is_empty()
            && game_id_from_serial(&norm) != Some("gow_a")
            && !(title_up.contains("GOD OF WAR") && title_up.contains("ASCENSION"))
        {
            return Err(format!(
                "Yanlış PS3 oyunu seçildi ({} - {}). Bu yuva yalnızca God of War: Ascension kabul eder.",
                sfo.title, sfo.title_id
            ));
        }
    }
    Ok(())
}

/// Strict validator for God of War: Ascension (Directory containing PS3_GAME or PS3_DISC.SFB, or ISO)
pub fn validate_ascension_path(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Belirtilen dosya veya dizin bulunamadı: {}", path.display()));
    }

    if path.is_dir() {
        let has_game_dir = path.join("PS3_GAME").is_dir() || path.join("ps3_game").is_dir();
        let has_disc_sfb = path.join("PS3_DISC.SFB").is_file() || path.join("ps3_disc.sfb").is_file();

        if has_game_dir || has_disc_sfb {
            verify_ascension_param_sfo(path)?;
            return Ok(path.to_path_buf());
        }

        // If user selected PS3_GAME directory directly, normalize to its parent game folder
        let dir_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();
        if dir_name == "ps3_game" && (path.join("PARAM.SFO").is_file() || path.join("param.sfo").is_file()) {
            if let Some(parent) = path.parent() {
                verify_ascension_param_sfo(parent)?;
                return Ok(parent.to_path_buf());
            }
        }

        // Check if user selected parent directory containing an Ascension child folder
        if let Ok(entries) = fs::read_dir(path) {
            let mut last_wrong_err: Option<String> = None;
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() {
                    let sub_game = sub.join("PS3_GAME").is_dir() || sub.join("ps3_game").is_dir();
                    let sub_sfb = sub.join("PS3_DISC.SFB").is_file() || sub.join("ps3_disc.sfb").is_file();
                    if sub_game || sub_sfb {
                        match verify_ascension_param_sfo(&sub) {
                            Ok(()) => return Ok(sub),
                            Err(e) => last_wrong_err = Some(e),
                        }
                    }
                }
            }
            if let Some(err) = last_wrong_err {
                return Err(err);
            }
        }

        return Err("Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı".into());
    }

    if path.is_file() {
        let file_name = path
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if file_name == "ps3_disc.sfb" {
            if let Some(parent) = path.parent() {
                verify_ascension_param_sfo(parent)?;
                return Ok(parent.to_path_buf());
            }
        }

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if ext == "iso" {
            if has_iso9660_pvd(path) {
                if read_disc_image_file(path, &["PS3_GAME", "PARAM.SFO"]).is_none() {
                    return Err("Seçilen ISO dosyasında PS3_GAME/PARAM.SFO bulunamadı; bu dosya bir PS3 God of War: Ascension imajı değil.".into());
                }
                verify_ascension_param_sfo(path)?;
            }
            return Ok(path.to_path_buf());
        }

        return Err("Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı".into());
    }

    Err("Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı".into())
}

/// Validates path according to game ID rules
pub fn validate_game_path_for_id(game_id: &str, path: &Path) -> Result<PathBuf, String> {
    match game_id {
        "gow1" | "gow2" => validate_ps2_path_for_id(game_id, path),
        "gow_coo" | "gow_gos" => validate_psp_path_for_id(game_id, path),
        "gow3" => validate_gow3_path(path),
        "gow_a" => validate_ascension_path(path),
        _ => {
            if path.exists() {
                Ok(path.to_path_buf())
            } else {
                Err(format!("Dosya bulunamadı: {}", path.display()))
            }
        }
    }
}

/// Evaluates current link status for a game item (cached briefly to eliminate per-frame disk/ISO polling)
pub fn get_game_link_status(game_id: &str, game_path: &str, base_dir: &Path) -> GameLinkStatus {
    let key = (
        game_id.to_string(),
        game_path.to_string(),
        base_dir.to_path_buf(),
    );
    let cache = LINK_STATUS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some((checked_at, status)) = guard.get(&key) {
            if checked_at.elapsed() < Duration::from_secs(2) {
                return *status;
            }
        }
    }

    let computed = compute_game_link_status_uncached(game_id, game_path, base_dir);
    if let Ok(mut guard) = cache.lock() {
        if guard.len() > 128 {
            guard.clear();
        }
        guard.insert(key, (Instant::now(), computed));
    }
    computed
}

fn compute_game_link_status_uncached(game_id: &str, game_path: &str, _base_dir: &Path) -> GameLinkStatus {
    if game_path.is_empty() {
        return GameLinkStatus::NeedsLinking;
    }

    if game_id == "gow3" {
        let p = Path::new(game_path);
        if p.exists() && validate_gow3_path(p).is_ok() {
            return GameLinkStatus::Ready;
        }
        return GameLinkStatus::NotFound;
    }

    let p = Path::new(game_path);
    if !p.exists() {
        return GameLinkStatus::NotFound;
    }

    if validate_game_path_for_id(game_id, p).is_ok() {
        GameLinkStatus::Ready
    } else {
        GameLinkStatus::NotFound
    }
}

/// Scans local drives and directories for God of War III PS4 game directory or EBOOT.BIN
pub fn scan_for_gow3(base_dir: &Path) -> Option<PathBuf> {
    let mut check_dirs = vec![
        base_dir.join("CUSA01715"),
        base_dir.join("gow3-linux/CUSA01715"),
    ];

    if let Some(parent) = base_dir.parent() {
        check_dirs.push(parent.join("CUSA01715"));
        check_dirs.push(parent.join("gow3-linux/CUSA01715"));
        check_dirs.push(parent.to_path_buf());
    }

    if let Some(local_data) = crate::platform::local_data_root_dir() {
        check_dirs.push(local_data.join("shadPS4/games/CUSA01715"));
    }
    if let Some(cfg_root) = crate::platform::config_root_dir() {
        check_dirs.push(cfg_root.join("shadPS4/games/CUSA01715"));
    }
    for root in crate::platform::common_games_roots() {
        check_dirs.push(root.join("CUSA01715"));
        check_dirs.push(root.join("PS4/CUSA01715"));
        check_dirs.push(root.join("God of War 3/CUSA01715"));
        check_dirs.push(root.join("GOW3/CUSA01715"));
        check_dirs.push(root.join("GOW3 Emu Linux/CUSA01715"));
    }

    for dir in &check_dirs {
        if is_valid_gow3_dir(dir) {
            let eboot = if dir.join("eboot.bin").is_file() {
                dir.join("eboot.bin")
            } else if dir.join("EBOOT.BIN").is_file() {
                dir.join("EBOOT.BIN")
            } else {
                dir.clone()
            };
            return Some(eboot);
        }
    }

    // Extended mount point scan (Linux)
    #[cfg(not(windows))]
    for root_str in &["/run/media", "/media", "/mnt"] {
        let mount_p = PathBuf::from(root_str);
        if mount_p.is_dir() {
            if let Ok(entries) = fs::read_dir(&mount_p) {
                for entry in entries.flatten() {
                    let sub = entry.path();
                    let candidate = sub.join("CUSA01715");
                    if is_valid_gow3_dir(&candidate) {
                        if candidate.join("eboot.bin").is_file() {
                            return Some(candidate.join("eboot.bin"));
                        }
                        if candidate.join("EBOOT.BIN").is_file() {
                            return Some(candidate.join("EBOOT.BIN"));
                        }
                        return Some(candidate);
                    }
                }
            }
        }
    }

    None
}

pub fn scan_available_emulators() -> HashMap<String, String> {
    let mut map = HashMap::new();

    for emu_key in ["pcsx2", "rpcs3", "ppsspp", "shadps4"] {
        if let Some(found) = crate::platform::find_emulator_binary(emu_key) {
            map.insert(emu_key.to_string(), found.to_string_lossy().to_string());
        }
    }

    map
}

fn verify_ascension_folder_for_bulk(dir: &Path) -> bool {
    let sfo_opt = [
        dir.join("PS3_GAME/PARAM.SFO"),
        dir.join("ps3_game/param.sfo"),
        dir.join("PARAM.SFO"),
    ]
    .into_iter()
    .find(|p| p.is_file());
    if let Some(sfo_path) = sfo_opt {
        if let Ok(bytes) = fs::read(&sfo_path) {
            if bytes.starts_with(b"\x00PSF") {
                if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_bytes(&bytes) {
                    let norm = normalize_serial(&sfo.title_id);
                    return game_id_from_serial(&norm) == Some("gow_a")
                        || sfo.title.to_uppercase().contains("ASCENSION");
                }
            }
        }
    }
    dir.join("PS3_GAME/USRDIR/EBOOT.BIN").is_file() && validate_ascension_path(dir).is_ok()
}

fn detect_game_id_from_disc_file(path: &Path) -> Option<String> {
    if let Some(s) = detect_ps2_serial(path) {
        if let Some(gid) = game_id_from_serial(&s) {
            return Some(gid.to_string());
        }
    }
    if let Some(s) = detect_psp_serial(path) {
        if let Some(gid) = game_id_from_serial(&s) {
            return Some(gid.to_string());
        }
    }
    if let Some(sfo_bytes) = read_disc_image_file(path, &["PS3_GAME", "PARAM.SFO"]) {
        if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_bytes(&sfo_bytes) {
            let norm = normalize_serial(&sfo.title_id);
            if let Some(gid) = game_id_from_serial(&norm) {
                return Some(gid.to_string());
            }
        }
    }
    None
}

fn scan_directory_recursive(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    found: &mut HashMap<String, PathBuf>,
) {
    if depth > max_depth || !dir.is_dir() {
        return;
    }

    if !found.contains_key("gow3") && is_valid_gow3_dir(dir) {
        if let Ok(p) = validate_gow3_path(dir) {
            found.insert("gow3".to_string(), p);
            return;
        }
    }

    if !found.contains_key("gow_a")
        && (dir.join("PS3_GAME").is_dir() || dir.join("PS3_DISC.SFB").is_file())
        && verify_ascension_folder_for_bulk(dir)
    {
        if let Ok(p) = validate_ascension_path(dir) {
            found.insert("gow_a".to_string(), p);
            return;
        }
    }

    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if fs::symlink_metadata(&path).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
            continue;
        }
        let name_str = entry.file_name().to_string_lossy().to_string();
        let name_low = name_str.to_lowercase();
        if path.is_dir() {
            if name_str.starts_with('.')
                || matches!(name_low.as_str(), "target" | "node_modules" | "$recycle.bin" | "system volume information")
            {
                continue;
            }
            scan_directory_recursive(&path, depth + 1, max_depth, found);
        } else if path.is_file() {
            let ext = path
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            if name_low == "eboot.bin" && !found.contains_key("gow3") {
                if let Ok(p) = validate_gow3_path(&path) {
                    found.insert("gow3".to_string(), p);
                }
            } else if ext == "iso" || ext == "cso" {
                if let Some(gid) = detect_game_id_from_disc_file(&path) {
                    if !found.contains_key(&gid) && validate_game_path_for_id(&gid, &path).is_ok() {
                        found.insert(gid, path);
                    }
                }
            } else if ext == "chd" || ext == "bin" {
                let stem_low = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                let gid_opt = if stem_low.contains("god of war ii")
                    || stem_low.contains("god of war 2")
                    || stem_low.contains("gow2")
                {
                    Some("gow2")
                } else if stem_low.contains("god of war 1")
                    || stem_low.contains("gow1")
                    || stem_low == "god of war"
                {
                    Some("gow1")
                } else {
                    None
                };
                if let Some(gid) = gid_opt {
                    if !found.contains_key(gid) && validate_ps2_path_for_id(gid, &path).is_ok() {
                        found.insert(gid.to_string(), path);
                    }
                }
            }
        }
    }
}

/// Scans a user-chosen folder (up to depth 4) and identifies all matching God of War games by serial / folder layout.
pub fn scan_directory_for_all_games(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = HashMap::new();
    scan_directory_recursive(root, 0, 4, &mut found);
    let order = ["gow1", "gow2", "gow_coo", "gow_gos", "gow_a", "gow3"];
    let mut out = Vec::new();
    for id in order {
        if let Some(p) = found.remove(id) {
            out.push((id.to_string(), p));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    #[test]
    fn test_scan_emulators() {
        let emus = scan_available_emulators();
        println!("Detected emulators: {:?}", emus);
    }

    #[test]
    fn test_ps2_validator_format_filtering() {
        let tmp = std::env::temp_dir().join("test_gow_validator_ps2");
        let _ = fs::create_dir_all(&tmp);

        let iso_file = tmp.join("gow1.iso");
        let mut f = File::create(&iso_file).unwrap();
        let buf = vec![0u8; 1024 * 1024 + 10]; // > 1MB
        f.write_all(&buf).unwrap();

        assert!(validate_ps2_path(&iso_file).is_ok());

        let txt_file = tmp.join("gow1.txt");
        let mut f2 = File::create(&txt_file).unwrap();
        f2.write_all(&buf).unwrap();
        assert!(validate_ps2_path(&txt_file).is_err());

        // Directory should be rejected
        assert!(validate_ps2_path(&tmp).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_ascension_validator_ps3_game() {
        let tmp = std::env::temp_dir().join("test_gow_ascension");
        let _ = fs::create_dir_all(&tmp);

        // Without PS3_GAME or PS3_DISC.SFB, it must fail with the specific error message
        let res = validate_ascension_path(&tmp);
        assert!(res.is_err());
        assert_eq!(res.unwrap_err(), "Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı");

        // Now create PS3_GAME directory
        let ps3_game = tmp.join("PS3_GAME");
        let _ = fs::create_dir_all(&ps3_game);
        assert!(validate_ascension_path(&tmp).is_ok());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_psp_validator_format_filtering() {
        let tmp = std::env::temp_dir().join("test_gow_validator_psp");
        let _ = fs::create_dir_all(&tmp);

        let iso_file = tmp.join("gow_coo.iso");
        let mut f = File::create(&iso_file).unwrap();
        let buf = vec![0u8; 1024 * 1024 + 10];
        f.write_all(&buf).unwrap();

        assert!(validate_psp_path(&iso_file).is_ok());

        let cso_file = tmp.join("gow_gos.cso");
        let mut f2 = File::create(&cso_file).unwrap();
        f2.write_all(&buf).unwrap();
        assert!(validate_psp_path(&cso_file).is_ok());

        let bin_file = tmp.join("gow_psp.bin");
        let mut f3 = File::create(&bin_file).unwrap();
        f3.write_all(&buf).unwrap();
        assert!(validate_psp_path(&bin_file).is_err()); // PSP only allows .iso and .cso

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_gow3_validator_structure() {
        let tmp = std::env::temp_dir().join("test_gow3_validator");
        let _ = fs::create_dir_all(&tmp);

        // Subdir CUSA01715 with valid eboot and sce_sys
        let game_dir = tmp.join("CUSA01715");
        let _ = fs::create_dir_all(game_dir.join("sce_sys"));
        let mut sfo = File::create(game_dir.join("sce_sys/param.sfo")).unwrap();
        sfo.write_all(b"PARAM_SFO_DATA").unwrap();

        let eboot_file = game_dir.join("eboot.bin");
        let mut eb = File::create(&eboot_file).unwrap();
        let big_buf = vec![0u8; 600_000]; // > 500KB
        eb.write_all(&big_buf).unwrap();

        assert!(is_valid_gow3_dir(&game_dir));
        assert!(validate_gow3_path(&eboot_file).is_ok());
        assert!(validate_gow3_path(&game_dir).is_ok());

        // Small eboot should fail
        let small_eboot = tmp.join("fake_eboot.bin");
        let mut eb2 = File::create(&small_eboot).unwrap();
        eb2.write_all(b"tiny").unwrap();
        assert!(validate_gow3_path(&small_eboot).is_err());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_game_link_status_ready_needslinking_notfound() {
        let tmp = std::env::temp_dir().join("test_link_status");
        let _ = fs::create_dir_all(&tmp);

        // Empty path -> NeedsLinking
        assert_eq!(get_game_link_status("gow1", "", &tmp), GameLinkStatus::NeedsLinking);

        // Non-existent path -> NotFound
        assert_eq!(get_game_link_status("gow1", "/nonexistent/path/gow1.iso", &tmp), GameLinkStatus::NotFound);

        // Valid file -> Ready
        let real_iso = tmp.join("gow1.iso");
        let mut f = File::create(&real_iso).unwrap();
        f.write_all(&vec![0u8; 1024 * 1024 + 10]).unwrap();
        assert_eq!(get_game_link_status("gow1", &real_iso.to_string_lossy(), &tmp), GameLinkStatus::Ready);

        let _ = fs::remove_dir_all(&tmp);
    }

    fn build_minimal_iso_with_file(filename: &str, contents: &[u8]) -> Vec<u8> {
        let mut iso = vec![0u8; 22 * 2048];
        // Sector 16: PVD
        let pvd = 16 * 2048;
        iso[pvd] = 1;
        iso[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
        // Root dir LBA = 18, size = 2048
        iso[pvd + 158..pvd + 162].copy_from_slice(&18u32.to_le_bytes());
        iso[pvd + 166..pvd + 170].copy_from_slice(&2048u32.to_le_bytes());

        // Sector 18: directory entry pointing to sector 20
        let dir = 18 * 2048;
        let name_b = filename.as_bytes();
        let rec_len = 33 + name_b.len();
        iso[dir] = rec_len as u8;
        iso[dir + 2..dir + 6].copy_from_slice(&20u32.to_le_bytes());
        iso[dir + 10..dir + 14].copy_from_slice(&(contents.len() as u32).to_le_bytes());
        iso[dir + 32] = name_b.len() as u8;
        iso[dir + 33..dir + 33 + name_b.len()].copy_from_slice(name_b);

        // Sector 20: file contents
        let data_off = 20 * 2048;
        iso[data_off..data_off + contents.len()].copy_from_slice(contents);
        iso
    }

    #[test]
    fn test_strict_per_game_serial_rejection() {
        let tmp = std::env::temp_dir().join("test_gow_strict_serials_v1");
        let _ = fs::remove_dir_all(&tmp);
        let _ = fs::create_dir_all(&tmp);

        // Make a 1.1MB ISO identified as God of War II (SCUS_974.81)
        let mut gow2_iso = build_minimal_iso_with_file("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SCUS_974.81;1\n");
        gow2_iso.resize(1024 * 1024 + 4096, 0);
        let gow2_path = tmp.join("wrong_named_as_gow1.iso");
        fs::write(&gow2_path, &gow2_iso).unwrap();

        // Must be rejected for gow1, accepted for gow2!
        let r1 = validate_game_path_for_id("gow1", &gow2_path);
        assert!(r1.is_err(), "GOW2 ISO must NOT be accepted for GOW1");
        assert!(r1.unwrap_err().contains("God of War II"), "Error should name detected game");
        assert!(validate_game_path_for_id("gow2", &gow2_path).is_ok());

        // Make a 1.1MB PSP ISO identified as Ghost of Sparta (UCUS-98737)
        let mut gos_iso = build_minimal_iso_with_file("UMD_DATA.BIN", b"UCUS-98737|GOWGOS|");
        gos_iso.resize(1024 * 1024 + 4096, 0);
        let gos_path = tmp.join("fake_coo.iso");
        fs::write(&gos_path, &gos_iso).unwrap();

        // Must be rejected for gow_coo, accepted for gow_gos!
        let r_coo = validate_game_path_for_id("gow_coo", &gos_path);
        assert!(r_coo.is_err(), "Ghost of Sparta ISO must NOT be accepted for Chains of Olympus");
        assert!(validate_game_path_for_id("gow_gos", &gos_path).is_ok());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_bulk_directory_scan_identifies_games() {
        let tmp = std::env::temp_dir().join("test_gow_bulk_dir_scan_v1");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(tmp.join("ps2")).unwrap();
        fs::create_dir_all(tmp.join("psp")).unwrap();
        fs::create_dir_all(tmp.join("CUSA01715/sce_sys")).unwrap();

        let mut gow1_iso = build_minimal_iso_with_file("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SCUS_973.99;1\n");
        gow1_iso.resize(1024 * 1024 + 4096, 0);
        fs::write(tmp.join("ps2/GOW_Part1.iso"), &gow1_iso).unwrap();

        let mut coo_iso = build_minimal_iso_with_file("UMD_DATA.BIN", b"UCUS-98653|GOWCOO|");
        coo_iso.resize(1024 * 1024 + 4096, 0);
        fs::write(tmp.join("psp/olympus.iso"), &coo_iso).unwrap();

        fs::write(tmp.join("CUSA01715/sce_sys/param.sfo"), b"PARAM_SFO_DATA").unwrap();
        fs::write(tmp.join("CUSA01715/eboot.bin"), vec![0u8; 600_000]).unwrap();

        let matches = scan_directory_for_all_games(&tmp);
        assert!(matches.iter().any(|(id, _)| id == "gow1"));
        assert!(matches.iter().any(|(id, _)| id == "gow_coo"));
        assert!(matches.iter().any(|(id, _)| id == "gow3"));
        assert_eq!(matches.len(), 3);

        let _ = fs::remove_dir_all(&tmp);
    }
}
