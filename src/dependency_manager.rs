use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::Instant;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageInstallOutcome {
    ReadyMsg(String),
    CommandGuide {
        title: String,
        summary: String,
        commands: String,
        open_url: Option<String>,
    },
}

/// Checks if a custom user-selected executable exists and is usable.
pub fn find_custom_tool_bin<'a>(custom_bins: &'a HashMap<String, String>, key: &str) -> Option<PathBuf> {
    custom_bins
        .get(key)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .filter(|p| p.is_file())
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum DependencyStatus {
    Ready(String),
    Missing,
    Downloading(String),
    Error(String),
}

#[derive(Debug, Clone)]
pub struct RequirementsStatusCache {
    pub pcsx2: DependencyStatus,
    pub ppsspp: DependencyStatus,
    pub gow3_launcher: DependencyStatus,
    pub python: DependencyStatus,
    pub engine: DependencyStatus,
    pub shader_count: usize,
    pub shader_status: DependencyStatus,
    pub rpcs3: DependencyStatus,
    pub last_checked: Instant,
}

impl RequirementsStatusCache {
    pub fn new(base_dir: &Path) -> Self {
        let mut s = Self {
            pcsx2: DependencyStatus::Missing,
            ppsspp: DependencyStatus::Missing,
            gow3_launcher: DependencyStatus::Missing,
            python: DependencyStatus::Missing,
            engine: DependencyStatus::Missing,
            shader_count: 0,
            shader_status: DependencyStatus::Missing,
            rpcs3: DependencyStatus::Missing,
            last_checked: Instant::now() - std::time::Duration::from_secs(60),
        };
        s.refresh(base_dir);
        s
    }

    pub fn refresh(&mut self, base_dir: &Path) {
        let empty = HashMap::new();
        self.refresh_with_custom(base_dir, &empty);
    }

    pub fn refresh_with_custom(&mut self, base_dir: &Path, custom_bins: &HashMap<String, String>) {
        self.pcsx2 = DependencyManager::check_pcsx2_with_custom(custom_bins);
        self.ppsspp = DependencyManager::check_ppsspp_with_custom(custom_bins);
        self.gow3_launcher = DependencyManager::check_gow3_launcher_with_custom(base_dir, custom_bins);
        self.python = DependencyManager::check_python(base_dir);
        self.engine = DependencyManager::check_engine_with_custom(base_dir, custom_bins);
        let (count, status) = DependencyManager::check_shaders(base_dir);
        self.shader_count = count;
        self.shader_status = status;
        self.rpcs3 = DependencyManager::check_rpcs3_with_custom(custom_bins);
        self.last_checked = Instant::now();
    }
}

#[allow(dead_code)]
pub struct DependencyTask {
    pub is_active: bool,
    pub progress: f32,
    pub status_text: String,
    pub rx: Option<Receiver<Result<String, String>>>,
}

impl DependencyTask {
    #[allow(dead_code)]
    pub fn new() -> Self {
        Self {
            is_active: false,
            progress: 0.0,
            status_text: String::new(),
            rx: None,
        }
    }
}

pub struct DependencyManager;

impl DependencyManager {
    /// Detects if PCSX2 (PlayStation 2 emulator) is installed
    pub fn check_pcsx2() -> DependencyStatus {
        Self::check_pcsx2_with_custom(&HashMap::new())
    }

    pub fn check_pcsx2_with_custom(custom_bins: &HashMap<String, String>) -> DependencyStatus {
        if let Some(custom) = find_custom_tool_bin(custom_bins, "pcsx2") {
            return DependencyStatus::Ready(format!("Özel Yol ({})", custom.display()));
        }
        if let Some(found) = crate::platform::find_emulator_binary("pcsx2") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if PPSSPP (PlayStation Portable emulator) is installed
    pub fn check_ppsspp() -> DependencyStatus {
        Self::check_ppsspp_with_custom(&HashMap::new())
    }

    pub fn check_ppsspp_with_custom(custom_bins: &HashMap<String, String>) -> DependencyStatus {
        if let Some(custom) = find_custom_tool_bin(custom_bins, "ppsspp") {
            return DependencyStatus::Ready(format!("Özel Yol ({})", custom.display()));
        }
        if let Some(found) = crate::platform::find_emulator_binary("ppsspp") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if RPCS3 (PlayStation 3 emulator) is installed
    pub fn check_rpcs3() -> DependencyStatus {
        Self::check_rpcs3_with_custom(&HashMap::new())
    }

    pub fn check_rpcs3_with_custom(custom_bins: &HashMap<String, String>) -> DependencyStatus {
        if let Some(custom) = find_custom_tool_bin(custom_bins, "rpcs3") {
            return DependencyStatus::Ready(format!("Özel Yol ({})", custom.display()));
        }
        if let Some(found) = crate::platform::find_emulator_binary("rpcs3") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if ScreamAngel GOW3 Launcher is available
    pub fn check_gow3_launcher(base_dir: &Path) -> DependencyStatus {
        Self::check_gow3_launcher_with_custom(base_dir, &HashMap::new())
    }

    pub fn check_gow3_launcher_with_custom(base_dir: &Path, custom_bins: &HashMap<String, String>) -> DependencyStatus {
        let candidate = find_custom_tool_bin(custom_bins, "gow3_launcher")
            .or_else(|| crate::platform::find_gow3_launcher_binary(base_dir));
        if let Some(c) = candidate {
            if let Ok(meta) = fs::metadata(&c) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                let tag = if find_custom_tool_bin(custom_bins, "gow3_launcher").is_some() {
                    "Özel Yol"
                } else {
                    "Kurulu & Senkronize"
                };
                return DependencyStatus::Ready(format!("{} ({:.1} MB • {})", tag, mb, c.display()));
            }
        }
        DependencyStatus::Missing
    }

    /// Detects if Python 3 is installed or available in .runtime
    pub fn check_python(base_dir: &Path) -> DependencyStatus {
        let candidates = [
            base_dir.join(".runtime/python/bin/python3"),
            base_dir.join(".runtime/python/python"),
            base_dir.join(".runtime/python/python.exe"),
            base_dir.join("../.runtime/python/bin/python3"),
        ];

        for c in &candidates {
            if c.is_file() {
                let mut cmd = Command::new(c);
                crate::platform::hide_console_window(&mut cmd);
                if let Ok(out) = cmd.arg("--version").output() {
                    if out.status.success() {
                        let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        let ver_text = if ver.is_empty() {
                            String::from_utf8_lossy(&out.stderr).trim().to_string()
                        } else {
                            ver
                        };
                        return DependencyStatus::Ready(format!("Yerel Paket ({})", ver_text));
                    }
                }
            }
        }

        for cmd_name in &["python3", "python", "py"] {
            let mut cmd = Command::new(cmd_name);
            crate::platform::hide_console_window(&mut cmd);
            if let Ok(out) = cmd.arg("--version").output() {
                if out.status.success() {
                    let ver = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    let ver_text = if ver.is_empty() {
                        String::from_utf8_lossy(&out.stderr).trim().to_string()
                    } else {
                        ver
                    };
                    return DependencyStatus::Ready(format!("Sistem ({})", ver_text));
                }
            }
        }

        DependencyStatus::Missing
    }

    /// Detects if GOW3 game engine binary is present
    pub fn check_engine(base_dir: &Path) -> DependencyStatus {
        Self::check_engine_with_custom(base_dir, &HashMap::new())
    }

    pub fn check_engine_with_custom(base_dir: &Path, custom_bins: &HashMap<String, String>) -> DependencyStatus {
        let candidate = find_custom_tool_bin(custom_bins, "gow3_engine")
            .or_else(|| crate::platform::find_gow3_engine_binary(base_dir));
        if let Some(c) = candidate {
            if let Ok(meta) = fs::metadata(&c) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                return DependencyStatus::Ready(format!("Kurulu ({:.1} MB • {})", mb, c.display()));
            }
        }

        DependencyStatus::Missing
    }

    /// Counts cached shaders or checks shader archive
    pub fn check_shaders(base_dir: &Path) -> (usize, DependencyStatus) {
        let cache_dirs = [
            base_dir.join("user/cache/CUSA01715"),
            base_dir.join("../user/cache/CUSA01715"),
            base_dir.join("gow3-linux/user/cache/CUSA01715"),
            PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/user/cache/CUSA01715"),
        ];

        let mut count = 0;
        for c in &cache_dirs {
            if c.is_dir() {
                if let Ok(entries) = fs::read_dir(c) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.extension().map_or(false, |ext| ext == "spv" || ext == "meta" || ext == "key") {
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    break;
                }
            }
        }

        let local_archive = [
            base_dir.join("shaders/gow3-shader-cache.tar.xz"),
            base_dir.join("../shaders/gow3-shader-cache.tar.xz"),
            PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/shaders/gow3-shader-cache.tar.xz"),
        ]
        .into_iter()
        .any(|p| p.is_file());

        if count > 100 {
            (count, DependencyStatus::Ready(format!("{} Shader Önbellekte", count)))
        } else if local_archive {
            (count, DependencyStatus::Ready("Arşiv Hazır (Açılacak)".into()))
        } else {
            (count, DependencyStatus::Missing)
        }
    }

    /// Asynchronously downloads portable Python 3 runtime (Windows) or validates system Python (Linux)
    pub fn start_download_python(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            if !crate::platform::is_windows() {
                if let DependencyStatus::Ready(ver) = Self::check_python(&base_dir) {
                    let _ = tx.send(Ok(format!("Sistem Python çalışma ortamı zaten hazır ({})!", ver)));
                    return;
                }
                let _ = tx.send(Err(
                    "Linux üzerinde Python 3 sistem paket yöneticisinden kurulmalıdır (Örn: sudo pacman -S python veya sudo apt install python3).".into(),
                ));
                return;
            }

            let runtime_dir = base_dir.join(".runtime");
            let python_dir = runtime_dir.join("python");
            let _ = fs::create_dir_all(&python_dir);

            crate::log_info!("Python çalışma ortamı indiriliyor...");
            let zip_path = runtime_dir.join("python_embed.zip");

            let Some(zip_str) = zip_path.to_str() else {
                let _ = tx.send(Err("Geçersiz hedef dizin yolu.".into()));
                return;
            };
            let Some(py_str) = python_dir.to_str() else {
                let _ = tx.send(Err("Geçersiz Python dizin yolu.".into()));
                return;
            };

            let mut curl_cmd = Command::new("curl");
            crate::platform::hide_console_window(&mut curl_cmd);
            let curl_res = curl_cmd
                .args([
                    "-fsSL",
                    "--connect-timeout",
                    "15",
                    "https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip",
                    "-o",
                    zip_str,
                ])
                .output();

            match curl_res {
                Ok(out) if out.status.success() && zip_path.is_file() => {
                    let mut ex = Command::new("tar");
                    crate::platform::hide_console_window(&mut ex);
                    let unpacked = ex
                        .args(["-xf", zip_str, "-C", py_str])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    let _ = fs::remove_file(&zip_path);

                    if !unpacked || !python_dir.join("python.exe").is_file() {
                        let _ = tx.send(Err("Python arşivi açılamadı veya python.exe eksik.".into()));
                        return;
                    }

                    let pth_file = python_dir.join("python311._pth");
                    let _ = fs::write(pth_file, "python311.zip\n.\n..\nimport site\n");

                    crate::log_info!("Python çalışma ortamı başarıyla kuruldu.");
                    let _ = tx.send(Ok("Python 3.11 taşınabilir paketi başarıyla kuruldu!".into()));
                }
                Ok(out) => {
                    let err = String::from_utf8_lossy(&out.stderr).to_string();
                    let _ = tx.send(Err(format!("Python indirilemedi: {}", err)));
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("curl komutu çalıştırılamadı: {}", e)));
                }
            }
        });
    }

    /// Asynchronously downloads GOW3 Port Engine (cross-platform Linux & Windows)
    pub fn start_download_engine(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            let dest_bin = base_dir.join("bin");
            let _ = fs::create_dir_all(&dest_bin);

            let temp_dir = base_dir.join(".runtime/temp_engine");
            let _ = fs::create_dir_all(&temp_dir);

            let mut success = false;
            let mut err = String::new();

            if crate::platform::is_windows() {
                let zip_path = temp_dir.join("gow3-windows.zip");
                let url = "https://github.com/FelipePrado0/gow3_pc/releases/download/windows-v2.4.1/gow3-windows.zip";
                crate::log_info!("GOW3 Windows motoru indiriliyor: {}", url);

                let mut curl_cmd = Command::new("curl");
                crate::platform::hide_console_window(&mut curl_cmd);
                match curl_cmd
                    .args(["-fsSL", "--connect-timeout", "20", url, "-o", zip_path.to_str().unwrap_or("")])
                    .output()
                {
                    Ok(res) if res.status.success() && zip_path.is_file() => {
                        let extract_stage = temp_dir.join("extracted");
                        let _ = fs::create_dir_all(&extract_stage);

                        let mut unpacked = false;
                        let mut tar_cmd = Command::new("tar");
                        crate::platform::hide_console_window(&mut tar_cmd);
                        if let Ok(st) = tar_cmd
                            .args(["-xf", zip_path.to_str().unwrap_or(""), "-C", extract_stage.to_str().unwrap_or("")])
                            .status()
                        {
                            unpacked = st.success();
                        }

                        // Fallback on older Windows hosts using PowerShell Expand-Archive
                        if !unpacked {
                            let ps_arg = format!(
                                "Expand-Archive -LiteralPath '{}' -DestinationPath '{}' -Force",
                                zip_path.to_string_lossy().replace('\'', "''"),
                                extract_stage.to_string_lossy().replace('\'', "''")
                            );
                            let mut ps_cmd = Command::new("powershell");
                            crate::platform::hide_console_window(&mut ps_cmd);
                            if let Ok(st) = ps_cmd.args(["-NoProfile", "-Command", &ps_arg]).status() {
                                unpacked = st.success();
                            }
                        }

                        if unpacked {
                            // Copy extracted contents (flattening one nested folder if gow3-windows/ exists)
                            let copy_root = {
                                let mut dirs = Vec::new();
                                let mut has_files = false;
                                if let Ok(entries) = fs::read_dir(&extract_stage) {
                                    for entry in entries.flatten() {
                                        let p = entry.path();
                                        if p.is_dir() {
                                            dirs.push(p);
                                        } else {
                                            has_files = true;
                                        }
                                    }
                                }
                                if !has_files && dirs.len() == 1 {
                                    let nested = dirs.into_iter().next().unwrap_or_else(|| extract_stage.clone());
                                    if nested.join("bin").is_dir()
                                        && !nested.join("shadPS4.exe").is_file()
                                        && !nested.join("gow3-probe.exe").is_file()
                                    {
                                        nested.join("bin")
                                    } else {
                                        nested
                                    }
                                } else if !has_files && dirs.len() == 1 && dirs[0].file_name().and_then(|s| s.to_str()) == Some("bin") {
                                    dirs[0].clone()
                                } else if extract_stage.join("bin").is_dir()
                                    && !extract_stage.join("shadPS4.exe").is_file()
                                    && !extract_stage.join("gow3-probe.exe").is_file()
                                {
                                    extract_stage.join("bin")
                                } else {
                                    extract_stage.clone()
                                }
                            };
                            Self::copy_dir_recursive(&copy_root, &dest_bin);
                            if crate::platform::find_gow3_engine_binary(&base_dir).is_some() {
                                success = true;
                            } else {
                                err = "Arşiv açıldı ancak bin/ içinde GOW3 motor dosyası bulunamadı.".into();
                            }
                        } else {
                            err = "gow3-windows.zip arşivi açılamadı (tar / Expand-Archive başarısız).".into();
                        }
                    }
                    Ok(res) => {
                        let se = String::from_utf8_lossy(&res.stderr).trim().to_string();
                        err = if se.is_empty() { format!("HTTP/curl hatası: {:?}", res.status.code()) } else { se };
                    }
                    Err(e) => {
                        err = format!("curl hatası: {}", e);
                    }
                }
            } else {
                let target_probe = dest_bin.join("gow3-probe");
                let part_probe = temp_dir.join("gow3-probe.part");
                let url = "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/bin/gow3-probe";
                crate::log_info!("GOW3 Linux motoru indiriliyor: {}", url);

                let mut curl_cmd = Command::new("curl");
                crate::platform::hide_console_window(&mut curl_cmd);
                match curl_cmd
                    .args(["-fsSL", "--connect-timeout", "20", url, "-o", part_probe.to_str().unwrap_or("")])
                    .output()
                {
                    Ok(res) if res.status.success() && part_probe.is_file() => {
                        let valid_size = fs::metadata(&part_probe).map(|m| m.len() > 1024).unwrap_or(false);
                        if valid_size && fs::copy(&part_probe, &target_probe).is_ok() {
                            crate::platform::make_executable(&target_probe);
                            success = true;
                        } else {
                            err = "İndirilen gow3-probe dosyası geçersiz veya kopyalanamadı.".into();
                        }
                    }
                    Ok(res) => {
                        let se = String::from_utf8_lossy(&res.stderr).trim().to_string();
                        err = if se.is_empty() { format!("HTTP/curl hatası: {:?}", res.status.code()) } else { se };
                    }
                    Err(e) => {
                        err = format!("curl hatası: {}", e);
                    }
                }
            }

            let _ = fs::remove_dir_all(&temp_dir);

            if success {
                crate::log_info!("GOW3 motoru başarıyla kuruldu.");
                let _ = tx.send(Ok("GOW3 oyun motoru başarıyla kuruldu ve doğrulandı!".into()));
            } else {
                let _ = tx.send(Err(format!("GOW3 motoru indirilemedi / doğrulanamadı: {}", err)));
            }
        });
    }

    /// Asynchronously extracts or downloads official GOW3 Shader Cache
    pub fn start_download_shaders(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            let cache_dir = base_dir.join("user/cache");
            let _ = fs::create_dir_all(&cache_dir);

            let local_archive = [
                base_dir.join("shaders/gow3-shader-cache.tar.xz"),
                base_dir.join("../shaders/gow3-shader-cache.tar.xz"),
                PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/shaders/gow3-shader-cache.tar.xz"),
            ]
            .into_iter()
            .find(|p| p.is_file());

            let archive_to_extract = if let Some(local) = local_archive {
                local
            } else {
                let temp_archive = cache_dir.join("gow3-shader-cache.tar.xz.tmp");
                let url = "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/shaders/gow3-shader-cache.tar.xz";
                let mut curl_cmd = Command::new("curl");
                crate::platform::hide_console_window(&mut curl_cmd);
                let dl = curl_cmd
                    .args(["-fsSL", "--connect-timeout", "20", url, "-o", temp_archive.to_str().unwrap_or("")])
                    .output();

                if let Ok(res) = dl {
                    if res.status.success() && temp_archive.is_file() {
                        temp_archive
                    } else {
                        let _ = tx.send(Err("Shader arşivi sunucudan indirilemedi.".into()));
                        return;
                    }
                } else {
                    let _ = tx.send(Err("curl komutu çalıştırılamadı.".into()));
                    return;
                }
            };

            crate::log_info!("Shader arşivi açılıyor: {}", archive_to_extract.display());
            let mut tar_cmd = Command::new("tar");
            crate::platform::hide_console_window(&mut tar_cmd);
            let tar_res = tar_cmd
                .args(["-xf", archive_to_extract.to_str().unwrap_or(""), "-C", cache_dir.to_str().unwrap_or("")])
                .status();

            if archive_to_extract.to_string_lossy().ends_with(".tmp") {
                let _ = fs::remove_file(&archive_to_extract);
            }

            match tar_res {
                Ok(st) if st.success() => {
                    let (count, _) = Self::check_shaders(&base_dir);
                    let _ = tx.send(Ok(format!("Shader önbelleği başarıyla kuruldu ({} shader hazır)!", count)));
                }
                _ => {
                    let _ = tx.send(Err("Shader arşivi 'tar' ile açılamadı.".into()));
                }
            }
        });
    }

    fn copy_dir_recursive(src: &Path, dst: &Path) {
        let _ = fs::create_dir_all(dst);
        if let Ok(entries) = fs::read_dir(src) {
            for entry in entries.flatten() {
                let p = entry.path();
                let target = dst.join(entry.file_name());
                if p.is_dir() {
                    Self::copy_dir_recursive(&p, &target);
                } else {
                    let _ = fs::copy(&p, &target);
                    crate::platform::make_executable(&target);
                }
            }
        }
    }

    /// Asynchronously downloads or syncs ScreamAngel/gow3-launcher
    pub fn start_download_gow3_launcher(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            let mut dl_cmd = Command::new("curl");
            crate::platform::hide_console_window(&mut dl_cmd);
            let (target, url) = if crate::platform::is_windows() {
                (
                    base_dir.join("gow3-launcher-win.exe"),
                    "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/gow3-launcher-win.exe",
                )
            } else {
                (
                    base_dir.join("gow3-launcher"),
                    "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/gow3-launcher",
                )
            };
            let part_target = target.with_extension("part");
            crate::log_info!("ScreamAngel GOW3 Launcher indiriliyor: {} -> {}", url, target.display());
            let dl = dl_cmd
                .args(["-fsSL", "--connect-timeout", "20", url, "-o", part_target.to_str().unwrap_or("")])
                .output();

            match dl {
                Ok(res) if res.status.success() && part_target.is_file() => {
                    let valid = fs::metadata(&part_target).map(|m| m.len() > 1024).unwrap_or(false);
                    if !valid {
                        let _ = fs::remove_file(&part_target);
                        let _ = tx.send(Err("İndirilen GOW3 Launcher dosyası boş veya eksik görünüyor.".into()));
                        return;
                    }
                    if fs::rename(&part_target, &target).is_err() {
                        if let Err(e) = fs::copy(&part_target, &target) {
                            let _ = fs::remove_file(&part_target);
                            let _ = tx.send(Err(format!("GOW3 Launcher kopyalanamadı: {}", e)));
                            return;
                        }
                        let _ = fs::remove_file(&part_target);
                    }
                    crate::platform::make_executable(&target);
                    let _ = tx.send(Ok(format!(
                        "ScreamAngel GOW3 Launcher başarıyla indirildi ve kuruldu! ({})",
                        target.display()
                    )));
                }
                Ok(res) => {
                    let _ = fs::remove_file(&part_target);
                    let err = String::from_utf8_lossy(&res.stderr).trim().to_string();
                    let detail = if err.is_empty() { format!("Çıkış kodu: {:?}", res.status.code()) } else { err };
                    let _ = tx.send(Err(format!("GOW3 Launcher indirilemedi: {}", detail)));
                }
                Err(e) => {
                    let _ = fs::remove_file(&part_target);
                    let _ = tx.send(Err(format!("curl çalıştırılamadı: {}", e)));
                }
            }
        });
    }

    /// Detects best Linux official package manager command list and attempts terminal/repo installation.
    pub fn build_linux_emulator_install_guide(tool: &str) -> (&'static str, String, String, &'static str) {
        match tool {
            "pcsx2" => (
                "PCSX2 Resmi Kurulum Komutları",
                "Arch tabanlı sistemlerde paru, yay veya pacman; diğer dağıtımlarda Flatpak önerilir:".to_string(),
                "paru -S pcsx2\n# veya:\nyay -S pcsx2\n# veya:\nsudo pacman -S pcsx2\n# Flatpak:\nflatpak install -y flathub net.pcsx2.PCSX2".to_string(),
                "https://pcsx2.net/downloads/",
            ),
            "ppsspp" => (
                "PPSSPP Resmi Kurulum Komutları",
                "Arch tabanlı sistemlerde paru, yay veya pacman; diğer dağıtımlarda Flatpak önerilir:".to_string(),
                "paru -S ppsspp\n# veya:\nyay -S ppsspp\n# veya:\nsudo pacman -S ppsspp\n# Flatpak:\nflatpak install -y flathub org.ppsspp.PPSSPP".to_string(),
                "https://www.ppsspp.org/download/",
            ),
            _ => (
                "RPCS3 Resmi Kurulum Komutları",
                "Arch tabanlı sistemlerde paru veya yay (AUR); diğer tüm dağıtımlarda Flatpak önerilir:".to_string(),
                "paru -S rpcs3-bin\n# veya:\nyay -S rpcs3-bin\n# Flatpak (Tüm Dağıtımlar):\nflatpak install -y flathub net.rpcs3.RPCS3".to_string(),
                "https://rpcs3.net/download",
            ),
        }
    }

    /// On Linux, installs from official repo (`paru` -> `yay` -> `pacman` -> `flatpak`) when possible,
    /// returning a structured command guide if interactive TTY authentication is required or repo tools are absent.
    pub fn install_emulator_smart(tool: &str, tx_guide: Sender<PackageInstallOutcome>, tx_legacy: Sender<Result<String, String>>) {
        let tool = tool.to_string();
        thread::spawn(move || {
            if crate::platform::is_windows() {
                let url = match tool.as_str() {
                    "pcsx2" => "https://pcsx2.net/downloads/",
                    "ppsspp" => "https://www.ppsspp.org/download/",
                    _ => "https://rpcs3.net/download",
                };
                let _ = crate::platform::open_url_in_browser(url);
                let msg = format!(
                    "{} resmi indirme sayfası tarayıcıda açıldı. İndirdikten sonra isterseniz buradaki 'Dosya / .exe Seç' ile doğrudan tanıtabilirsiniz.",
                    tool.to_uppercase()
                );
                let _ = tx_guide.send(PackageInstallOutcome::ReadyMsg(msg.clone()));
                let _ = tx_legacy.send(Ok(msg));
                return;
            }

            // Linux: Try official repo order: paru -> yay -> pacman (via pkexec/terminal) -> flatpak
            let (pkg_aur, pkg_pacman, flatpak_id) = match tool.as_str() {
                "pcsx2" => ("pcsx2", "pcsx2", "net.pcsx2.PCSX2"),
                "ppsspp" => ("ppsspp", "ppsspp", "org.ppsspp.PPSSPP"),
                _ => ("rpcs3-bin", "rpcs3", "net.rpcs3.RPCS3"),
            };

            let (title, summary, commands, url) = Self::build_linux_emulator_install_guide(&tool);

            // Check if non-interactive flatpak succeeds OR launch terminal for repo install
            let has_paru = crate::platform::which_binary("paru");
            let has_yay = crate::platform::which_binary("yay");
            let has_pacman = crate::platform::which_binary("pacman");
            let has_flatpak = crate::platform::which_binary("flatpak");

            let chosen_shell_cmd = if has_paru {
                Some(format!("paru -S --needed {}; echo; read -p 'Bitirmek icin Enter...' _", pkg_aur))
            } else if has_yay {
                Some(format!("yay -S --needed {}; echo; read -p 'Bitirmek icin Enter...' _", pkg_aur))
            } else if has_pacman && tool != "rpcs3" {
                Some(format!("sudo pacman -S --needed {}; echo; read -p 'Bitirmek icin Enter...' _", pkg_pacman))
            } else {
                None
            };

            // Try opening an interactive Linux terminal window for paru/yay/pacman if available
            let mut terminal_opened = false;
            if let Some(ref scmd) = chosen_shell_cmd {
                let terminals: [(&str, &[&str]); 6] = [
                    ("konsole", &["-e", "bash", "-c"]),
                    ("gnome-terminal", &["--wait", "--", "bash", "-c"]),
                    ("kitty", &["bash", "-c"]),
                    ("alacritty", &["-e", "bash", "-c"]),
                    ("xfce4-terminal", &["-x", "bash", "-c"]),
                    ("xterm", &["-e", "bash", "-c"]),
                ];
                for (term, prefix) in terminals {
                    if crate::platform::which_binary(term) {
                        if let Ok(mut child) = Command::new(term).args(prefix).arg(scmd).spawn() {
                            terminal_opened = true;
                            let _ = child.wait();
                            if crate::platform::find_emulator_binary(&tool).is_some() {
                                let msg = format!("{} resmi depolardan başarıyla kuruldu ve tespit edildi!", tool.to_uppercase());
                                let _ = tx_guide.send(PackageInstallOutcome::ReadyMsg(msg.clone()));
                                let _ = tx_legacy.send(Ok(msg));
                                return;
                            }
                            break;
                        }
                    }
                }
            }

            // Fallback to Flatpak automatically if Arch/terminal install was unavailable or didn't complete
            if has_flatpak && crate::platform::find_emulator_binary(&tool).is_none() {
                crate::log_info!("{} Flatpak ile kuruluyor: {}", tool, flatpak_id);
                if let Ok(out) = Command::new("flatpak").args(["install", "-y", "flathub", flatpak_id]).output() {
                    if out.status.success() {
                        let msg = format!("{} Flatpak (flathub/{}) üzerinden başarıyla kuruldu!", tool.to_uppercase(), flatpak_id);
                        let _ = tx_guide.send(PackageInstallOutcome::ReadyMsg(msg.clone()));
                        let _ = tx_legacy.send(Ok(msg));
                        return;
                    }
                }
            }

            // If user cancelled, terminal wasn't detected, or install didn't complete:
            // Show clear copy-pasteable commands guide pop-up (falling back to Flatpak if AUR/pacman failed)!
            let extra_hint = if terminal_opened {
                format!("{}\n(Kurulum tamamlanmadıysa aşağıdaki komutları kopyalayıp terminalde çalıştırabilirsiniz.)", summary)
            } else {
                summary.to_string()
            };

            let _ = tx_guide.send(PackageInstallOutcome::CommandGuide {
                title: title.to_string(),
                summary: extra_hint.clone(),
                commands: commands.clone(),
                open_url: Some(url.to_string()),
            });
            let _ = tx_legacy.send(Ok(format!("{}: Terminal/Pop-up yönergeleri açıldı.", title)));
        });
    }

    /// Opens official installer or package manager for PCSX2
    #[allow(dead_code)]
    pub fn open_install_pcsx2(tx: Sender<Result<String, String>>) {
        let (dummy_tx, _) = std::sync::mpsc::channel();
        Self::install_emulator_smart("pcsx2", dummy_tx, tx);
    }

    /// Opens official installer or package manager for PPSSPP
    #[allow(dead_code)]
    pub fn open_install_ppsspp(tx: Sender<Result<String, String>>) {
        let (dummy_tx, _) = std::sync::mpsc::channel();
        Self::install_emulator_smart("ppsspp", dummy_tx, tx);
    }

    /// Opens official installer or package manager for RPCS3
    #[allow(dead_code)]
    pub fn open_install_rpcs3(tx: Sender<Result<String, String>>) {
        let (dummy_tx, _) = std::sync::mpsc::channel();
        Self::install_emulator_smart("rpcs3", dummy_tx, tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_check_python() {
        let status = DependencyManager::check_python(Path::new("."));
        assert!(matches!(status, DependencyStatus::Ready(_)), "Python 3 should be detected");
    }

    #[test]
    fn test_check_shaders() {
        let (count, status) = DependencyManager::check_shaders(Path::new("."));
        println!("Shader count: {}, status: {:?}", count, status);
    }

    #[test]
    fn test_check_emulators_and_launchers() {
        let p = DependencyManager::check_pcsx2();
        let pp = DependencyManager::check_ppsspp();
        let rp = DependencyManager::check_rpcs3();
        let gl = DependencyManager::check_gow3_launcher(Path::new("."));
        println!("PCSX2: {:?}, PPSSPP: {:?}, RPCS3: {:?}, GOW3: {:?}", p, pp, rp, gl);
    }
}
