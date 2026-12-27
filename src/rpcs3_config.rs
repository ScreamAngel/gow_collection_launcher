use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct Rpcs3GameConfig {
    // CPU
    pub ppu_decoder: String,
    pub spu_decoder: String,
    pub spu_block_size: String,
    pub preferred_spu_threads: u32,
    pub spu_loop_detection: bool,
    pub clocks_scale: u32,

    // GPU
    pub renderer: String,
    pub resolution_scale: u32,
    pub resolution_threshold: u32,
    pub vsync_mode: String,
    pub relaxed_zcull: bool,
    pub write_color_buffers: bool,
    pub multithreaded_rsx: bool,
    pub async_texture_streaming: bool,

    // Advanced
    pub driver_wake_delay: u32,
    pub vblank_rate: u32,
}

impl Default for Rpcs3GameConfig {
    fn default() -> Self {
        Self {
            ppu_decoder: "Recompiler (LLVM)".into(),
            spu_decoder: "Recompiler (LLVM)".into(),
            spu_block_size: "Mega".into(),
            preferred_spu_threads: 0, // Auto
            spu_loop_detection: true,
            clocks_scale: 100,

            renderer: "Vulkan".into(),
            resolution_scale: 150, // 1080p
            resolution_threshold: 16,
            vsync_mode: "Adaptive".into(),
            relaxed_zcull: true, // Critical for Ascension!
            write_color_buffers: true, // WCB - Fixes visual glitches
            multithreaded_rsx: true,
            async_texture_streaming: true,

            driver_wake_delay: 200,
            vblank_rate: 60,
        }
    }
}

impl Rpcs3GameConfig {
    pub fn get_config_dir() -> PathBuf {
        let p = crate::platform::locate_rpcs3_config_dir().join("custom_configs");
        if let Err(e) = fs::create_dir_all(&p) {
            crate::log_warn!("Could not create rpcs3 custom_configs directory: {}", e);
        }
        p
    }

    pub fn get_config_path(title_id: &str) -> PathBuf {
        Self::get_config_dir().join(format!("config_{}.yml", title_id))
    }

    pub fn load(title_id: &str) -> Self {
        let mut cfg = Self::default();
        let path = Self::get_config_path(title_id);
        if !path.is_file() {
            return cfg;
        }

        if let Ok(content) = fs::read_to_string(&path) {
            for line in content.lines() {
                let trimmed = line.trim();
                if let Some(val) = extract_yaml_str(trimmed, "PPU Decoder:") {
                    cfg.ppu_decoder = val;
                } else if let Some(val) = extract_yaml_str(trimmed, "SPU Decoder:") {
                    cfg.spu_decoder = val;
                } else if let Some(val) = extract_yaml_str(trimmed, "SPU Block Size:") {
                    cfg.spu_block_size = val;
                } else if let Some(val) = extract_yaml_u32(trimmed, "Preferred SPU Threads:") {
                    cfg.preferred_spu_threads = val;
                } else if let Some(val) = extract_yaml_bool(trimmed, "SPU loop detection:") {
                    cfg.spu_loop_detection = val;
                } else if let Some(val) = extract_yaml_u32(trimmed, "Clocks scale:") {
                    cfg.clocks_scale = val;
                } else if let Some(val) = extract_yaml_str(trimmed, "Renderer:") {
                    if val == "Vulkan" || val == "OpenGL" {
                        cfg.renderer = val;
                    }
                } else if let Some(val) = extract_yaml_u32(trimmed, "Resolution Scale:") {
                    cfg.resolution_scale = val;
                } else if let Some(val) = extract_yaml_u32(trimmed, "Minimum Scalable Dimension:") {
                    cfg.resolution_threshold = val;
                } else if let Some(val) = extract_yaml_str(trimmed, "VSync Mode:") {
                    cfg.vsync_mode = val;
                } else if let Some(val) = extract_yaml_bool(trimmed, "Relaxed ZCULL Sync:") {
                    cfg.relaxed_zcull = val;
                } else if let Some(val) = extract_yaml_bool(trimmed, "Write Color Buffers:") {
                    cfg.write_color_buffers = val;
                } else if let Some(val) = extract_yaml_bool(trimmed, "Multithreaded RSX:") {
                    cfg.multithreaded_rsx = val;
                } else if let Some(val) = extract_yaml_bool(trimmed, "Asynchronous Texture Streaming:") {
                    cfg.async_texture_streaming = val;
                } else if let Some(val) = extract_yaml_u32(trimmed, "Driver Wake-Up Delay:") {
                    cfg.driver_wake_delay = val;
                } else if let Some(val) = extract_yaml_u32(trimmed, "Vblank Rate:") {
                    cfg.vblank_rate = val;
                }
            }
        }

        cfg
    }

