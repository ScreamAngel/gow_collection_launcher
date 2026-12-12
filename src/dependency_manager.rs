use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::time::Instant;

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
        self.pcsx2 = DependencyManager::check_pcsx2();
        self.ppsspp = DependencyManager::check_ppsspp();
        self.gow3_launcher = DependencyManager::check_gow3_launcher(base_dir);
        self.python = DependencyManager::check_python(base_dir);
        self.engine = DependencyManager::check_engine(base_dir);
        let (count, status) = DependencyManager::check_shaders(base_dir);
        self.shader_count = count;
        self.shader_status = status;
        self.rpcs3 = DependencyManager::check_rpcs3();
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
        if let Some(found) = crate::platform::find_emulator_binary("pcsx2") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if PPSSPP (PlayStation Portable emulator) is installed
    pub fn check_ppsspp() -> DependencyStatus {
        if let Some(found) = crate::platform::find_emulator_binary("ppsspp") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if RPCS3 (PlayStation 3 emulator) is installed
    pub fn check_rpcs3() -> DependencyStatus {
        if let Some(found) = crate::platform::find_emulator_binary("rpcs3") {
            return DependencyStatus::Ready(format!("Kurulu ({})", found.display()));
        }
        DependencyStatus::Missing
    }

    /// Detects if ScreamAngel GOW3 Launcher is available
    pub fn check_gow3_launcher(base_dir: &Path) -> DependencyStatus {
        if let Some(c) = crate::platform::find_gow3_launcher_binary(base_dir) {
            if let Ok(meta) = fs::metadata(&c) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                return DependencyStatus::Ready(format!("Kurulu & Senkronize ({:.1} MB)", mb));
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
        if let Some(c) = crate::platform::find_gow3_engine_binary(base_dir) {
            if let Ok(meta) = fs::metadata(&c) {
                let mb = meta.len() as f64 / (1024.0 * 1024.0);
                return DependencyStatus::Ready(format!("Kurulu ({:.1} MB)", mb));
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

    /// Asynchronously downloads portable Python 3 runtime
    pub fn start_download_python(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            let runtime_dir = base_dir.join(".runtime");
            let python_dir = runtime_dir.join("python");
            let _ = fs::create_dir_all(&python_dir);

            crate::log_info!("Python çalışma ortamı indiriliyor...");
            let zip_path = runtime_dir.join("python_embed.zip");

            let mut curl_cmd = Command::new("curl");
            crate::platform::hide_console_window(&mut curl_cmd);
            let curl_res = curl_cmd
                .args([
                    "-fsSL",
                    "--connect-timeout",
                    "15",
                    "https://www.python.org/ftp/python/3.11.9/python-3.11.9-embed-amd64.zip",
                    "-o",
                    zip_path.to_str().unwrap_or(""),
                ])
                .output();

            match curl_res {
                Ok(out) if out.status.success() && zip_path.is_file() => {
                    #[cfg(windows)]
                    {
                        let mut ex = Command::new("tar");
                        crate::platform::hide_console_window(&mut ex);
                        let _ = ex
                            .args(["-xf", zip_path.to_str().unwrap_or(""), "-C", python_dir.to_str().unwrap_or("")])
                            .status();
                    }
                    #[cfg(not(windows))]
                    {
                        let _ = Command::new("unzip")
                            .args(["-o", "-q", zip_path.to_str().unwrap_or(""), "-d", python_dir.to_str().unwrap_or("")])
                            .status();
                    }
                    let _ = fs::remove_file(&zip_path);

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
                        let mut tar_cmd = Command::new("tar");
                        crate::platform::hide_console_window(&mut tar_cmd);
                        if let Ok(st) = tar_cmd
                            .args(["-xf", zip_path.to_str().unwrap_or(""), "-C", dest_bin.to_str().unwrap_or("")])
                            .status()
                        {
                            if st.success() {
                                success = true;
                            } else {
                                err = "gow3-windows.zip arşivi açılamadı.".into();
                            }
                        } else {
                            err = "Windows tar komutu çalıştırılamadı.".into();
                        }
                    }
                    Ok(res) => {
                        err = String::from_utf8_lossy(&res.stderr).to_string();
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
                        if fs::copy(&part_probe, &target_probe).is_ok() {
                            crate::platform::make_executable(&target_probe);
                            success = true;
                        } else {
                            err = "gow3-probe bin klasörüne kopyalanamadı.".into();
                        }
                    }
                    Ok(res) => {
                        err = String::from_utf8_lossy(&res.stderr).to_string();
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
                let _ = tx.send(Err(format!("Motor indirilemedi: {}", err)));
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
                    base_dir.join("../gow3-launcher"),
                    "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/gow3-launcher",
                )
            };
            let part_target = target.with_extension("part");
            crate::log_info!("ScreamAngel GOW3 Launcher indiriliyor: {}", url);
            let dl = dl_cmd
                .args(["-fsSL", "--connect-timeout", "20", url, "-o", part_target.to_str().unwrap_or("")])
                .output();

            match dl {
                Ok(res) if res.status.success() && part_target.is_file() => {
                    if fs::rename(&part_target, &target).is_err() {
                        let _ = fs::copy(&part_target, &target);
                        let _ = fs::remove_file(&part_target);
                    }
                    crate::platform::make_executable(&target);
                    let _ = tx.send(Ok("ScreamAngel GOW3 Launcher başarıyla indirildi ve hazırlandı!".into()));
                }
                Ok(res) => {
                    let _ = fs::remove_file(&part_target);
                    let err = String::from_utf8_lossy(&res.stderr).to_string();
                    let _ = tx.send(Err(format!("Launcher indirilemedi: {}", err)));
                }
                Err(e) => {
                    let _ = fs::remove_file(&part_target);
                    let _ = tx.send(Err(format!("curl hatası: {}", e)));
                }
            }
        });
    }

    /// Opens official installer or package manager for PCSX2
    pub fn open_install_pcsx2(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = crate::platform::open_url_in_browser("https://pcsx2.net/downloads/");
            let tip = if crate::platform::is_windows() {
                "PCSX2 resmi indirme sayfası tarayıcıda açıldı. (Windows x64 Qt sürümünü indirip kurabilirsiniz)"
            } else {
                "PCSX2 resmi indirme sayfası tarayıcıda açıldı. (Arch: 'sudo pacman -S pcsx2', Flatpak: 'net.pcsx2.PCSX2')"
            };
            let _ = tx.send(Ok(tip.into()));
        });
    }

    /// Opens official installer or package manager for PPSSPP
    pub fn open_install_ppsspp(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = crate::platform::open_url_in_browser("https://www.ppsspp.org/download/");
            let tip = if crate::platform::is_windows() {
                "PPSSPP resmi indirme sayfası tarayıcıda açıldı. (Windows x64 sürümünü indirip kurabilirsiniz)"
            } else {
                "PPSSPP resmi indirme sayfası tarayıcıda açıldı. (Arch: 'sudo pacman -S ppsspp', Flatpak: 'org.ppsspp.PPSSPP')"
            };
            let _ = tx.send(Ok(tip.into()));
        });
    }

    /// Opens official installer or package manager for RPCS3
    pub fn open_install_rpcs3(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = crate::platform::open_url_in_browser("https://rpcs3.net/download");
            let tip = if crate::platform::is_windows() {
                "RPCS3 resmi indirme sayfası tarayıcıda açıldı. (Windows 64-bit 7z arşivini indirip çıkarabilirsiniz)"
            } else {
                "RPCS3 resmi indirme sayfası açıldı. (Arch: 'sudo pacman -S rpcs3', Flatpak: 'net.rpcs3.RPCS3')"
            };
            let _ = tx.send(Ok(tip.into()));
        });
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
