//! Cross-platform OS abstraction layer for Linux & Windows (with Dual-Boot support).

use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[cfg(windows)]
const HIGH_PRIORITY_CLASS: u32 = 0x0000_0080;

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetPriorityClass(h_process: *mut std::ffi::c_void, dw_priority_class: u32) -> i32;
}

/// Returns true when compiled for Windows.
pub const fn is_windows() -> bool {
    cfg!(target_os = "windows")
}

/// Returns human-readable OS name for UI badges and logs.
pub const fn os_display_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "Windows"
    } else if cfg!(target_os = "macos") {
        "macOS"
    } else {
        "Linux"
    }
}

/// Prevents background helper processes from spawning a black console window on Windows.
pub fn hide_console_window(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Resolves the current user's home directory across Linux and Windows.
pub fn user_home_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        if let Ok(profile) = std::env::var("USERPROFILE") {
            if !profile.is_empty() {
                return Some(PathBuf::from(profile));
            }
        }
        if let (Ok(drive), Ok(path)) = (std::env::var("HOMEDRIVE"), std::env::var("HOMEPATH")) {
            let combined = format!("{}{}", drive, path);
            if !combined.is_empty() {
                return Some(PathBuf::from(combined));
            }
        }
        if let Ok(home) = std::env::var("HOME") {
            if !home.is_empty() {
                return Some(PathBuf::from(home));
            }
        }
        None
    }
    #[cfg(not(windows))]
    {
        std::env::var("HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
    }
}

/// Returns user Documents directory (used by PCSX2/PPSSPP on Windows).
pub fn documents_dir() -> Option<PathBuf> {
    user_home_dir().map(|h| h.join("Documents"))
}

/// Returns Roaming AppData directory on Windows, or ~/.config on Linux.
pub fn config_root_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("APPDATA")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Roaming")))
    }
    #[cfg(not(windows))]
    {
        std::env::var("XDG_CONFIG_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join(".config")))
    }
}

/// Returns Local AppData directory on Windows, or ~/.local/share on Linux.
pub fn local_data_root_dir() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        std::env::var("LOCALAPPDATA")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join("AppData").join("Local")))
    }
    #[cfg(not(windows))]
    {
        std::env::var("XDG_DATA_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join(".local").join("share")))
    }
}

/// Returns OS cache directory (~/.cache on Linux, %LOCALAPPDATA% or temp on Windows).
pub fn cache_root_dir() -> PathBuf {
    #[cfg(windows)]
    {
        local_data_root_dir().unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(not(windows))]
    {
        std::env::var("XDG_CACHE_HOME")
            .ok()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| user_home_dir().map(|h| h.join(".cache")))
            .unwrap_or_else(std::env::temp_dir)
    }
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            return (meta.permissions().mode() & 0o111) != 0;
        }
        false
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Cross-platform executable lookup across PATH (handles `;` on Windows and `:` on Unix).
pub fn which_binary_path(name: &str) -> Option<PathBuf> {
    if name.is_empty() {
        return None;
    }

    let direct = Path::new(name);
    let has_path_sep = name.contains('/') || name.contains('\\');
    if has_path_sep && is_executable_file(direct) {
        return Some(direct.to_path_buf());
    }

    #[cfg(windows)]
    let extensions: Vec<String> = {
        if direct.extension().is_some() {
            vec![String::new()]
        } else {
            let pathext = std::env::var("PATHEXT")
                .unwrap_or_else(|_| ".EXE;.CMD;.BAT;.COM".to_string());
            let mut exts: Vec<String> = pathext
                .split(';')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_lowercase())
                .collect();
            if !exts.iter().any(|e| e == ".exe") {
                exts.insert(0, ".exe".to_string());
            }
            exts.push(String::new());
            exts
        }
    };

    #[cfg(windows)]
    if has_path_sep {
        for ext in &extensions {
            let candidate = PathBuf::from(format!("{}{}", name, ext));
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    if let Some(path_os) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_os) {
            #[cfg(windows)]
            {
                for ext in &extensions {
                    let candidate = dir.join(format!("{}{}", name, ext));
                    if candidate.is_file() {
                        return Some(candidate);
                    }
                }
            }
            #[cfg(not(windows))]
            {
                let candidate = dir.join(name);
                if is_executable_file(&candidate) {
                    return Some(candidate);
                }
            }
        }
    }

    None
}