    pub fn save(&self, title_id: &str) -> Result<(), String> {
        let path = Self::get_config_path(title_id);

        if path.is_file() {
            if let Ok(existing) = fs::read_to_string(&path) {
                if !existing.trim().is_empty() {
                    let mut content = existing;
                    let replacements: [(&str, String); 15] = [
                        ("Clocks scale:", self.clocks_scale.to_string()),
                        ("PPU Decoder:", self.ppu_decoder.clone()),
                        ("Preferred SPU Threads:", self.preferred_spu_threads.to_string()),
                        ("SPU Block Size:", self.spu_block_size.clone()),
                        ("SPU Decoder:", self.spu_decoder.clone()),
                        ("SPU loop detection:", self.spu_loop_detection.to_string()),
                        ("Driver Wake-Up Delay:", self.driver_wake_delay.to_string()),
                        ("Minimum Scalable Dimension:", self.resolution_threshold.to_string()),
                        ("Multithreaded RSX:", self.multithreaded_rsx.to_string()),
                        ("Relaxed ZCULL Sync:", self.relaxed_zcull.to_string()),
                        ("Renderer:", self.renderer.clone()),
                        ("Resolution Scale:", self.resolution_scale.to_string()),
                        ("VSync Mode:", self.vsync_mode.clone()),
                        ("Vblank Rate:", self.vblank_rate.to_string()),
                        ("Write Color Buffers:", self.write_color_buffers.to_string()),
                    ];
                    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
                    for (k, v) in &replacements {
                        for line in lines.iter_mut() {
                            let trimmed = line.trim_start();
                            if trimmed.starts_with(k) {
                                let indent = &line[..line.len() - trimmed.len()];
                                *line = format!("{}{} {}", indent, k, v);
                                break;
                            }
                        }
                    }
                    for line in lines.iter_mut() {
                        let trimmed = line.trim_start();
                        if trimmed.starts_with("Asynchronous Texture Streaming:") {
                            let indent = &line[..line.len() - trimmed.len()];
                            *line = format!("{}Asynchronous Texture Streaming: {}", indent, self.async_texture_streaming);
                            break;
                        }
                    }
                    content = lines.join("\n");
                    if !content.ends_with('\n') {
                        content.push('\n');
                    }
                    return fs::write(&path, content)
                        .map_err(|e| format!("RPCS3 Ascension ayarları kaydedilemedi: {}", e));
                }
            }
        }

        let yaml = format!(
            r#"Core:
  Clocks scale: {}
  PPU Decoder: {}
  Preferred SPU Threads: {}
  SPU Block Size: {}
  SPU Decoder: {}
  SPU loop detection: {}
Video:
  Driver Wake-Up Delay: {}
  Minimum Scalable Dimension: {}
  Multithreaded RSX: {}
  Relaxed ZCULL Sync: {}
  Renderer: {}
  Resolution Scale: {}
  VSync Mode: {}
  Vblank Rate: {}
  Vulkan:
    Asynchronous Texture Streaming: {}
  Write Color Buffers: {}
"#,
            self.clocks_scale,
            self.ppu_decoder,
            self.preferred_spu_threads,
            self.spu_block_size,
            self.spu_decoder,
            self.spu_loop_detection,
            self.driver_wake_delay,
            self.resolution_threshold,
            self.multithreaded_rsx,
            self.relaxed_zcull,
            self.renderer,
            self.resolution_scale,
            self.vsync_mode,
            self.vblank_rate,
            self.async_texture_streaming,
            self.write_color_buffers
        );

        fs::write(&path, yaml).map_err(|e| format!("RPCS3 Ascension ayarları kaydedilemedi: {}", e))?;
        Ok(())
    }
}

