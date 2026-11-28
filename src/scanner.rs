use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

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

        if file_name == "gow3-launcher" || file_name == "gow3-launcher-win.exe" {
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
                return Ok(path.to_path_buf());
            } else {
                return Err("Seçilen EBOOT.BIN geçerli bir God of War III PS4 dizin yapısında değil (sce_sys veya oyun yapısı eksik).".into());
            }
        }

        return Ok(path.to_path_buf());
    }

    if path.is_dir() {
        if is_valid_gow3_dir(path) {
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

/// Strict validator for God of War: Ascension (Directory containing PS3_GAME or PS3_DISC.SFB, or ISO)
pub fn validate_ascension_path(path: &Path) -> Result<PathBuf, String> {
    if !path.exists() {
        return Err(format!("Belirtilen dosya veya dizin bulunamadı: {}", path.display()));
    }

    if path.is_dir() {
        let has_game_dir = path.join("PS3_GAME").is_dir() || path.join("ps3_game").is_dir();
        let has_disc_sfb = path.join("PS3_DISC.SFB").is_file() || path.join("ps3_disc.sfb").is_file();

        if has_game_dir || has_disc_sfb {
            return Ok(path.to_path_buf());
        }

        // Check if user selected parent directory containing an Ascension child folder
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                let sub = entry.path();
                if sub.is_dir() {
                    let sub_game = sub.join("PS3_GAME").is_dir() || sub.join("ps3_game").is_dir();
                    let sub_sfb = sub.join("PS3_DISC.SFB").is_file() || sub.join("ps3_disc.sfb").is_file();
                    if sub_game || sub_sfb {
                        return Ok(sub);
                    }
                }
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
                return Ok(parent.to_path_buf());
            }
        }

        let ext = path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if ext == "iso" {
            return Ok(path.to_path_buf());
        }

        return Err("Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı".into());
    }

    Err("Geçersiz Ascension oyun dizini: PS3_GAME yapısı bulunamadı".into())
}

/// Validates path according to game ID rules
pub fn validate_game_path_for_id(game_id: &str, path: &Path) -> Result<PathBuf, String> {
    match game_id {
        "gow1" | "gow2" => validate_ps2_path(path),
        "gow_coo" | "gow_gos" => validate_psp_path(path),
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

/// Evaluates current link status for a game item
pub fn get_game_link_status(game_id: &str, game_path: &str, base_dir: &Path) -> GameLinkStatus {
    if game_id == "gow3" {
        if !game_path.is_empty() {
            let p = Path::new(game_path);
            if p.exists() {
                if validate_gow3_path(p).is_ok() {
                    return GameLinkStatus::Ready;
                }
                return GameLinkStatus::NotFound;
            } else {
                return GameLinkStatus::NotFound;
            }
        }

        // Check if GOW3 is auto-detectable in common locations
        if scan_for_gow3(base_dir).is_some()
            || base_dir.join("../gow3-launcher").exists()
            || base_dir.join("../gow3-linux/gow3-launcher").exists()
            || Path::new("/home/screamangel/İndirilenler/GOW3 Emu Linux/CUSA01715/eboot.bin").exists()
            || Path::new("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher").exists()
        {
            return GameLinkStatus::Ready;
        }

        return GameLinkStatus::NeedsLinking;
    }

    if game_path.is_empty() {
        return GameLinkStatus::NeedsLinking;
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
        PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/CUSA01715"),
    ];

    if let Some(parent) = base_dir.parent() {
        check_dirs.push(parent.join("CUSA01715"));
        check_dirs.push(parent.join("gow3-linux/CUSA01715"));
        check_dirs.push(parent.to_path_buf());
    }

    if let Ok(home) = std::env::var("HOME") {
        let home_p = PathBuf::from(&home);
        check_dirs.push(home_p.join("Games/CUSA01715"));
        check_dirs.push(home_p.join("Games/God of War 3/CUSA01715"));
        check_dirs.push(home_p.join("İndirilenler/GOW3 Emu Linux/CUSA01715"));
        check_dirs.push(home_p.join("Downloads/GOW3 Emu Linux/CUSA01715"));
        check_dirs.push(home_p.join(".local/share/shadPS4/games/CUSA01715"));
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

    // Extended mount point scan
    for root_str in &["/run/media", "/media", "/mnt"] {
        let mount_p = PathBuf::from(root_str);
        if mount_p.is_dir() {
            if let Ok(entries) = fs::read_dir(&mount_p) {
                for entry in entries.flatten() {
                    let sub = entry.path();
                    let candidate = sub.join("CUSA01715");
                    if is_valid_gow3_dir(&candidate) {
                        return Some(candidate.join("eboot.bin"));
                    }
                }
            }
        }
    }

    None
}

pub fn scan_available_emulators() -> HashMap<String, String> {
    let mut map = HashMap::new();

    let candidates = [
        ("pcsx2", vec!["/usr/bin/pcsx2", "/usr/bin/pcsx2-qt", "/usr/local/bin/pcsx2"]),
        ("rpcs3", vec!["/usr/bin/rpcs3", "/usr/local/bin/rpcs3", "/var/lib/flatpak/exports/bin/net.rpcs3.RPCS3"]),
        ("ppsspp", vec!["/usr/bin/ppsspp", "/usr/bin/PPSSPPSDL", "/usr/bin/ppsspp-qt"]),
        ("shadps4", vec!["/usr/bin/shadps4", "/usr/local/bin/shadps4"]),
    ];

    for (emu_key, paths) in candidates {
        for p in paths {
            if Path::new(p).is_file() {
                map.insert(emu_key.to_string(), p.to_string());
                break;
            }
        }
    }

    map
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
}