/// Terminates a spawned process along with any wrapper/child descendants (e.g. `gamemoderun` or `gow3-launcher`).
pub fn kill_process_tree(child: &mut std::process::Child) {
    let pid = child.id();
    #[cfg(windows)]
    {
        let mut tk = Command::new("taskkill");
        hide_console_window(&mut tk);
        let _ = tk.args(["/F", "/T", "/PID", &pid.to_string()]).output();
    }
    #[cfg(not(windows))]
    {
        if which_binary("pkill") {
            let _ = Command::new("pkill").args(["-TERM", "-P", &pid.to_string()]).output();
        }
    }
    let _ = child.kill();
    #[cfg(not(windows))]
    {
        if which_binary("pkill") {
            let _ = Command::new("pkill").args(["-KILL", "-P", &pid.to_string()]).output();
        }
    }
}

/// Returns true if a binary exists directly or on system PATH.
pub fn which_binary(name: &str) -> bool {
    which_binary_path(name).is_some()
}

/// Opens a folder or file in the native OS file manager.
pub fn open_path_in_file_manager(path: &Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Dosya gezgini açılamadı: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Finder açılamadı: {}", e))?;
        Ok(())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("Dosya yöneticisi açılamadı: {}", e))?;
        Ok(())
    }
}

/// Opens a URL in the system default web browser.
pub fn open_url_in_browser(url: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        let mut cmd = Command::new("cmd");
        hide_console_window(&mut cmd);
        cmd.args(["/C", "start", "", url])
            .spawn()
            .map_err(|e| format!("Tarayıcı açılamadı: {}", e))?;
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Tarayıcı açılamadı: {}", e))?;
        Ok(())
    }
    #[cfg(all(not(windows), not(target_os = "macos")))]
    {
        Command::new("xdg-open")
            .arg(url)
            .spawn()
            .map_err(|e| format!("Tarayıcı açılamadı: {}", e))?;
        Ok(())
    }
}

/// Marks a file as executable on Unix; no-op on Windows.
pub fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o755);
            let _ = std::fs::set_permissions(path, perms);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
    }
}

/// Returns whether the platform GameMode / Performance Boost layer is available.
pub fn is_gamemode_available() -> bool {
    #[cfg(windows)]
    {
        // Windows High Priority process class is always built-in
        true
    }
    #[cfg(not(windows))]
    {
        which_binary("gamemoderun") || which_binary("gamemoded")
    }
}

/// Returns platform-specific GameMode title and description for UI.
pub fn gamemode_ui_labels() -> (&'static str, &'static str) {
    #[cfg(windows)]
    {
        (
            "⚡ Windows Yüksek Performans Modu (GameMode)",
            "Oyun sürecini Windows Yüksek Öncelik (High Priority) modunda başlatarak takılmaları azaltır ve maksimum FPS sağlar. (Durum: ● Aktif / Dahili)",
        )
    }
    #[cfg(not(windows))]
    {
        if which_binary("gamemoderun") || which_binary("gamemoded") {
            (
                "⚡ Feral GameMode (Maksimum Performans)",
                "Linux işlemci ve GPU önceliğini performans moduna alarak (Feral GameMode) en yüksek FPS'i sağlar. (Durum: ● Kurulu)",
            )
        } else {
            (
                "⚡ Feral GameMode (Maksimum Performans)",
                "Feral GameMode optimizasyon katmanı (gamemoderun / gamemoded). (Durum: ⚠ Sistemde gamemode paketi bulunamadı)",
            )
        }
    }
}

/// Returns platform-specific active mode label for status notifications.
pub fn gamemode_engine_name() -> &'static str {
    #[cfg(windows)]
    {
        "Windows High Priority (GameMode)"
    }
    #[cfg(not(windows))]
    {
        "Feral GameMode"
    }
}