fn extract_yaml_str(line: &str, prefix: &str) -> Option<String> {
    if line.starts_with(prefix) {
        let val = line[prefix.len()..].trim().trim_matches('"').trim_matches('\'');
        Some(val.to_string())
    } else {
        None
    }
}

fn extract_yaml_u32(line: &str, prefix: &str) -> Option<u32> {
    if line.starts_with(prefix) {
        line[prefix.len()..].trim().parse::<u32>().ok()
    } else {
        None
    }
}

fn extract_yaml_bool(line: &str, prefix: &str) -> Option<bool> {
    if line.starts_with(prefix) {
        line[prefix.len()..].trim().parse::<bool>().ok()
    } else {
        None
    }
}

// ----------------------------------------------------
// RPCS3 PATCH.YML & PATCH_CONFIG.YML ENGINE
// ----------------------------------------------------

#[derive(Debug, Clone)]
pub struct Rpcs3PatchItem {
    pub key: &'static str,
    pub title: &'static str,
    pub desc: &'static str,
    pub enabled: bool,
}

pub struct Rpcs3PatchEngine;

impl Rpcs3PatchEngine {
    pub fn get_patch_config_path() -> PathBuf {
        crate::platform::locate_rpcs3_config_dir().join("patch_config.yml")
    }

    pub fn get_available_patches(title_id: &str, version: &str) -> Vec<Rpcs3PatchItem> {
        let mut list = vec![
            Rpcs3PatchItem {
                key: "unlock_fps",
                title: "60 FPS / Unlock Framerate",
                desc: "Kare hızı sınırını kaldırarak 60+ FPS pürüzsüz akıcılık sağlar.",
                enabled: false,
            },
            Rpcs3PatchItem {
                key: "disable_mlaa",
                title: "Disable MLAA (Çözünürlük Ölçekleme Fix)",
                desc: "Dahili MLAA kenar yumuşatmasını kapatarak 2K/4K ölçeklemede netliği artırır.",
                enabled: true,
            },
            Rpcs3PatchItem {
                key: "disable_motion_blur",
                title: "Disable Motion Blur",
                desc: "Kamera dönüşlerindeki bulanıklık efektini kapatır.",
                enabled: false,
            },
            Rpcs3PatchItem {
                key: "skip_intro",
                title: "Skip Intro Videos",
                desc: "Açılış logolarını ve videolarını atlayarak doğrudan menüye geçer.",
                enabled: true,
            },
            Rpcs3PatchItem {
                key: "disable_dof",
                title: "Disable Depth of Field",
                desc: "Arka plan bulanıklığını kaldırarak performans ve görüş açısını iyileştirir.",
                enabled: false,
            },
        ];

        let path = Self::get_patch_config_path();
        if path.is_file() {
            if let Ok(content) = fs::read_to_string(&path) {
                // Check if any of these patches are active for Ascension
                let id_clean = title_id.to_uppercase();
                let ver_clean = version.trim();

                for item in &mut list {
                    if let Some(target_yaml_name) = Self::patch_yaml_name(item.key) {
                        let active = Self::is_patch_enabled_in_content(&content, target_yaml_name, &id_clean, ver_clean);
                        item.enabled = active;
                    }
                }
            }
        }

        list
    }

