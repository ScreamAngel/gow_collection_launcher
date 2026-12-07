#[cfg(not(target_os = "windows"))]
use std::fs;
use std::process::Command;

#[cfg(target_os = "windows")]
#[repr(C)]
struct MemoryStatusEx {
    dw_length: u32,
    dw_memory_load: u32,
    ull_total_phys: u64,
    ull_avail_phys: u64,
    ull_total_page_file: u64,
    ull_avail_page_file: u64,
    ull_total_virtual: u64,
    ull_avail_virtual: u64,
    ull_avail_extended_virtual: u64,
}

#[cfg(target_os = "windows")]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
}

#[derive(Debug, Clone)]
pub struct HardwareProfile {
    pub gpu_name: String,
    pub vram_mb: u64,
    pub ram_mb: u64,
    pub cpu_name: String,
    pub cpu_cores: usize,
    pub cpu_threads: usize,
    pub refresh_rate_hz: u32,
    pub cpu_grade: &'static str,
    pub recommended_preset: &'static str,
    pub recommended_resolution: &'static str,
    pub recommended_fps: u32,
    pub recommended_vram_budget: u32,
    pub recommended_dmem: u32,
}

impl HardwareProfile {
    pub fn detect() -> Self {
        let (gpu_name, vram_mb) = detect_gpu();
        let ram_mb = detect_ram();
        let refresh_rate_hz = detect_refresh_rate();
        let (cpu_name, cpu_cores, cpu_threads) = detect_cpu();

        let cpu_grade = if cpu_threads >= 16 || cpu_cores >= 8 {
            "Üst Seviye (Kusursuz / 60-144 FPS)"
        } else if cpu_threads >= 12 || cpu_cores >= 6 {
            "Güçlü (60 FPS İdeal)"
        } else if cpu_threads >= 8 {
            "Orta Seviye (40-60 FPS)"
        } else {
            "Giriş Seviyesi (30 FPS Hedefi)"
        };

        // Determine recommended preset & graphics parameters
        let gpu_lower = gpu_name.to_lowercase();
        let is_high_end_gpu = vram_mb >= 8000
            && (gpu_lower.contains("rtx")
                || gpu_lower.contains("rx 6")
                || gpu_lower.contains("rx 7")
                || gpu_lower.contains("rx 9")
                || gpu_lower.contains("radeon pro")
                || gpu_lower.contains("geforce"));

        let (recommended_preset, recommended_resolution, recommended_fps, recommended_vram_budget) =
            if vram_mb >= 10000 && is_high_end_gpu && cpu_threads >= 12 {
                ("Ultra", "1440p", refresh_rate_hz.min(144).max(60), 8192)
            } else if vram_mb >= 6000 {
                ("Balanced", "1080p", refresh_rate_hz.min(144).max(60), 6144)
            } else if vram_mb >= 4000 {
                ("Low", "720p", 60, 4096)
            } else {
                ("UltraLow", "480p", 30, 2048)
            };

        let recommended_dmem = if ram_mb >= 30000 {
            12288
        } else if ram_mb >= 15000 {
            8192
        } else {
            4096
        };

        Self {
            gpu_name,
            vram_mb,
            ram_mb,
            cpu_name,
            cpu_cores,
            cpu_threads,
            refresh_rate_hz,
            cpu_grade,
            recommended_preset,
            recommended_resolution,
            recommended_fps,
            recommended_vram_budget,
            recommended_dmem,
        }
    }
}