/// Parses an integer return code from `busctl`, `gdbus`, or `dbus-send` GameMode replies.
pub fn parse_gamemode_dbus_reply(stdout: &str) -> Option<i32> {
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return None;
    }
    // busctl: "i 0" or "i -1"
    if let Some(rest) = trimmed.strip_prefix("i ") {
        if let Ok(code) = rest.trim().parse::<i32>() {
            return Some(code);
        }
    }
    // gdbus: "(0,)" or "(-1,)"
    if trimmed.starts_with('(') && trimmed.ends_with(')') {
        let inner = trimmed
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim_end_matches(',')
            .trim();
        if let Ok(code) = inner.parse::<i32>() {
            return Some(code);
        }
    }
    // dbus-send: "... int32 0"
    for line in trimmed.lines() {
        let l = line.trim();
        if let Some(rest) = l.strip_prefix("int32 ") {
            if let Ok(code) = rest.trim().parse::<i32>() {
                return Some(code);
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn call_gamemode_dbus_method(method: &str, pid: u32) -> Option<i32> {
    let pid_str = pid.to_string();

    if which_binary("busctl") {
        if let Ok(out) = Command::new("busctl")
            .args([
                "--user",
                "call",
                "com.feralinteractive.GameMode",
                "/com/feralinteractive/GameMode",
                "com.feralinteractive.GameMode",
                method,
                "i",
                &pid_str,
            ])
            .output()
        {
            if out.status.success() {
                if let Some(code) = parse_gamemode_dbus_reply(&String::from_utf8_lossy(&out.stdout)) {
                    return Some(code);
                }
            }
        }
    }

    if which_binary("gdbus") {
        let full_method = format!("com.feralinteractive.GameMode.{}", method);
        if let Ok(out) = Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "com.feralinteractive.GameMode",
                "--object-path",
                "/com/feralinteractive/GameMode",
                "--method",
                &full_method,
                &pid_str,
            ])
            .output()
        {
            if out.status.success() {
                if let Some(code) = parse_gamemode_dbus_reply(&String::from_utf8_lossy(&out.stdout)) {
                    return Some(code);
                }
            }
        }
    }

    if which_binary("dbus-send") {
        let full_method = format!("com.feralinteractive.GameMode.{}", method);
        let arg = format!("int32:{}", pid);
        if let Ok(out) = Command::new("dbus-send")
            .args([
                "--session",
                "--type=method_call",
                "--print-reply",
                "--dest=com.feralinteractive.GameMode",
                "/com/feralinteractive/GameMode",
                &full_method,
                &arg,
            ])
            .output()
        {
            if out.status.success() {
                if let Some(code) = parse_gamemode_dbus_reply(&String::from_utf8_lossy(&out.stdout)) {
                    return Some(code);
                }
            }
        }
    }

    None
}

/// RAII guard that keeps Feral GameMode active via user D-Bus for the lifetime of a launched game.
///
/// Why this is needed in addition to `gamemoderun`:
/// Emulators with Linux file capabilities (e.g. Arch/AUR `pcsx2-qt` with `cap_net_admin,cap_net_raw=eip`)
/// execute under kernel `AT_SECURE=1` + `dumpable=0`. As a result, `ld.so` silently ignores
/// `LD_PRELOAD=libgamemodeauto.so.0` and `gamemoded` cannot read `/proc/<emu_pid>/exe`.
/// Registering the unprivileged `gow-hub` launcher PID with `gamemoded` while the game is running
/// guarantees GameMode (CPU governor, GPU performance mode, screensaver inhibit) activates for every
/// game and deactivates immediately when the game closes.
#[derive(Debug)]
pub struct LinuxGameModeGuard {
    #[cfg(target_os = "linux")]
    registered_pid: Option<u32>,
}

impl LinuxGameModeGuard {
    pub fn acquire(enabled: bool) -> Self {
        #[cfg(target_os = "linux")]
        {
            if !enabled || !is_gamemode_available() {
                return Self { registered_pid: None };
            }
            let self_pid = std::process::id();
            match call_gamemode_dbus_method("RegisterGame", self_pid) {
                Some(0) => {
                    crate::log_info!("Feral GameMode D-Bus üzerinden aktifleştirildi (Launcher PID: {}).", self_pid);
                    Self { registered_pid: Some(self_pid) }
                }
                Some(code) => {
                    crate::log_warn!("Feral GameMode RegisterGame beklenmeyen kod döndürdü: {} (PID: {})", code, self_pid);
                    Self { registered_pid: None }
                }
                None => {
                    crate::log_warn!("Feral GameMode D-Bus kaydı yapılamadı (gamemoded veya D-Bus aracı erişilemiyor).");
                    Self { registered_pid: None }
                }
            }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = enabled;
            Self {}
        }
    }

    pub fn is_active(&self) -> bool {
        #[cfg(target_os = "linux")]
        {
            self.registered_pid.is_some()
        }
        #[cfg(not(target_os = "linux"))]
        {
            false
        }
    }
}

impl Drop for LinuxGameModeGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        {
            if let Some(pid) = self.registered_pid.take() {
                let _ = call_gamemode_dbus_method("UnregisterGame", pid);
                crate::log_info!("Feral GameMode devre dışı bırakıldı (Launcher PID: {}).", pid);
            }
        }
    }
}