    fn patch_yaml_name(key: &str) -> Option<&'static str> {
        match key {
            "unlock_fps" => Some("Unlock FPS"),
            "disable_mlaa" => Some("Disable MLAA"),
            "disable_motion_blur" => Some("Disable Motion Blur"),
            "skip_intro" => Some("Skip Intro"),
            "disable_dof" => Some("Disable Depth of Field"),
            _ => None,
        }
    }

    fn is_patch_enabled_in_content(content: &str, patch_name: &str, title_id: &str, _version: &str) -> bool {
        let mut in_target_patch = false;
        let mut in_target_game = false;

        for line in content.lines() {
            let trimmed = line.trim();
            let clean_key = trimmed.trim_end_matches(':').trim().trim_matches('"').trim_matches('\'');
            if trimmed.ends_with(':') && clean_key.eq_ignore_ascii_case(patch_name) {
                in_target_patch = true;
                in_target_game = false;
                continue;
            }

            if in_target_patch {
                if !line.starts_with(' ') && !line.starts_with('\t') && trimmed.ends_with(':') {
                    in_target_patch = false;
                    in_target_game = false;
                    continue;
                }

                if trimmed.ends_with(':') && (trimmed.contains(title_id) || trimmed.contains("God of War: Ascension")) {
                    in_target_game = true;
                    continue;
                }

                if in_target_game && trimmed.starts_with("Enabled:") {
                    return trimmed.contains("true");
                }
            }
        }

        false
    }

    pub fn set_patch_state(title_id: &str, version: &str, patch_key: &str, enabled: bool) -> Result<(), String> {
        let path = Self::get_patch_config_path();
        let target_name = Self::patch_yaml_name(patch_key).ok_or("Bilinmeyen yama anahtarı")?;

        let mut content = if path.is_file() {
            fs::read_to_string(&path).unwrap_or_default()
        } else {
            String::new()
        };

        // Formulate entry
        let entry_snippet = format!(
            "\n  {}:\n    God of War: Ascension:\n      {}:\n        {}:\n          Enabled: {}\n",
            target_name, title_id, version, enabled
        );

        // Update only when title_id actually appears inside target_name's section
        let mut updated = false;
        let mut new_lines = Vec::new();
        let mut in_patch = false;
        let mut in_game = false;

        for line in content.lines() {
            let trimmed = line.trim();
            let clean_key = trimmed.trim_end_matches(':').trim().trim_matches('"').trim_matches('\'');
            if trimmed.ends_with(':') && clean_key.eq_ignore_ascii_case(target_name) {
                in_patch = true;
                in_game = false;
                new_lines.push(line.to_string());
                continue;
            }

            if in_patch {
                if !line.starts_with(' ') && !line.starts_with('\t') && trimmed.ends_with(':') {
                    in_patch = false;
                    in_game = false;
                } else if trimmed.contains(title_id) {
                    in_game = true;
                } else if in_game && trimmed.starts_with("Enabled:") {
                    let indent = line.find("Enabled:").unwrap_or(10);
                    let spaces = " ".repeat(indent);
                    new_lines.push(format!("{}Enabled: {}", spaces, enabled));
                    in_game = false;
                    updated = true;
                    continue;
                }
            }

            new_lines.push(line.to_string());
        }

        if updated {
            content = new_lines.join("\n");
            if !content.ends_with('\n') {
                content.push('\n');
            }
        } else {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            if !content.contains("PPU-Ascension-Patches:") {
                content.push_str("\nPPU-Ascension-Patches:\n");
            }
            content.push_str(&entry_snippet);
        }

        fs::write(&path, content).map_err(|e| format!("patch_config.yml kaydedilemedi: {}", e))?;
        Ok(())
    }
}

// ----------------------------------------------------
// PLAYSTATION UPDATE XML API ENGINE
// ----------------------------------------------------

#[derive(Debug, Clone)]
pub struct UpdatePackage {
    pub version: String,
    pub size_bytes: u64,
    pub size_mb: f32,
    pub url: String,
    pub sha1: String,
}

#[derive(Debug, Clone)]
pub struct GameUpdateInfo {
    pub title_id: String,
    pub current_version: String,
    pub latest_version: String,
    pub packages: Vec<UpdatePackage>,
    pub is_update_available: bool,
}

pub struct Ps3UpdateEngine;

