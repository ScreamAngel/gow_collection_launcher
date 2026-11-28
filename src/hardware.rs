use std::fs;
use std::process::Command;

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
        let is_high_end_gpu = vram_mb >= 8000
            && (gpu_name.to_lowercase().contains("rtx")
                || gpu_name.to_lowercase().contains("rx 6")
                || gpu_name.to_lowercase().contains("rx 7")
                || gpu_name.to_lowercase().contains("radeon pro")
                || gpu_name.to_lowercase().contains("geforce"));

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
    // 1. Try nvidia-smi
    if let Ok(output) = Command::new("nvidia-smi")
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
                    return (name, vram);
                }
            }
        }
    }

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

fn detect_ram() -> u64 {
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
                    if hz_f >= 30.0 && hz_f <= 500.0 {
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
                // Example line: "1920x1080@144.06300 at 0x0"
                if line.contains('@') {
                    if let Some(at_idx) = line.find('@') {
                        let after_at = &line[at_idx + 1..];
                        let token = after_at.split_whitespace().next().unwrap_or("");
                        let num_str: String = token
                            .chars()
                            .take_while(|c| c.is_ascii_digit() || *c == '.')
                            .collect();
                        if let Ok(hz_f) = num_str.parse::<f32>() {
                            if hz_f >= 30.0 && hz_f <= 500.0 {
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
                // Example line: "1920x1080 px, 144.063004 Hz (current)"
                if line.contains("(current)") && line.contains("Hz") {
                    if let Some(hz_idx) = line.find("Hz") {
                        let before_hz = &line[..hz_idx];
                        if let Some(comma_idx) = before_hz.rfind(',') {
                            let num_str = before_hz[comma_idx + 1..].trim();
                            if let Ok(hz_f) = num_str.parse::<f32>() {
                                if hz_f >= 30.0 && hz_f <= 500.0 {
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
                                if hz_f >= 30.0 && hz_f <= 500.0 {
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

fn detect_cpu() -> (String, usize, usize) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(8);

    let mut model_name = "Modern x86_64 CPU".to_string();
    let mut cores = threads / 2;
    if cores == 0 {
        cores = 1;
    }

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