fn detect_gpu() -> (String, u64) {
    // 1. Try nvidia-smi (works on both Linux and Windows with NVIDIA drivers)
    let mut nv_cmd = Command::new("nvidia-smi");
    crate::platform::hide_console_window(&mut nv_cmd);
    if let Ok(output) = nv_cmd
        .args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])
        .output()
    {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = text.lines().next() {
                let parts: Vec<&str> = line.split(',').collect();
                if parts.len() >= 2 {
                    let name = parts[0].trim().to_string();
                    let vram = parts[1].trim().parse::<u64>().unwrap_or(8192);
                    if !name.is_empty() {
                        return (name, vram);
                    }
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        // 2. Windows WMI + 64-bit Registry VRAM query (avoids WMI 4GB 32-bit cap)
        let ps_script = r#"
$gpus = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic' }
$gpu = $gpus | Sort-Object AdapterRAM -Descending | Select-Object -First 1
if (-not $gpu) { $gpu = Get-CimInstance Win32_VideoController | Select-Object -First 1 }
$name = if ($gpu) { $gpu.Name } else { 'Windows GPU' }
$vram = 0
$regPaths = Get-ItemProperty 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue
foreach ($r in $regPaths) {
    if ($r.'HardwareInformation.qwMemorySize' -and $r.'HardwareInformation.qwMemorySize' -gt $vram) {
        $vram = [uint64]$r.'HardwareInformation.qwMemorySize'
    }
}
if ($vram -eq 0 -and $gpu -and $gpu.AdapterRAM) { $vram = [uint64]$gpu.AdapterRAM }
$vramMb = [math]::Floor($vram / 1MB)
if ($vramMb -lt 512) { $vramMb = 8192 }
Write-Output "$name|$vramMb"
"#;
        let mut ps = Command::new("powershell");
        crate::platform::hide_console_window(&mut ps);
        if let Ok(output) = ps
            .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", ps_script])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(line) = text.lines().rev().find(|l| l.contains('|')) {
                    let parts: Vec<&str> = line.split('|').collect();
                    if parts.len() >= 2 {
                        let name = parts[0].trim().to_string();
                        let vram = parts[1].trim().parse::<u64>().unwrap_or(8192);
                        if !name.is_empty() {
                            return (name, vram);
                        }
                    }
                }
            }
        }
        return ("Windows Vulkan/DX12 GPU".to_string(), 8192);
    }

    #[cfg(not(target_os = "windows"))]
    {
        // 2. Try AMD / Intel DRM sysfs
        if let Ok(entries) = fs::read_dir("/sys/class/drm") {
            for entry in entries.flatten() {
                let path = entry.path();
                let vram_path = path.join("device/mem_info_vram_total");
                if vram_path.is_file() {
                    if let Ok(content) = fs::read_to_string(&vram_path) {
                        if let Ok(bytes) = content.trim().parse::<u64>() {
                            let mb = bytes / (1024 * 1024);
                            return ("AMD/Intel Vulkan GPU".to_string(), mb);
                        }
                    }
                }
            }
        }

        // 3. Fallback to lspci
        if let Ok(output) = Command::new("lspci").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if line.contains("VGA compatible controller") || line.contains("3D controller") {
                        let parts: Vec<&str> = line.split(':').collect();
                        if parts.len() >= 3 {
                            return (parts[2].trim().to_string(), 8192);
                        }
                    }
                }
            }
        }

        ("Linux Vulkan GPU".to_string(), 8192)
    }
}