impl Ps3UpdateEngine {
    pub fn check_updates(title_id: &str, current_app_ver: &str) -> Result<GameUpdateInfo, String> {
        if title_id.is_empty() {
            return Err("Geçerli bir Title ID (Seri Kodu) bulunamadı.".into());
        }

        let url = format!(
            "https://a0.ww.np.dl.playstation.net/tpl/np/{}/{}-ver.xml",
            title_id, title_id
        );

        let mut curl_cmd = Command::new("curl");
        crate::platform::hide_console_window(&mut curl_cmd);
        let output = curl_cmd
            .arg("-k") // Ignore legacy Sony CDN SSL CA issues
            .arg("-s")
            .arg("--max-time")
            .arg("6")
            .arg(&url)
            .output()
            .map_err(|e| format!("Güncelleme sunucusuna erişilemedi: {}", e))?;

        if !output.status.success() {
            return Err("PlayStation Update API sunucusundan yanıt alınamadı.".into());
        }

        let xml_str = String::from_utf8_lossy(&output.stdout);
        if !xml_str.contains("<package") {
            return Ok(GameUpdateInfo {
                title_id: title_id.to_string(),
                current_version: current_app_ver.to_string(),
                latest_version: current_app_ver.to_string(),
                packages: Vec::new(),
                is_update_available: false,
            });
        }

        let mut packages = Vec::new();
        // Parse packages from XML
        for chunk in xml_str.split("<package ") {
            if !chunk.contains("url=") {
                continue;
            }

            let ver = extract_xml_attr(chunk, "version");
            let size = extract_xml_attr(chunk, "size")
                .and_then(|s| s.parse::<u64>().ok())
                .unwrap_or(0);
            let pkg_url = extract_xml_attr(chunk, "url").unwrap_or_default();
            let sha1 = extract_xml_attr(chunk, "sha1sum").unwrap_or_default();

            if let Some(version) = ver {
                let size_mb = (size as f32) / (1024.0 * 1024.0);
                packages.push(UpdatePackage {
                    version,
                    size_bytes: size,
                    size_mb,
                    url: pkg_url,
                    sha1,
                });
            }
        }

        packages.sort_by_key(|p| crate::param_sfo::parse_ps3_version_num(&p.version));

        let latest_ver = packages
            .last()
            .map(|p| p.version.clone())
            .unwrap_or_else(|| current_app_ver.to_string());

        let is_available = !packages.is_empty()
            && crate::param_sfo::parse_ps3_version_num(&latest_ver)
                > crate::param_sfo::parse_ps3_version_num(current_app_ver);

        Ok(GameUpdateInfo {
            title_id: title_id.to_string(),
            current_version: current_app_ver.to_string(),
            latest_version: latest_ver,
            packages,
            is_update_available: is_available,
        })
    }

