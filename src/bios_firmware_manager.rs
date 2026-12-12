use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct Pcsx2BiosItem {
    pub filename: String,
    pub display_name: String,
    pub path: PathBuf,
    pub is_active: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pcsx2SpeedProfile {
    SafeDefault,
    BalancedMtvu,
    MaxPerformance,
}

#[derive(Debug, Clone, Default)]
pub struct Ps3FirmwareInfo {
    pub is_installed: bool,
    pub version_str: String,
    pub vsh_available: bool,
}

pub struct BiosFirmwareManager;

impl BiosFirmwareManager {
    // ----------------------------------------------------
    // PCSX2 (PLAYSTATION 2) BIOS & ENGINE
    // ----------------------------------------------------

    pub fn get_pcsx2_ini_path() -> Option<PathBuf> {
        let pcsx2_dir = crate::platform::locate_pcsx2_config_dir()?;
        let candidates = [
            pcsx2_dir.join("inis/PCSX2.ini"),
            pcsx2_dir.join("PCSX2.ini"),
        ];

        for p in &candidates {
            if p.is_file() {
                return Some(p.clone());
            }
        }

        Some(pcsx2_dir.join("inis/PCSX2.ini"))
    }

    pub fn find_default_pcsx2_bios_dir() -> Option<PathBuf> {
        let mut candidates = Vec::new();
        for root in crate::platform::common_games_roots() {
            candidates.push(root.join("PS2/PS2/bios"));
            candidates.push(root.join("PS2/bios"));
        }
        if let Some(cfg_dir) = crate::platform::locate_pcsx2_config_dir() {
            candidates.push(cfg_dir.join("bios"));
        }
        if let Some(local) = crate::platform::local_data_root_dir() {
            candidates.push(local.join("PCSX2/bios"));
        }
        candidates.into_iter().find(|c| c.is_dir())
    }

    pub fn get_active_bios_name() -> Option<String> {
        let ini_path = Self::get_pcsx2_ini_path()?;
        let content = fs::read_to_string(&ini_path).ok()?;
        let mut in_filenames = false;
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_filenames = trimmed == "[Filenames]";
                continue;
            }
            if in_filenames && (trimmed.starts_with("BIOS =") || trimmed.starts_with("Bios =")) {
                let val = trimmed.split('=').nth(1).unwrap_or("").trim();
                if !val.is_empty() {
                    return Some(val.to_string());
                }
            }
        }
        None
    }

    pub fn get_pcsx2_bios_dir() -> PathBuf {
        if let Some(ini_path) = Self::get_pcsx2_ini_path() {
            if let Ok(content) = fs::read_to_string(&ini_path) {
                let mut in_folders = false;
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with('[') {
                        in_folders = trimmed == "[Folders]";
                        continue;
                    }
                    if in_folders && trimmed.starts_with("Bios =") {
                        let path_str = trimmed["Bios =".len()..].trim();
                        if !path_str.is_empty() {
                            let p = PathBuf::from(path_str);
                            if p.is_absolute() {
                                return p;
                            } else if let Some(parent) = ini_path.parent() {
                                return parent.join(&p);
                            }
                        }
                    }
                }
            }
        }

        if let Some(default_dir) = Self::find_default_pcsx2_bios_dir() {
            return default_dir;
        }

        if let Some(cfg_dir) = crate::platform::locate_pcsx2_config_dir() {
            return cfg_dir.join("bios");
        }

        std::env::temp_dir().join("pcsx2_bios")
    }

    pub fn set_pcsx2_bios_dir(new_dir: &Path) -> Result<(), String> {
        let ini_path = Self::get_pcsx2_ini_path().ok_or("PCSX2.ini bulunamadı")?;
        if !ini_path.is_file() {
            return Err("PCSX2.ini mevcut değil".into());
        }

        let content = fs::read_to_string(&ini_path).map_err(|e| format!("PCSX2.ini okunamadı: {}", e))?;
        let mut new_lines = Vec::new();
        let mut in_folders = false;
        let mut in_filenames = false;
        let mut replaced = false;

        // Check if currently active bios file exists in new_dir
        let active_bios = Self::get_active_bios_name();
        let active_exists_in_new_dir = active_bios
            .as_ref()
            .map(|f| new_dir.join(f).is_file())
            .unwrap_or(false);

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_folders = trimmed == "[Folders]";
                in_filenames = trimmed == "[Filenames]";
                new_lines.push(line.to_string());
                continue;
            }

            if in_folders && trimmed.starts_with("Bios =") {
                new_lines.push(format!("Bios = {}", new_dir.to_string_lossy()));
                replaced = true;
                continue;
            }

            // If active BIOS file is not in the new directory, clear it so stale BIOS isn't active
            if in_filenames && (trimmed.starts_with("BIOS =") || trimmed.starts_with("Bios =")) {
                if active_exists_in_new_dir {
                    new_lines.push(line.to_string());
                } else {
                    new_lines.push("BIOS =".to_string());
                }
                continue;
            }

            new_lines.push(line.to_string());
        }

        if !replaced {
            new_lines.push("\n[Folders]".to_string());
            new_lines.push(format!("Bios = {}", new_dir.to_string_lossy()));
        }

        fs::write(&ini_path, new_lines.join("\n")).map_err(|e| format!("PCSX2.ini kaydedilemedi: {}", e))?;
        Ok(())
    }

    pub fn import_pcsx2_bios_file(src_path: &Path) -> Result<String, String> {
        if !src_path.is_file() {
            return Err("Seçilen dosya mevcut değil veya klasör seçildi.".into());
        }

        let file_name = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("Geçersiz dosya adı.")?
            .to_string();

        let ext = src_path
            .extension()
            .and_then(|s| s.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_default();

        if ext != "bin" && ext != "rom0" && ext != "rom1" && ext != "gz" && ext != "zip" {
            return Err("Geçersiz BIOS dosya formatı. Desteklenen uzantılar: .bin, .rom0, .rom1".into());
        }

        let target_dir = Self::get_pcsx2_bios_dir();
        if !target_dir.exists() {
            let _ = fs::create_dir_all(&target_dir);
        }

        let dest_path = target_dir.join(&file_name);
        fs::copy(src_path, &dest_path).map_err(|e| format!("BIOS dosyası kopyalanamadı: {}", e))?;

        // Automatically set as active BIOS in PCSX2.ini
        Self::set_active_bios(&file_name)?;

        Ok(file_name)
    }

    pub fn scan_pcsx2_bios_dir(target_dir: &Path) -> Vec<Pcsx2BiosItem> {
        let active_bios_name = Self::get_active_bios_name().unwrap_or_default();

        let mut items = Vec::new();
        let mut seen_filenames = Vec::new();

        if !target_dir.is_dir() {
            return items;
        }

        if let Ok(entries) = fs::read_dir(target_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_file() {
                    continue;
                }

                let ext = p
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();

                if ext == "bin" || ext == "rom0" || ext == "rom1" || ext == "gz" || ext == "zip" {
                    let filename = match p.file_name().and_then(|n| n.to_str()) {
                        Some(name) => name.to_string(),
                        None => continue,
                    };

                    if seen_filenames.contains(&filename) {
                        continue;
                    }
                    seen_filenames.push(filename.clone());

                    let is_active = !active_bios_name.is_empty() && filename == active_bios_name;
                    let display_name = Self::format_bios_display_name(&filename);

                    items.push(Pcsx2BiosItem {
                        filename,
                        display_name,
                        path: p,
                        is_active,
                    });
                }
            }
        }

        items.sort_by(|a, b| {
            if a.is_active != b.is_active {
                b.is_active.cmp(&a.is_active)
            } else {
                a.display_name.cmp(&b.display_name)
            }
        });

        items
    }

    pub fn scan_pcsx2_bios() -> Vec<Pcsx2BiosItem> {
        let dir = Self::get_pcsx2_bios_dir();
        Self::scan_pcsx2_bios_dir(&dir)
    }

    fn format_bios_display_name(filename: &str) -> String {
        let f = filename.to_uppercase();
        if f.contains("90001") || f.contains("USA_230") {
            "Sony PlayStation 2 - Kuzey Amerika (USA v2.30 / SCPH-90001)".into()
        } else if f.contains("70004") || f.contains("PAL_200") {
            "Sony PlayStation 2 - Avrupa (Europe PAL v2.00 / SCPH-70004)".into()
        } else if f.contains("77001") {
            "Sony PlayStation 2 - Kuzey Amerika (USA v2.20 / SCPH-77001)".into()
        } else if f.contains("39001") {
            "Sony PlayStation 2 - Kuzey Amerika (USA v1.60 / SCPH-39001)".into()
        } else if f.contains("10000") {
            "Sony PlayStation 2 - Japonya (Japan NTSC-J v1.00 / SCPH-10000)".into()
        } else if f.contains("30004") {
            "Sony PlayStation 2 - Avrupa (Europe PAL v1.60 / SCPH-30004R)".into()
        } else {
            format!("PlayStation 2 BIOS ({})", filename)
        }
    }

    pub fn set_active_bios(filename: &str) -> Result<(), String> {
        let ini_path = Self::get_pcsx2_ini_path().ok_or("PCSX2.ini dosyası bulunamadı")?;
        if !ini_path.is_file() {
            return Err("PCSX2.ini dosyası mevcut değil".into());
        }

        let content = fs::read_to_string(&ini_path).map_err(|e| format!("PCSX2.ini okunamadı: {}", e))?;
        let mut new_lines = Vec::new();
        let mut in_filenames = false;
        let mut replaced = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_filenames = trimmed == "[Filenames]";
                new_lines.push(line.to_string());
                continue;
            }

            if in_filenames && (trimmed.starts_with("BIOS =") || trimmed.starts_with("Bios =")) {
                new_lines.push(format!("BIOS = {}", filename));
                replaced = true;
                continue;
            }

            new_lines.push(line.to_string());
        }

        if !replaced {
            new_lines.push("\n[Filenames]".to_string());
            new_lines.push(format!("BIOS = {}", filename));
        }

        fs::write(&ini_path, new_lines.join("\n")).map_err(|e| format!("PCSX2.ini kaydedilemedi: {}", e))?;
        Ok(())
    }

    pub fn is_fast_boot_enabled() -> bool {
        if let Some(ini_path) = Self::get_pcsx2_ini_path() {
            if let Ok(content) = fs::read_to_string(&ini_path) {
                let mut in_emucore = false;
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with('[') {
                        in_emucore = trimmed == "[EmuCore]";
                        continue;
                    }
                    if in_emucore && trimmed.starts_with("EnableFastBoot =") {
                        return trimmed.contains("true");
                    }
                }
            }
        }
        false
    }

    pub fn set_fast_boot(enabled: bool) -> Result<(), String> {
        let ini_path = Self::get_pcsx2_ini_path().ok_or("PCSX2.ini bulunamadı")?;
        if !ini_path.is_file() {
            return Err("PCSX2.ini mevcut değil".into());
        }

        let content = fs::read_to_string(&ini_path).map_err(|e| format!("PCSX2.ini okunamadı: {}", e))?;
        let mut new_lines = Vec::new();
        let mut in_emucore = false;
        let mut replaced = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_emucore = trimmed == "[EmuCore]";
                new_lines.push(line.to_string());
                continue;
            }

            if in_emucore && trimmed.starts_with("EnableFastBoot =") {
                new_lines.push(format!("EnableFastBoot = {}", enabled));
                replaced = true;
                continue;
            }

            new_lines.push(line.to_string());
        }

        if !replaced {
            new_lines.push("\n[EmuCore]".to_string());
            new_lines.push(format!("EnableFastBoot = {}", enabled));
        }

        fs::write(&ini_path, new_lines.join("\n")).map_err(|e| format!("PCSX2.ini kaydedilemedi: {}", e))?;
        Ok(())
    }

    pub fn apply_speedhack_profile(profile: Pcsx2SpeedProfile) -> Result<(), String> {
        let ini_path = Self::get_pcsx2_ini_path().ok_or("PCSX2.ini bulunamadı")?;
        if !ini_path.is_file() {
            return Err("PCSX2.ini mevcut değil".into());
        }

        let (ee_cycle_rate, ee_cycle_skip, vu_thread, vu1_instant, fast_cdvd) = match profile {
            Pcsx2SpeedProfile::SafeDefault => (0, 0, false, false, false),
            Pcsx2SpeedProfile::BalancedMtvu => (0, 0, true, true, false),
            Pcsx2SpeedProfile::MaxPerformance => (1, 1, true, true, true),
        };

        let content = fs::read_to_string(&ini_path).map_err(|e| format!("PCSX2.ini okunamadı: {}", e))?;
        let mut new_lines = Vec::new();
        let mut in_speedhacks = false;
        let mut has_section = false;

        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') {
                in_speedhacks = trimmed == "[EmuCore/Speedhacks]";
                if in_speedhacks {
                    has_section = true;
                }
                new_lines.push(line.to_string());
                continue;
            }

            if in_speedhacks {
                if trimmed.starts_with("EECycleRate =") {
                    new_lines.push(format!("EECycleRate = {}", ee_cycle_rate));
                    continue;
                }
                if trimmed.starts_with("EECycleSkip =") {
                    new_lines.push(format!("EECycleSkip = {}", ee_cycle_skip));
                    continue;
                }
                if trimmed.starts_with("vuThread =") {
                    new_lines.push(format!("vuThread = {}", vu_thread));
                    continue;
                }
                if trimmed.starts_with("vu1Instant =") {
                    new_lines.push(format!("vu1Instant = {}", vu1_instant));
                    continue;
                }
                if trimmed.starts_with("fastCDVD =") {
                    new_lines.push(format!("fastCDVD = {}", fast_cdvd));
                    continue;
                }
            }

            new_lines.push(line.to_string());
        }

        if !has_section {
            new_lines.push("\n[EmuCore/Speedhacks]".to_string());
            new_lines.push(format!("EECycleRate = {}", ee_cycle_rate));
            new_lines.push(format!("EECycleSkip = {}", ee_cycle_skip));
            new_lines.push(format!("vuThread = {}", vu_thread));
            new_lines.push(format!("vu1Instant = {}", vu1_instant));
            new_lines.push(format!("fastCDVD = {}", fast_cdvd));
        }

        fs::write(&ini_path, new_lines.join("\n")).map_err(|e| format!("PCSX2.ini kaydedilemedi: {}", e))?;
        Ok(())
    }

    // ----------------------------------------------------
    // RPCS3 (PLAYSTATION 3) FIRMWARE & VSH
    // ----------------------------------------------------

    pub fn detect_ps3_firmware() -> Ps3FirmwareInfo {
        let rpcs3_dir = crate::platform::locate_rpcs3_config_dir();
        let version_file = rpcs3_dir.join("dev_flash/vsh/etc/version.txt");
        let vsh_file = rpcs3_dir.join("dev_flash/vsh/module/vsh.self");

        let vsh_available = vsh_file.is_file();

        if version_file.is_file() {
            if let Ok(content) = fs::read_to_string(&version_file) {
                for line in content.lines() {
                    let trimmed = line.trim();
                    if trimmed.starts_with("release:") {
                        let parts: Vec<&str> = trimmed.split(':').collect();
                        if parts.len() >= 2 {
                            let ver_raw = parts[1].trim();
                            // e.g. "04.9000" -> "4.90"
                            let ver_clean = ver_raw
                                .trim_start_matches('0')
                                .trim_end_matches('0')
                                .trim_end_matches('.');
                            let formatted = if ver_clean.is_empty() { "4.90".to_string() } else { ver_clean.to_string() };
                            return Ps3FirmwareInfo {
                                is_installed: true,
                                version_str: format!("v{}", formatted),
                                vsh_available,
                            };
                        }
                    }
                }
                return Ps3FirmwareInfo {
                    is_installed: true,
                    version_str: "v4.90+".to_string(),
                    vsh_available,
                };
            }
        }

        Ps3FirmwareInfo {
            is_installed: false,
            version_str: "Eksik / Yüklü Değil".to_string(),
            vsh_available: false,
        }
    }

    /// Official Sony PlayStation 3 Firmware 4.91 URL
    pub fn get_official_firmware_url() -> &'static str {
        "http://dus01.ps3.update.playstation.net/update/ps3/image/us/2026_0318_a2b60b6ac1d2e49e230144345616927c/PS3UPDAT.PUP"
    }

    /// Silently installs a PS3UPDAT.PUP into RPCS3
    #[allow(dead_code)]
    pub fn install_firmware_pup(pup_path: &Path) -> Result<(), String> {
        Self::install_firmware_pup_with_bin(pup_path, None)
    }

    /// Silently installs a PS3UPDAT.PUP into RPCS3 with stale-log isolation and clean exit handling
    pub fn install_firmware_pup_with_bin(
        pup_path: &Path,
        rpcs3_bin_override: Option<&str>,
    ) -> Result<(), String> {
        if !pup_path.is_file() {
            return Err(format!("Firmware dosyası (.PUP) bulunamadı: {}", pup_path.display()));
        }

        // Verify Sony PS3 PUP header magic (`SCEUF\0`)
        if let Ok(mut f) = fs::File::open(pup_path) {
            use std::io::Read;
            let mut magic = [0u8; 5];
            if f.read_exact(&mut magic).is_err() || &magic != b"SCEUF" {
                return Err(format!(
                    "Geçersiz veya bozuk PS3UPDAT.PUP dosyası (SCEUF başlığı yok): {}",
                    pup_path.display()
                ));
            }
        }

        crate::rpcs3_config::Ps3UpdateEngine::ensure_rpcs3_memory_safety();

        let rpcs3_bin = rpcs3_bin_override
            .map(str::trim)
            .filter(|s| !s.is_empty() && (Path::new(s).is_file() || crate::platform::which_binary(s)))
            .map(str::to_string)
            .unwrap_or_else(|| crate::platform::default_emulator_bin_str("rpcs3"));

        let log_paths = crate::rpcs3_config::Ps3UpdateEngine::collect_rpcs3_log_paths(&rpcs3_bin);
        for lp in &log_paths {
            if lp.is_file() {
                let _ = fs::remove_file(lp);
            }
        }

        let launch_time = std::time::SystemTime::now();
        let mut child = Command::new(&rpcs3_bin)
            .arg("--installfw")
            .arg(pup_path)
            .spawn()
            .map_err(|e| format!("RPCS3 firmware kurulumu başlatılamadı ({}): {}", rpcs3_bin, e))?;

        let start_time = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(240);

        let mut success = false;
        let mut error_msg = String::new();

        while start_time.elapsed() < timeout {
            std::thread::sleep(std::time::Duration::from_millis(400));

            let mut log_success = false;
            let mut log_error: Option<String> = None;
            for lp in &log_paths {
                let is_fresh = fs::metadata(lp)
                    .and_then(|m| m.modified())
                    .map(|mt| mt + std::time::Duration::from_secs(1) >= launch_time)
                    .unwrap_or(false);
                if !is_fresh {
                    continue;
                }
                if let Ok(log_content) = std::fs::read_to_string(lp) {
                    if log_content.contains("Successfully installed firmware")
                        || log_content.contains("Firmware installed successfully")
                        || log_content.contains("Firmware successfully installed")
                        || log_content.contains("Installed firmware version")
                    {
                        log_success = true;
                        break;
                    }

                    if log_content.contains("Failed to install firmware")
                        || log_content.contains("SIG: Thread terminated due to fatal error")
                    {
                        log_error = Some("RPCS3 firmware kurulumunda hata tespit edildi.".into());
                        break;
                    }
                }
            }

            if log_success {
                std::thread::sleep(std::time::Duration::from_millis(800));
                crate::rpcs3_config::Ps3UpdateEngine::terminate_rpcs3_gracefully(&mut child);
                success = true;
                break;
            }

            if let Some(err) = log_error {
                crate::rpcs3_config::Ps3UpdateEngine::terminate_rpcs3_gracefully(&mut child);
                error_msg = err;
                break;
            }

            if let Ok(Some(status)) = child.try_wait() {
                if status.success() {
                    success = true;
                } else {
                    error_msg = format!("RPCS3 işlem çıkış kodu: {}", status);
                }
                break;
            }
        }

        if success {
            Ok(())
        } else if !error_msg.is_empty() {
            Err(format!("Firmware kurulumu başarısız: {}", error_msg))
        } else {
            crate::rpcs3_config::Ps3UpdateEngine::terminate_rpcs3_gracefully(&mut child);
            Err("Firmware kurulumu zaman aşımına uğradı.".into())
        }
    }

    /// Launches Virtual PS3 XMB / VSH environment
    pub fn launch_virtual_ps3_vsh() -> Result<std::process::Child, String> {
        let rpcs3_dir = crate::platform::locate_rpcs3_config_dir();
        let vsh_file = rpcs3_dir.join("dev_flash/vsh/module/vsh.self");
        let rpcs3_bin = crate::platform::default_emulator_bin_str("rpcs3");

        let mut cmd = Command::new(&rpcs3_bin);
        if vsh_file.is_file() {
            cmd.arg(&vsh_file);
        } else {
            cmd.arg("--vsh");
        }

        let child = cmd.spawn().map_err(|e| format!("Sanal PS3 sistemi (XMB/VSH) başlatılamadı ({}): {}", rpcs3_bin, e))?;
        Ok(child)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pcsx2_bios_scan_empty_for_random_dir() {
        let temp_dir = std::env::temp_dir().join("test_empty_bios_dir_random");
        let _ = fs::create_dir_all(&temp_dir);
        let bioses = BiosFirmwareManager::scan_pcsx2_bios_dir(&temp_dir);
        assert_eq!(bioses.len(), 0, "Rastgele boş klasörde hiçbir BIOS bulunmamalı!");
        let _ = fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_pcsx2_bios_scan_finds_real_dumps() {
        if let Some(candidate) = BiosFirmwareManager::find_default_pcsx2_bios_dir() {
            let bioses = BiosFirmwareManager::scan_pcsx2_bios_dir(&candidate);
            println!("Found PCSX2 BIOS count in {:?}: {}", candidate, bioses.len());
            for b in &bioses {
                println!("  - {} -> Active: {}", b.display_name, b.is_active);
            }
            assert!(!bioses.is_empty(), "Gerçek BIOS klasöründe dump'lar tespit edilmeli!");
        }
    }

    #[test]
    fn test_detect_real_ps3_firmware() {
        let fw = BiosFirmwareManager::detect_ps3_firmware();
        println!("PS3 Firmware Info: {:?}", fw);
        assert!(fw.is_installed);
        assert!(fw.vsh_available);
    }
}
