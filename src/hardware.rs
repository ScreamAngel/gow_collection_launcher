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
        #[cfg(target_os = "windows")]
        let (gpu_name, vram_mb, refresh_rate_hz, cpu_name, cpu_cores) = detect_windows_hardware_bundle();
        #[cfg(not(target_os = "windows"))]
        let (gpu_name, vram_mb) = detect_gpu();
        let ram_mb = detect_ram();
        #[cfg(not(target_os = "windows"))]
        let refresh_rate_hz = detect_refresh_rate();
        #[cfg(not(target_os = "windows"))]
        let (cpu_name, cpu_cores, cpu_threads) = detect_cpu();
        #[cfg(target_os = "windows")]
        let cpu_threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(8);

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
                || gpu_lower.contains("radeon")
                || gpu_lower.contains("geforce")
                || gpu_lower.contains("arc ")
                || gpu_lower.contains("amd")
                || gpu_lower.contains("nvidia"));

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

#[cfg(target_os = "windows")]
fn detect_windows_hardware_bundle() -> (String, u64, u32, String, usize) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);
    let mut gpu_name = "Windows Vulkan/DX12 GPU".to_string();
    let mut vram_mb: u64 = 8192;
    let mut refresh_hz: u32 = 60;
    let mut cpu_name = "Modern x86_64 CPU".to_string();
    let mut cpu_cores = (threads / 2).max(1);

    let ps_script = r#"
$gpus = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -and $_.Name -notmatch 'Microsoft Basic' }
$gpu = $gpus | Sort-Object AdapterRAM -Descending | Select-Object -First 1
if (-not $gpu) { $gpu = Get-CimInstance Win32_VideoController | Select-Object -First 1 }
$gname = if ($gpu) { $gpu.Name } else { 'Windows GPU' }
$vram = [uint64]0
$regPaths = Get-ItemProperty 'HKLM:\SYSTEM\ControlSet001\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' -ErrorAction SilentlyContinue
foreach ($r in $regPaths) {
    if ($r.'HardwareInformation.qwMemorySize' -and $r.'HardwareInformation.qwMemorySize' -gt $vram) {
        $vram = [uint64]$r.'HardwareInformation.qwMemorySize'
    }
}
if ($vram -eq 0 -and $gpu -and $gpu.AdapterRAM) { $vram = [uint64]$gpu.AdapterRAM }
$vramMb = [math]::Floor($vram / 1MB)
if ($vramMb -lt 512) { $vramMb = 8192 }
$hz = ($gpus | Where-Object { $_.CurrentRefreshRate -gt 0 } | Sort-Object CurrentRefreshRate -Descending | Select-Object -First 1 -ExpandProperty CurrentRefreshRate)
if (-not $hz) { $hz = 60 }
$cpu = Get-CimInstance Win32_Processor | Select-Object -First 1
$cname = if ($cpu -and $cpu.Name) { $cpu.Name } else { 'Modern x86_64 CPU' }
$ccores = if ($cpu -and $cpu.NumberOfCores) { $cpu.NumberOfCores } else { 0 }
Write-Output "$gname|$vramMb|$hz|$cname|$ccores"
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
                if parts.len() >= 5 {
                    let gn = parts[0].trim();
                    if !gn.is_empty() {
                        gpu_name = gn.to_string();
                    }
                    if let Ok(v) = parts[1].trim().parse::<u64>() {
                        if v >= 512 {
                            vram_mb = v;
                        }
                    }
                    if let Ok(hz) = parts[2].trim().parse::<u32>() {
                        if (30..=500).contains(&hz) {
                            refresh_hz = hz;
                        }
                    }
                    let cn = parts[3].trim();
                    if !cn.is_empty() {
                        cpu_name = cn.to_string();
                    }
                    if let Ok(c) = parts[4].trim().parse::<usize>() {
                        if c > 0 {
                            cpu_cores = c;
                        }
                    }
                }
            }
        }
    }

    // Prefer accurate nvidia-smi VRAM/Name if NVIDIA driver is present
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
                    let name = parts[0].trim();
                    if !name.is_empty() {
                        gpu_name = name.to_string();
                    }
                    if let Ok(v) = parts[1].trim().parse::<u64>() {
                        if v >= 512 {
                            vram_mb = v;
                        }
                    }
                }
            }
        }
    }

    (gpu_name, vram_mb, refresh_hz, cpu_name, cpu_cores)
}

#[cfg(not(target_os = "windows"))]
fn detect_gpu() -> (String, u64) {
    // 1. Try nvidia-smi first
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

    // 2. Scan all DRM cards and pick the highest VRAM GPU (so iGPUs never mask discrete GPUs)
    let mut best_vram_mb: Option<u64> = None;
    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        for entry in entries.flatten() {
            let path = entry.path();
            let vram_path = path.join("device/mem_info_vram_total");
            if vram_path.is_file() {
                if let Ok(content) = fs::read_to_string(&vram_path) {
                    if let Ok(bytes) = content.trim().parse::<u64>() {
                        let mb = bytes / (1024 * 1024);
                        if best_vram_mb.map_or(true, |cur| mb > cur) {
                            best_vram_mb = Some(mb);
                        }
                    }
                }
            }
        }
    }

    // 3. Query lspci for actual GPU model name (discrete AMD/NVIDIA preferred over integrated display)
    let mut lspci_gpu: Option<String> = None;
    if let Ok(output) = Command::new("lspci").output() {
        if output.status.success() {
            let text = String::from_utf8_lossy(&output.stdout);
            for line in text.lines() {
                if line.contains("VGA compatible controller") || line.contains("3D controller") || line.contains("Display controller") {
                    let parts: Vec<&str> = line.split(':').collect();
                    if parts.len() >= 3 {
                        let candidate = parts[2..].join(":").trim().to_string();
                        let low = candidate.to_lowercase();
                        let is_discrete = low.contains("radeon") || low.contains("rx ") || low.contains("geforce") || low.contains("rtx") || low.contains("nvidia") || low.contains("arc");
                        if lspci_gpu.is_none() || is_discrete {
                            lspci_gpu = Some(candidate);
                            if is_discrete {
                                break;
                            }
                        }
                    }
                }
            }
        }
    }

    if let Some(mb) = best_vram_mb {
        let name = lspci_gpu.unwrap_or_else(|| "AMD Radeon / Intel Vulkan GPU".to_string());
        return (name, mb);
    }

    if let Some(name) = lspci_gpu {
        return (name, 8192);
    }

    ("Linux Vulkan GPU".to_string(), 8192)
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

#[cfg(not(target_os = "windows"))]
fn detect_refresh_rate() -> u32 {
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

#[cfg(not(target_os = "windows"))]
fn detect_cpu() -> (String, usize, usize) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);

    let mut model_name = "Modern x86_64 CPU".to_string();
    let mut cores = (threads / 2).max(1);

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