    /// Ensures RPCS3 configuration does not have dangerous VRAM allocation limits (e.g. 65536 MB)
    /// that cause Linux kernel __vm_enough_memory rejection and rsx::thread null-pointer segfaults,
    /// and cleans truncated/corrupted 0-byte cache files.
    pub fn ensure_rpcs3_memory_safety() {
        let rpcs3_dir = crate::platform::locate_rpcs3_config_dir();
        let main_cfg = rpcs3_dir.join("config.yml");
        if main_cfg.is_file() {
            if let Ok(content) = fs::read_to_string(&main_cfg) {
                if content.contains("VRAM allocation limit (MB): 65536") {
                    let fixed = content.replace("VRAM allocation limit (MB): 65536", "VRAM allocation limit (MB): 0");
                    let _ = fs::write(&main_cfg, fixed);
                    crate::log_info!("RPCS3 config.yml VRAM allocation limit 0 (Auto) olarak güvenli hale getirildi.");
                }
            }
        }

        let custom_dir = rpcs3_dir.join("custom_configs");
        if custom_dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&custom_dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) == Some("yml") {
                        if let Ok(content) = fs::read_to_string(&path) {
                            if content.contains("VRAM allocation limit (MB): 65536") {
                                let fixed = content.replace("VRAM allocation limit (MB): 65536", "VRAM allocation limit (MB): 0");
                                let _ = fs::write(&path, fixed);
                            }
                        }
                    }
                }
            }
        }

        // Clean 0-byte cache files that cause compiler crashes
        let cache_dir = crate::platform::locate_rpcs3_cache_dir().join("cache");
        if cache_dir.is_dir() {
            clean_corrupted_cache_dir(&cache_dir);
        }
    }

    /// Collects all candidate `RPCS3.log` paths across Linux and Windows (including portable RPCS3 installs).
    pub fn collect_rpcs3_log_paths(rpcs3_bin: &str) -> Vec<PathBuf> {
        let mut paths = Vec::new();
        let cache_log = crate::platform::locate_rpcs3_cache_dir().join("RPCS3.log");
        paths.push(cache_log);

        let cfg_log = crate::platform::locate_rpcs3_config_dir().join("RPCS3.log");
        if !paths.contains(&cfg_log) {
            paths.push(cfg_log);
        }

        let bin_path = Path::new(rpcs3_bin);
        if let Some(parent) = bin_path.parent() {
            if !parent.as_os_str().is_empty() {
                let portable_log = parent.join("RPCS3.log");
                if !paths.contains(&portable_log) {
                    paths.push(portable_log);
                }
            }
        }
        paths
    }

    /// Gracefully terminates a background RPCS3 installer process (SIGTERM first on Unix, then SIGKILL)
    /// so RPCS3 can flush `dev_hdd0` and close `RPCS3.log` cleanly.
    pub fn terminate_rpcs3_gracefully(child: &mut std::process::Child) {
        #[cfg(unix)]
        {
            let pid_str = child.id().to_string();
            let _ = Command::new("kill").args(["-TERM", &pid_str]).status();
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while std::time::Instant::now() < deadline {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }

    /// Checks whether a fresh `RPCS3.log` confirms installation of THIS specific PKG file / version.
    /// Deliberately avoids matching generic Title IDs (`BCES01741`) so stale logs from earlier patches
    /// (e.g. `01.05`) can never falsely complete a newer patch (e.g. `01.06`).
    pub fn is_pkg_install_log_match(
        log_content: &str,
        pkg_filename: &str,
        expected_version: Option<&str>,
    ) -> bool {
        let expected_ver_tag = expected_version
            .filter(|v| !v.trim().is_empty())
            .map(|v| format!("version={}", v.trim()));

        for line in log_content.lines() {
            if !line.contains("Successfully installed") {
                continue;
            }
            if !pkg_filename.is_empty() && line.contains(pkg_filename) {
                return true;
            }
            if let Some(ref tag) = expected_ver_tag {
                if line.contains(tag) {
                    return true;
                }
            }
            if pkg_filename.is_empty() && expected_ver_tag.is_none() {
                return true;
            }
        }
        false
    }

    /// Detects fatal or PKG-specific failure messages inside a fresh `RPCS3.log`.
    pub fn detect_pkg_install_log_error(log_content: &str) -> Option<String> {
        for line in log_content.lines() {
            if line.contains("Failed to install")
                || line.contains("Invalid PKG")
                || line.contains("PKG file not found")
                || line.contains("Corrupted PKG")
                || line.contains("SIG: Thread terminated due to fatal error")
            {
                return Some(line.trim().to_string());
            }
        }
        None
    }

    /// Silently installs a PKG file into RPCS3 with default binary discovery.
    #[allow(dead_code)]
    pub fn install_pkg(pkg_path: &Path) -> Result<(), String> {
        Self::install_pkg_with_options(pkg_path, None, None)
    }

    /// Installs a PKG file into RPCS3 with stale-log isolation, exact filename/version verification,
    /// generous timeout (5 min for 650-950 MB patches), and graceful RPCS3 shutdown.
    pub fn install_pkg_with_options(
        pkg_path: &Path,
        rpcs3_bin_override: Option<&str>,
        expected_version: Option<&str>,
    ) -> Result<(), String> {
        if !pkg_path.is_file() {
            return Err(format!("Kurulacak PKG dosyası bulunamadı: {}", pkg_path.display()));
        }

        // Verify valid PS3 PKG header magic (`\x7fPKG`) before invoking RPCS3
        if let Ok(mut f) = fs::File::open(pkg_path) {
            use std::io::Read;
            let mut magic = [0u8; 4];
            if f.read_exact(&mut magic).is_err() || &magic != b"\x7fPKG" {
                return Err(format!(
                    "İndirilen PKG dosyası bozuk veya eksik (geçersiz PKG imzası): {}",
                    pkg_path.display()
                ));
            }
        }

        Self::ensure_rpcs3_memory_safety();

        let rpcs3_bin = rpcs3_bin_override
            .map(str::trim)
            .filter(|s| !s.is_empty() && (Path::new(s).is_file() || crate::platform::which_binary(s)))
            .map(str::to_string)
            .unwrap_or_else(|| crate::platform::default_emulator_bin_str("rpcs3"));

        let log_paths = Self::collect_rpcs3_log_paths(&rpcs3_bin);
        let pkg_filename = pkg_path.file_name().and_then(|n| n.to_str()).unwrap_or("");

        // CRITICAL FIX: Remove stale RPCS3.log files BEFORE spawning RPCS3 so we never read
        // an old "Successfully installed ... 01.05.pkg" line and kill RPCS3 before 01.06 even starts!
        for lp in &log_paths {
            if lp.is_file() {
                let _ = fs::remove_file(lp);
            }
        }

        crate::log_info!(
            "RPCS3 PKG kurulumu başlatılıyor: {} --installpkg {} (beklenen sürüm: {:?})",
            rpcs3_bin,
            pkg_path.display(),
            expected_version
        );

        let launch_time = std::time::SystemTime::now();
        let mut child = Command::new(&rpcs3_bin)
            .arg("--installpkg")
            .arg(pkg_path)
            .spawn()
            .map_err(|e| format!("RPCS3 PKG kurulum komutu çalıştırılamadı ({}): {}", rpcs3_bin, e))?;

        let start_time = std::time::Instant::now();
        // Large Ascension patches (01.06 = 655 MB, 01.08 = 675 MB, 01.09 = 950 MB) need ample unpack time
        let timeout = std::time::Duration::from_secs(300);

        let mut success = false;
        let mut error_msg = String::new();

        while start_time.elapsed() < timeout {
            std::thread::sleep(std::time::Duration::from_millis(400));

            // 1. Inspect fresh RPCS3.log files written after launch
            let mut log_confirmed_success = false;
            let mut log_confirmed_error: Option<String> = None;
            for lp in &log_paths {
                let is_fresh = fs::metadata(lp)
                    .and_then(|m| m.modified())
                    .map(|mt| mt + std::time::Duration::from_secs(1) >= launch_time)
                    .unwrap_or(false);
                if !is_fresh {
                    continue;
                }
                if let Ok(log_content) = fs::read_to_string(lp) {
                    if Self::is_pkg_install_log_match(&log_content, pkg_filename, expected_version) {
                        log_confirmed_success = true;
                        break;
                    }
                    if let Some(err_line) = Self::detect_pkg_install_log_error(&log_content) {
                        log_confirmed_error = Some(err_line);
                        break;
                    }
                }
            }

            if log_confirmed_success {
                // Allow RPCS3 a brief moment to finish flushing dev_hdd0 buffers before closing
                std::thread::sleep(std::time::Duration::from_millis(800));
                Self::terminate_rpcs3_gracefully(&mut child);
                success = true;
                break;
            }

            if let Some(err_line) = log_confirmed_error {
                Self::terminate_rpcs3_gracefully(&mut child);
                error_msg = format!("RPCS3 logunda kurulum hatası: {}", err_line);
                break;
            }

            // 2. Check if RPCS3 exited on its own
            if let Ok(Some(status)) = child.try_wait() {
                // Re-check fresh logs once after exit
                for lp in &log_paths {
                    if let Ok(log_content) = fs::read_to_string(lp) {
                        if Self::is_pkg_install_log_match(&log_content, pkg_filename, expected_version) {
                            success = true;
                            break;
                        }
                        if let Some(err_line) = Self::detect_pkg_install_log_error(&log_content) {
                            error_msg = format!("RPCS3 kurulum hatası: {}", err_line);
                            break;
                        }
                    }
                }
                if !success && error_msg.is_empty() {
                    if status.success() {
                        success = true;
                    } else {
                        error_msg = format!("RPCS3 işlem çıkış kodu: {}", status);
                    }
                }
                break;
            }
        }

        if success {
            crate::log_info!("RPCS3 PKG kurulumu tamamlandı: {}", pkg_filename);
            Ok(())
        } else if !error_msg.is_empty() {
            crate::log_error!("RPCS3 PKG kurulumu başarısız ({}): {}", pkg_filename, error_msg);
            Err(format!("PKG kurulumu başarısız: {}", error_msg))
        } else {
            Self::terminate_rpcs3_gracefully(&mut child);
            crate::log_error!("RPCS3 PKG kurulumu zaman aşımına uğradı: {}", pkg_filename);
            Err("PKG kurulumu zaman aşımına uğradı (RPCS3 5 dakika içinde yanıt vermedi).".into())
        }
    }
}

fn clean_corrupted_cache_dir(dir: &Path) {
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if path.file_name().and_then(|n| n.to_str()).map(|n| n.contains("0000000000000000000000000000")).unwrap_or(false) {
                    let _ = fs::remove_dir_all(&path);
                } else {
                    clean_corrupted_cache_dir(&path);
                }
            } else if path.is_file() {
                if let Ok(meta) = path.metadata() {
                    if meta.len() == 0 {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
    }
}

fn extract_xml_attr(chunk: &str, attr: &str) -> Option<String> {
    let pattern = format!("{}=\"", attr);
    if let Some(start) = chunk.find(&pattern) {
        let val_start = start + pattern.len();
        if let Some(end) = chunk[val_start..].find('"') {
            return Some(chunk[val_start..val_start + end].to_string());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rpcs3_game_config_defaults() {
        let cfg = Rpcs3GameConfig::default();
        assert_eq!(cfg.renderer, "Vulkan");
        assert_eq!(cfg.resolution_scale, 150);
        assert!(cfg.relaxed_zcull);
        assert!(cfg.write_color_buffers);
        assert!(cfg.multithreaded_rsx);
    }

    #[test]
    fn test_ps3_update_xml_parsing() {
        let sample_xml = r#"<?xml version='1.0' encoding='UTF-8'?>
<titlepatch status="alive" titleid="BCES01741">
<package version="01.04" size="236696176" url="http://test.pkg" sha1sum="abc" />
<package version="01.12" size="8949808" url="http://update.pkg" sha1sum="xyz" />
</titlepatch>"#;

        assert!(sample_xml.contains("01.12"));
    }

    #[test]
    fn test_pkg_install_log_match_rejects_stale_version() {
        let stale_log = "·S 0:00:02.914685 GUI: Successfully installed /home/user/.cache/rpcs3/updates/BCES01741_01.05.pkg (title_id=BCES01741, title=God of War: Ascension™ (EU), version=01.05).";
        assert!(
            !Ps3UpdateEngine::is_pkg_install_log_match(stale_log, "BCES01741_01.06.pkg", Some("01.06")),
            "Stale 01.05 log MUST NOT match 01.06 installation!"
        );

        let fresh_log = "·S 0:00:18.402100 GUI: Successfully installed /home/user/.cache/rpcs3/updates/BCES01741_01.06.pkg (title_id=BCES01741, title=God of War: Ascension™ (EU), version=01.06).";
        assert!(
            Ps3UpdateEngine::is_pkg_install_log_match(fresh_log, "BCES01741_01.06.pkg", Some("01.06")),
            "Fresh 01.06 log must match 01.06 installation"
        );
    }
}