fn detect_ram() -> u64 {
    #[cfg(target_os = "windows")]
    {
        let mut status = MemoryStatusEx {
            dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        let ok = unsafe { GlobalMemoryStatusEx(&mut status as *mut MemoryStatusEx) };
        if ok != 0 && status.ull_total_phys > 0 {
            return status.ull_total_phys / (1024 * 1024);
        }
        return 16384;
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(content) = fs::read_to_string("/proc/meminfo") {
            for line in content.lines() {
                if line.starts_with("MemTotal:") {
                    let parts: Vec<&str> = line.split_whitespace().collect();
                    if parts.len() >= 2 {
                        if let Ok(kb) = parts[1].parse::<u64>() {
                            return kb / 1024;
                        }
                    }
                }
            }
        }
        16384
    }
}

fn detect_refresh_rate() -> u32 {
    #[cfg(target_os = "windows")]
    {
        let mut ps = Command::new("powershell");
        crate::platform::hide_console_window(&mut ps);
        if let Ok(output) = ps
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "(Get-CimInstance Win32_VideoController | Where-Object { $_.CurrentRefreshRate -gt 0 } | Sort-Object CurrentRefreshRate -Descending | Select-Object -First 1 -ExpandProperty CurrentRefreshRate)",
            ])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Ok(hz) = text.trim().parse::<u32>() {
                    if (30..=500).contains(&hz) {
                        return hz;
                    }
                }
            }
        }
        return 60;
    }

    #[cfg(not(target_os = "windows"))]
    {
        // 1. Check hyprctl monitors -j (JSON format - fastest and most reliable under Hyprland)
        if let Ok(output) = Command::new("hyprctl").args(["monitors", "-j"]).output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(pos) = text.find("\"refreshRate\":") {
                    let rest = &text[pos + 14..];
                    let num_str: String = rest
                        .chars()
                        .skip_while(|c| c.is_whitespace())
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect();
                    if let Ok(hz_f) = num_str.parse::<f32>() {
                        if (30.0..=500.0).contains(&hz_f) {
                            return hz_f.round() as u32;
                        }
                    }
                }
            }
        }

        // 2. Check standard hyprctl monitors output
        if let Ok(output) = Command::new("hyprctl").arg("monitors").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if line.contains('@') {
                        if let Some(at_idx) = line.find('@') {
                            let after_at = &line[at_idx + 1..];
                            let token = after_at.split_whitespace().next().unwrap_or("");
                            let num_str: String = token
                                .chars()
                                .take_while(|c| c.is_ascii_digit() || *c == '.')
                                .collect();
                            if let Ok(hz_f) = num_str.parse::<f32>() {
                                if (30.0..=500.0).contains(&hz_f) {
                                    return hz_f.round() as u32;
                                }
                            }
                        }
                    }
                }
            }
        }

        // 3. Check wlr-randr (Wayland generic)
        if let Ok(output) = Command::new("wlr-randr").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if line.contains("(current)") && line.contains("Hz") {
                        if let Some(hz_idx) = line.find("Hz") {
                            let before_hz = &line[..hz_idx];
                            if let Some(comma_idx) = before_hz.rfind(',') {
                                let num_str = before_hz[comma_idx + 1..].trim();
                                if let Ok(hz_f) = num_str.parse::<f32>() {
                                    if (30.0..=500.0).contains(&hz_f) {
                                        return hz_f.round() as u32;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 4. Check xrandr (X11 / XWayland)
        if let Ok(output) = Command::new("xrandr").output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                for line in text.lines() {
                    if line.contains('*') {
                        for part in line.split_whitespace() {
                            if part.contains('*') {
                                let clean = part.replace(['*', '+'], "");
                                if let Ok(hz_f) = clean.parse::<f32>() {
                                    if (30.0..=500.0).contains(&hz_f) {
                                        return hz_f.round() as u32;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        60
    }
}

fn detect_cpu() -> (String, usize, usize) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);

    let mut model_name = "Modern x86_64 CPU".to_string();
    let mut cores = (threads / 2).max(1);

    #[cfg(target_os = "windows")]
    {
        let mut ps = Command::new("powershell");
        crate::platform::hide_console_window(&mut ps);
        if let Ok(output) = ps
            .args([
                "-NoProfile",
                "-WindowStyle",
                "Hidden",
                "-Command",
                "$c = Get-CimInstance Win32_Processor | Select-Object -First 1; if ($c) { Write-Output \"$($c.Name)|$($c.NumberOfCores)\" }",
            ])
            .output()
        {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(line) = text.lines().rev().find(|l| l.contains('|')) {
                    let parts: Vec<&str> = line.split('|').collect();
                    if !parts[0].trim().is_empty() {
                        model_name = parts[0].trim().to_string();
                    }
                    if parts.len() >= 2 {
                        if let Ok(c) = parts[1].trim().parse::<usize>() {
                            if c > 0 {
                                cores = c;
                            }
                        }
                    }
                }
            }
        }
        return (model_name, cores, threads);
    }

    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(content) = fs::read_to_string("/proc/cpuinfo") {
            for line in content.lines() {
                if line.starts_with("model name") {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 2 {
                        model_name = parts[1].trim().to_string();
                        break;
                    }
                }
            }
            for line in content.lines() {
                if line.starts_with("cpu cores") {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 2 {
                        if let Ok(c) = parts[1].trim().parse::<usize>() {
                            cores = c;
                            break;
                        }
                    }
                }
            }
        }

        (model_name, cores, threads)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_detect_hardware() {
        let profile = HardwareProfile::detect();
        println!("DETECTED REFRESH RATE: {} Hz", profile.refresh_rate_hz);
        assert!(!profile.gpu_name.is_empty());
        assert!(profile.vram_mb > 0);
        assert!(profile.ram_mb > 0);
        assert!(profile.cpu_threads > 0);
        assert!(profile.refresh_rate_hz >= 30);
    }
}
