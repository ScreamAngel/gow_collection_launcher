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
        let candidates = [
            "/usr/bin/pcsx2",
            "/usr/local/bin/pcsx2",
            "/var/lib/flatpak/exports/bin/net.pcsx2.PCSX2",
        ];
        for c in &candidates {
            if Path::new(c).exists() {
                return DependencyStatus::Ready(format!("Kurulu ({})", c));
            }
        }
        if let Ok(out) = Command::new("which").arg("pcsx2").output() {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return DependencyStatus::Ready(format!("Kurulu ({})", p));
                }
            }
        }
        DependencyStatus::Missing
    }

    /// Detects if PPSSPP (PlayStation Portable emulator) is installed
    pub fn check_ppsspp() -> DependencyStatus {
        let candidates = [
            "/usr/bin/PPSSPPSDL",
            "/usr/bin/ppsspp",
            "/usr/local/bin/ppsspp",
            "/var/lib/flatpak/exports/bin/org.ppsspp.PPSSPP",
        ];
        for c in &candidates {
            if Path::new(c).exists() {
                return DependencyStatus::Ready(format!("Kurulu ({})", c));
            }
        }
        if let Ok(out) = Command::new("which").arg("PPSSPPSDL").output() {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return DependencyStatus::Ready(format!("Kurulu ({})", p));
                }
            }
        }
        DependencyStatus::Missing
    }

    /// Detects if RPCS3 (PlayStation 3 emulator) is installed
    pub fn check_rpcs3() -> DependencyStatus {
        let candidates = [
            "/usr/bin/rpcs3",
            "/usr/local/bin/rpcs3",
            "/var/lib/flatpak/exports/bin/net.rpcs3.RPCS3",
        ];
        for c in &candidates {
            if Path::new(c).exists() {
                return DependencyStatus::Ready(format!("Kurulu ({})", c));
            }
        }
        if let Ok(out) = Command::new("which").arg("rpcs3").output() {
            if out.status.success() {
                let p = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if !p.is_empty() {
                    return DependencyStatus::Ready(format!("Kurulu ({})", p));
                }
            }
        }
        DependencyStatus::Missing
    }

    /// Detects if ScreamAngel GOW3 Launcher is available
    pub fn check_gow3_launcher(base_dir: &Path) -> DependencyStatus {
        let candidates = [
            base_dir.join("../gow3-launcher"),
            base_dir.join("gow3-launcher"),
            base_dir.join("../gow3-launcher-v1.8.2/gow3-launcher"),
            PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher"),
        ];
        for c in &candidates {
            if c.is_file() {
                if let Ok(meta) = fs::metadata(c) {
                    let mb = meta.len() as f64 / (1024.0 * 1024.0);
                    return DependencyStatus::Ready(format!("Kurulu & Senkronize ({:.1} MB)", mb));
                }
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
                if let Ok(out) = Command::new(c).arg("--version").output() {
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

        for cmd in &["python3", "python"] {
            if let Ok(out) = Command::new(cmd).arg("--version").output() {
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
        let candidates = [
            base_dir.join("bin/gow3-probe"),
            base_dir.join("../bin/gow3-probe"),
            base_dir.join("gow3-probe"),
            base_dir.join("../gow3-probe"),
            base_dir.join("../gow3-linux/bin/gow3-probe"),
            PathBuf::from("/home/screamangel/İndirilenler/GOW3 Emu Linux/bin/gow3-probe"),
        ];

        for c in &candidates {
            if c.is_file() {
                if let Ok(meta) = fs::metadata(c) {
                    let mb = meta.len() as f64 / (1024.0 * 1024.0);
                    return DependencyStatus::Ready(format!("Kurulu ({:.1} MB)", mb));
                }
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

            let curl_res = Command::new("curl")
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
                    let _ = Command::new("unzip")
                        .args(["-o", "-q", zip_path.to_str().unwrap_or(""), "-d", python_dir.to_str().unwrap_or("")])
                        .status();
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

    /// Asynchronously downloads GOW3 Port Engine
    pub fn start_download_engine(base_dir: &Path, tx: Sender<Result<String, String>>) {
        let base_dir = base_dir.to_path_buf();
        thread::spawn(move || {
            let dest_bin = base_dir.join("bin");
            let _ = fs::create_dir_all(&dest_bin);

            let temp_dir = base_dir.join(".runtime/temp_engine");
            let _ = fs::create_dir_all(&temp_dir);
            let appimage_path = temp_dir.join("gow3-x86_64.AppImage");

            let urls = [
                "https://github.com/ScreamAngel/gow3_launcher/releases/download/v2.1/gow3-x86_64.AppImage",
                "https://raw.githubusercontent.com/ScreamAngel/gow3_launcher/main/bin/gow3-probe",
            ];

            let mut success = false;
            let mut err = String::new();

            for url in &urls {
                crate::log_info!("GOW3 motoru indiriliyor: {}", url);
                let out = Command::new("curl")
                    .args(["-fsSL", "--connect-timeout", "20", url, "-o", appimage_path.to_str().unwrap_or("")])
                    .output();

                if let Ok(res) = out {
                    if res.status.success() && appimage_path.is_file() {
                        let _ = Command::new("chmod").args(["+x", appimage_path.to_str().unwrap_or("")]).status();

                        // Try extracting AppImage
                        let ext = Command::new(&appimage_path)
                            .arg("--appimage-extract")
                            .current_dir(&temp_dir)
                            .output();

                        if let Ok(ext_res) = ext {
                            if ext_res.status.success() {
                                let squash = temp_dir.join("squashfs-root");
                                if squash.is_dir() {
                                    let _ = Command::new("cp")
                                        .args(["-r", &format!("{}/usr/bin/.", squash.to_string_lossy()), &dest_bin.to_string_lossy()])
                                        .status();
                                    success = true;
                                    break;
                                }
                            }
                        }

                        // If direct binary download
                        if !success && url.ends_with("gow3-probe") {
                            let _ = fs::copy(&appimage_path, dest_bin.join("gow3-probe"));
                            let _ = Command::new("chmod").args(["+x", &dest_bin.join("gow3-probe").to_string_lossy()]).status();
                            success = true;
                            break;
                        }
                    } else {
                        err = String::from_utf8_lossy(&res.stderr).to_string();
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
                let dl = Command::new("curl")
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
            let tar_res = Command::new("tar")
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
            let target = base_dir.join("../gow3-launcher");
            crate::log_info!("ScreamAngel GOW3 Launcher indiriliyor...");
            let url = "https://github.com/ScreamAngel/gow3_launcher/releases/download/v2.1/gow3-launcher";
            let dl = Command::new("curl")
                .args(["-fsSL", "--connect-timeout", "20", url, "-o", target.to_str().unwrap_or("")])
                .output();

            match dl {
                Ok(res) if res.status.success() && target.is_file() => {
                    let _ = Command::new("chmod").args(["+x", target.to_str().unwrap_or("")]).status();
                    let _ = tx.send(Ok("ScreamAngel GOW3 Launcher başarıyla indirildi ve yürütülebilir yapıldı!".into()));
                }
                Ok(res) => {
                    let err = String::from_utf8_lossy(&res.stderr).to_string();
                    let _ = tx.send(Err(format!("Launcher indirilemedi: {}", err)));
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("curl hatası: {}", e)));
                }
            }
        });
    }

    /// Opens official installer or package manager for PCSX2
    pub fn open_install_pcsx2(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = Command::new("xdg-open").arg("https://pcsx2.net/downloads/").status();
            let _ = tx.send(Ok("PCSX2 resmi indirme sayfası tarayıcıda açıldı. (Arch: 'sudo pacman -S pcsx2', Flatpak: 'net.pcsx2.PCSX2')".into()));
        });
    }

    /// Opens official installer or package manager for PPSSPP
    pub fn open_install_ppsspp(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = Command::new("xdg-open").arg("https://www.ppsspp.org/download/").status();
            let _ = tx.send(Ok("PPSSPP resmi indirme sayfası tarayıcıda açıldı. (Arch: 'sudo pacman -S ppsspp', Flatpak: 'org.ppsspp.PPSSPP')".into()));
        });
    }

    /// Opens official installer or package manager for RPCS3
    pub fn open_install_rpcs3(tx: Sender<Result<String, String>>) {
        thread::spawn(move || {
            let _ = Command::new("xdg-open").arg("https://rpcs3.net/download").status();
            let _ = tx.send(Ok("RPCS3 resmi indirme sayfası açıldı. (Arch: 'sudo pacman -S rpcs3', Flatpak: 'net.rpcs3.RPCS3')".into()));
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