/// On Windows, boosts a freshly spawned game process to HIGH_PRIORITY_CLASS.
pub fn apply_windows_game_priority(child: &std::process::Child, enabled: bool) {
    #[cfg(windows)]
    {
        if enabled {
            use std::os::windows::io::AsRawHandle;
            let handle = child.as_raw_handle();
            if !handle.is_null() {
                unsafe {
                    let _ = SetPriorityClass(handle, HIGH_PRIORITY_CLASS);
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (child, enabled);
    }
}

/// Auto-detects an emulator binary across Linux and Windows install locations.
/// Supported keys: "pcsx2", "ppsspp", "rpcs3", "shadps4"
pub fn find_emulator_binary(emu_key: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();
        let prog_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
        let prog_files_x86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
        let local_app = local_data_root_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Default\AppData\Local"));
        let home = user_home_dir().unwrap_or_else(|| PathBuf::from(r"C:\Users\Default"));

        let (exe_names, folder_names): (&[&str], &[&str]) = match emu_key {
            "pcsx2" => (
                &["pcsx2-qt.exe", "pcsx2-qtx64.exe", "pcsx2-qtx64-avx2.exe", "pcsx2.exe"],
                &["PCSX2", "pcsx2", "PCSX2-Qt"],
            ),
            "ppsspp" => (
                &["PPSSPPWindows64.exe", "PPSSPPWindows.exe", "ppsspp.exe"],
                &["PPSSPP", "ppsspp"],
            ),
            "rpcs3" => (
                &["rpcs3.exe"],
                &["RPCS3", "rpcs3"],
            ),
            "shadps4" => (
                &["shadPS4.exe", "shadps4.exe"],
                &["shadPS4", "shadps4"],
            ),
            _ => return None,
        };

        // 1. Check PATH first
        for exe in exe_names {
            if let Some(found) = which_binary_path(exe) {
                return Some(found);
            }
        }

        // 2. Check common Windows install roots & drives (including dual-boot D:/E: drives)
        let mut roots = vec![
            local_app.join("Programs"),
            local_app.clone(),
            PathBuf::from(&prog_files),
            PathBuf::from(&prog_files_x86),
            home.join("Emulators"),
            home.join("Games"),
            home.join("Desktop"),
            home.join("Downloads"),
            PathBuf::from(r"C:\"),
            PathBuf::from(r"C:\Emulators"),
            PathBuf::from(r"C:\Games"),
            PathBuf::from(r"D:\"),
            PathBuf::from(r"D:\Emulators"),
            PathBuf::from(r"D:\Games"),
            PathBuf::from(r"E:\Emulators"),
            PathBuf::from(r"E:\Games"),
        ];
        if let Ok(cur) = std::env::current_dir() {
            roots.push(cur.join("emulators"));
            if let Some(parent) = cur.parent() {
                roots.push(parent.join("emulators"));
                roots.push(parent.to_path_buf());
            }
        }

        for root in roots {
            for folder in folder_names {
                let dir = root.join(folder);
                if dir.is_dir() {
                    for exe in exe_names {
                        candidates.push(dir.join(exe));
                    }
                }
            }
        }

        for c in candidates {
            if c.is_file() {
                return Some(c);
            }
        }
        None
    }

    #[cfg(not(windows))]
    {
        let (static_paths, bin_names): (&[&str], &[&str]) = match emu_key {
            "pcsx2" => (
                &[
                    "/usr/bin/pcsx2",
                    "/usr/bin/pcsx2-qt",
                    "/usr/local/bin/pcsx2",
                    "/var/lib/flatpak/exports/bin/net.pcsx2.PCSX2",
                ],
                &["pcsx2", "pcsx2-qt"],
            ),
            "ppsspp" => (
                &[
                    "/usr/bin/PPSSPPSDL",
                    "/usr/bin/ppsspp",
                    "/usr/bin/ppsspp-qt",
                    "/usr/local/bin/ppsspp",
                    "/var/lib/flatpak/exports/bin/org.ppsspp.PPSSPP",
                ],
                &["PPSSPPSDL", "ppsspp", "ppsspp-qt"],
            ),
            "rpcs3" => (
                &[
                    "/usr/bin/rpcs3",
                    "/usr/local/bin/rpcs3",
                    "/var/lib/flatpak/exports/bin/net.rpcs3.RPCS3",
                ],
                &["rpcs3"],
            ),
            "shadps4" => (
                &["/usr/bin/shadps4", "/usr/local/bin/shadps4"],
                &["shadps4", "shadPS4"],
            ),
            _ => return None,
        };

        let flatpak_id = match emu_key {
            "pcsx2" => Some("net.pcsx2.PCSX2"),
            "ppsspp" => Some("org.ppsspp.PPSSPP"),
            "rpcs3" => Some("net.rpcs3.RPCS3"),
            _ => None,
        };

        for p in static_paths {
            let path = Path::new(p);
            if is_executable_file(path) {
                return Some(path.to_path_buf());
            }
        }
        if let (Some(home), Some(fid)) = (user_home_dir(), flatpak_id) {
            let user_fp = home.join(".local/share/flatpak/exports/bin").join(fid);
            if is_executable_file(&user_fp) {
                return Some(user_fp);
            }
        }
        for name in bin_names {
            if let Some(found) = which_binary_path(name) {
                return Some(found);
            }
        }
        None
    }
}

/// Returns the default executable name/path string for an emulator when not auto-detected.
pub fn default_emulator_bin_str(emu_key: &str) -> String {
    if let Some(found) = find_emulator_binary(emu_key) {
        return found.to_string_lossy().to_string();
    }
    #[cfg(windows)]
    {
        match emu_key {
            "pcsx2" => "pcsx2-qt.exe".to_string(),
            "ppsspp" => "PPSSPPWindows64.exe".to_string(),
            "rpcs3" => "rpcs3.exe".to_string(),
            "shadps4" => "shadPS4.exe".to_string(),
            _ => String::new(),
        }
    }
    #[cfg(not(windows))]
    {
        match emu_key {
            "pcsx2" => "/usr/bin/pcsx2".to_string(),
            "ppsspp" => "/usr/bin/PPSSPPSDL".to_string(),
            "rpcs3" => "/usr/bin/rpcs3".to_string(),
            "shadps4" => "/usr/bin/shadps4".to_string(),
            _ => String::new(),
        }
    }
}

/// Locates the standalone GOW3 launcher binary (Linux or Windows .exe).
pub fn find_gow3_launcher_binary(base_dir: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(windows)]
    {
        candidates.push(base_dir.join("gow3-launcher-win.exe"));
        candidates.push(base_dir.join("gow3-launcher.exe"));
        if let Some(parent) = base_dir.parent() {
            candidates.push(parent.join("gow3-launcher-win.exe"));
            candidates.push(parent.join("gow3-launcher.exe"));
            candidates.push(parent.join("gow3-win/gow3-launcher-win.exe"));
            candidates.push(parent.join("gow3-win/gow3-launcher.exe"));
            candidates.push(parent.join("gow3-launcher-v1.8.2/gow3-launcher-win.exe"));
        }
    }

    #[cfg(not(windows))]
    {
        candidates.push(base_dir.join("../gow3-launcher"));
        candidates.push(base_dir.join("gow3-launcher"));
        candidates.push(base_dir.join("gow3-linux/gow3-launcher"));
        candidates.push(base_dir.join("../gow3-linux/gow3-launcher"));
        candidates.push(base_dir.join("../gow3-launcher-v1.8.2/gow3-launcher"));
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Locates the GOW3 engine probe/emulator binary across Linux & Windows.
pub fn find_gow3_engine_binary(base_dir: &Path) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(windows)]
    {
        candidates.push(base_dir.join("bin/gow3-probe.exe"));
        candidates.push(base_dir.join("gow3-probe.exe"));
        candidates.push(base_dir.join("bin/shadPS4.exe"));
        if let Some(parent) = base_dir.parent() {
            candidates.push(parent.join("bin/gow3-probe.exe"));
            candidates.push(parent.join("gow3-probe.exe"));
            candidates.push(parent.join("gow3-win/bin/gow3-probe.exe"));
            candidates.push(parent.join("bin/shadPS4.exe"));
        }
        if let Some(emu) = find_emulator_binary("shadps4") {
            candidates.push(emu);
        }
    }

    #[cfg(not(windows))]
    {
        candidates.push(base_dir.join("bin/gow3-probe"));
        candidates.push(base_dir.join("../bin/gow3-probe"));
        candidates.push(base_dir.join("gow3-probe"));
        candidates.push(base_dir.join("../gow3-probe"));
        candidates.push(base_dir.join("gow3-linux/bin/gow3-probe"));
        candidates.push(base_dir.join("../gow3-linux/bin/gow3-probe"));
        if let Some(emu) = find_emulator_binary("shadps4") {
            candidates.push(emu);
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

/// Resolves PCSX2 configuration directory across Linux and Windows (including custom portable installs).
pub fn locate_pcsx2_config_dir_with_custom(custom_bin: Option<&str>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();

        if let Some(exe) = custom_bin.filter(|s| !s.trim().is_empty()).map(PathBuf::from).or_else(|| find_emulator_binary("pcsx2")) {
            if let Some(parent) = exe.parent() {
                if parent.join("portable.txt").is_file() || parent.join("inis").is_dir() {
                    candidates.push(parent.to_path_buf());
                }
            }
        }
        if let Some(docs) = documents_dir() {
            candidates.push(docs.join("PCSX2"));
        }
        if let Some(cfg) = config_root_dir() {
            candidates.push(cfg.join("PCSX2"));
        }
        if let Some(local) = local_data_root_dir() {
            candidates.push(local.join("PCSX2"));
        }

        for c in &candidates {
            if c.is_dir() {
                return Some(c.clone());
            }
        }
        candidates.into_iter().next()
    }

    #[cfg(not(windows))]
    {
        let _ = custom_bin;
        let home = user_home_dir()?;
        let standard_path = home.join(".config/PCSX2");
        let flatpak_path = home.join(".var/app/net.pcsx2.PCSX2/config/PCSX2");
        if standard_path.join("inis/PCSX2.ini").is_file() {
            return Some(standard_path);
        }
        if flatpak_path.join("inis/PCSX2.ini").is_file() || flatpak_path.is_dir() {
            return Some(flatpak_path);
        }
        if standard_path.is_dir() {
            return Some(standard_path);
        }
        Some(standard_path)
    }
}

/// Resolves PCSX2 configuration directory across Linux and Windows (including portable installs).
pub fn locate_pcsx2_config_dir() -> Option<PathBuf> {
    locate_pcsx2_config_dir_with_custom(None)
}

/// Resolves PPSSPP configuration root (directory containing `PSP/SYSTEM/ppsspp.ini`) across Linux & Windows.
pub fn locate_ppsspp_config_dir_with_custom(custom_bin: Option<&str>) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();

        // Portable memstick folder next to PPSSPPWindows64.exe
        if let Some(exe) = custom_bin.filter(|s| !s.trim().is_empty()).map(PathBuf::from).or_else(|| find_emulator_binary("ppsspp")) {
            if let Some(parent) = exe.parent() {
                let memstick = parent.join("memstick");
                if memstick.is_dir() {
                    candidates.push(memstick);
                }
            }
        }
        if let Some(docs) = documents_dir() {
            candidates.push(docs.join("PPSSPP"));
        }
        if let Some(cfg) = config_root_dir() {
            candidates.push(cfg.join("PPSSPP"));
        }

        for c in &candidates {
            if c.join("PSP").is_dir() || c.is_dir() {
                return Some(c.clone());
            }
        }
        candidates.into_iter().next()
    }

    #[cfg(not(windows))]
    {
        let _ = custom_bin;
        let home = user_home_dir()?;
        let standard_path = home.join(".config/ppsspp");
        let flatpak_path = home.join(".var/app/org.ppsspp.PPSSPP/config/ppsspp");
        if standard_path.join("PSP").is_dir() {
            return Some(standard_path);
        }
        if flatpak_path.join("PSP").is_dir() || flatpak_path.is_dir() {
            return Some(flatpak_path);
        }
        if standard_path.is_dir() {
            return Some(standard_path);
        }
        Some(standard_path)
    }
}

/// Resolves PPSSPP configuration root (directory containing `PSP/SYSTEM/ppsspp.ini`) across Linux & Windows.
pub fn locate_ppsspp_config_dir() -> Option<PathBuf> {
    locate_ppsspp_config_dir_with_custom(None)
}

/// Resolves RPCS3 root directory (containing `config.yml`, `custom_configs/`, `dev_flash/`, `dev_hdd0/`) across Linux & Windows.
pub fn locate_rpcs3_config_dir_with_custom(custom_bin: Option<&str>) -> PathBuf {
    #[cfg(windows)]
    {
        let mut candidates: Vec<PathBuf> = Vec::new();

        // On Windows, RPCS3 is commonly portable right next to rpcs3.exe!
        if let Some(exe) = custom_bin.filter(|s| !s.trim().is_empty()).map(PathBuf::from).or_else(|| find_emulator_binary("rpcs3")) {
            if let Some(parent) = exe.parent() {
                candidates.push(parent.to_path_buf());
            }
        }
        if let Some(cfg) = config_root_dir() {
            candidates.push(cfg.join("RPCS3"));
        }
        if let Some(local) = local_data_root_dir() {
            candidates.push(local.join("RPCS3"));
        }

        for c in &candidates {
            if c.join("dev_flash").is_dir() || c.join("config.yml").is_file() || c.join("dev_hdd0").is_dir() {
                return c.clone();
            }
        }
        candidates
            .into_iter()
            .find(|c| c.is_dir())
            .or_else(|| config_root_dir().map(|c| c.join("RPCS3")))
            .unwrap_or_else(|| std::env::temp_dir().join("rpcs3"))
    }

    #[cfg(not(windows))]
    {
        let _ = custom_bin;
        if let Some(home) = user_home_dir() {
            let std_dir = home.join(".config/rpcs3");
            let flatpak_dir = home.join(".var/app/net.rpcs3.RPCS3/config/rpcs3");
            let std_populated = std_dir.join("dev_flash").is_dir() || std_dir.join("config.yml").is_file() || std_dir.join("dev_hdd0").is_dir();
            let fp_populated = flatpak_dir.join("dev_flash").is_dir() || flatpak_dir.join("config.yml").is_file() || flatpak_dir.join("dev_hdd0").is_dir();
            if std_populated {
                return std_dir;
            }
            if fp_populated {
                return flatpak_dir;
            }
            if std_dir.is_dir() {
                return std_dir;
            }
            if flatpak_dir.is_dir() {
                return flatpak_dir;
            }
            return std_dir;
        }
        std::env::temp_dir().join("rpcs3")
    }
}

/// Resolves RPCS3 root directory across Linux & Windows.
pub fn locate_rpcs3_config_dir() -> PathBuf {
    locate_rpcs3_config_dir_with_custom(None)
}

/// Resolves RPCS3 cache/log directory across Linux and Windows.
pub fn locate_rpcs3_cache_dir() -> PathBuf {
    #[cfg(windows)]
    {
        let rpcs3_dir = locate_rpcs3_config_dir();
        if rpcs3_dir.join("RPCS3.log").is_file() || rpcs3_dir.join("cache").is_dir() {
            return rpcs3_dir;
        }
        cache_root_dir().join("rpcs3")
    }

    #[cfg(not(windows))]
    {
        let std_cache = cache_root_dir().join("rpcs3");
        if std_cache.join("RPCS3.log").is_file() || std_cache.is_dir() {
            return std_cache;
        }
        if let Some(home) = user_home_dir() {
            let flatpak_cache = home.join(".var/app/net.rpcs3.RPCS3/cache/rpcs3");
            if flatpak_cache.join("RPCS3.log").is_file() || flatpak_cache.is_dir() {
                return flatpak_cache;
            }
        }
        std_cache
    }
}

/// Returns candidate Windows/Linux game directories to scan for ROMs/ISOs/GOW3.
pub fn common_games_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = user_home_dir() {
        roots.push(home.join("Games"));
        roots.push(home.join("Downloads"));
        roots.push(home.join("İndirilenler"));
        roots.push(home.join("Documents"));
    }

    #[cfg(windows)]
    {
        for letter in b'C'..=b'Z' {
            let drive = format!("{}:\\", letter as char);
            let dp = PathBuf::from(&drive);
            if dp.is_dir() {
                let g = dp.join("Games");
                if g.is_dir() {
                    roots.push(g);
                }
                let r = dp.join("ROMs");
                if r.is_dir() {
                    roots.push(r);
                }
                let emu = dp.join("Emulators");
                if emu.is_dir() {
                    roots.push(emu);
                }
            }
        }
    }

    #[cfg(not(windows))]
    {
        for root_str in &["/run/media", "/media", "/mnt"] {
            let mp = PathBuf::from(root_str);
            if mp.is_dir() {
                roots.push(mp);
            }
        }
    }

    roots
}

/// Helper for platform-appropriate path placeholder hints in UI inputs.
pub fn hint_game_path() -> &'static str {
    if cfg!(target_os = "windows") {
        r"C:\Games\PS2\God of War (USA).iso"
    } else {
        "/home/user/Games/PS2/God of War (USA).iso"
    }
}

pub fn hint_emulator_bin(emu: &str) -> &'static str {
    if cfg!(target_os = "windows") {
        match emu {
            "pcsx2" => r"C:\Program Files\PCSX2\pcsx2-qt.exe",
            "ppsspp" => r"C:\Program Files\PPSSPP\PPSSPPWindows64.exe",
            "rpcs3" => r"C:\RPCS3\rpcs3.exe",
            _ => r"C:\Emulators\pcsx2-qt.exe",
        }
    } else {
        match emu {
            "pcsx2" => "/usr/bin/pcsx2",
            "ppsspp" => "/usr/bin/PPSSPPSDL",
            "rpcs3" => "/usr/bin/rpcs3",
            _ => "/usr/bin/pcsx2",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_platform_paths_and_os_helpers() {
        assert!(!os_display_name().is_empty());
        assert!(user_home_dir().is_some());
        assert!(config_root_dir().is_some());
        assert!(!default_emulator_bin_str("pcsx2").is_empty());
        assert!(!default_emulator_bin_str("ppsspp").is_empty());
        assert!(!default_emulator_bin_str("rpcs3").is_empty());
        let (title, desc) = gamemode_ui_labels();
        assert!(!title.is_empty());
        assert!(!desc.is_empty());
    }

    #[test]
    fn test_parse_gamemode_dbus_reply() {
        assert_eq!(parse_gamemode_dbus_reply("i 0\n"), Some(0));
        assert_eq!(parse_gamemode_dbus_reply("i -1"), Some(-1));
        assert_eq!(parse_gamemode_dbus_reply("(0,)\n"), Some(0));
        assert_eq!(parse_gamemode_dbus_reply("(-1,)"), Some(-1));
        assert_eq!(
            parse_gamemode_dbus_reply("method return time=1.2 sender=:1.0 -> destination=:1.1\n   int32 0\n"),
            Some(0)
        );
        assert_eq!(parse_gamemode_dbus_reply(""), None);
        assert_eq!(parse_gamemode_dbus_reply("invalid"), None);
    }

    #[test]
    fn test_linux_gamemode_guard_disabled_is_inactive() {
        let guard = LinuxGameModeGuard::acquire(false);
        assert!(!guard.is_active());
    }
}
