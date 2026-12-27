use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpssppControls {
    pub up: String,
    pub down: String,
    pub left: String,
    pub right: String,
    pub triangle: String,
    pub square: String,
    pub circle: String,
    pub cross: String,
    pub l: String,
    pub r: String,
    pub start: String,
    pub select: String,
    pub an_up: String,
    pub an_down: String,
    pub an_left: String,
    pub an_right: String,
}

impl Default for PpssppControls {
    fn default() -> Self {
        Self {
            up: "1-19,10-19".to_string(),
            down: "1-20,10-20".to_string(),
            left: "1-21,10-21".to_string(),
            right: "1-22,10-22".to_string(),
            triangle: "1-47,10-188".to_string(), // S on keyboard, Triangle/Y on gamepad
            square: "1-29,10-191".to_string(),   // A on keyboard, Square/X on gamepad
            circle: "1-52,10-190".to_string(),   // X on keyboard, Circle/B on gamepad
            cross: "1-54,10-189".to_string(),    // Z on keyboard, Cross/A on gamepad
            l: "1-45,10-194".to_string(),        // Q on keyboard, L1/LB on gamepad
            r: "1-51,10-195".to_string(),        // W on keyboard, R1/RB on gamepad
            start: "1-62,10-197".to_string(),    // Space on keyboard, Start on gamepad
            select: "1-66,10-196".to_string(),   // Return on keyboard, Select on gamepad
            an_up: "1-37,10-4003".to_string(),   // I on keyboard, Left Stick Up
            an_down: "1-39,10-4002".to_string(), // K on keyboard, Left Stick Down
            an_left: "1-38,10-4001".to_string(), // J on keyboard, Left Stick Left
            an_right: "1-40,10-4000".to_string(),// L on keyboard, Left Stick Right
        }
    }
}

impl PpssppControls {
    /// WASD for movement + J (Light), U (Heavy), K (Jump), L (Grab), Q (Block), E (Item/Roll)
    pub fn recommended_action() -> Self {
        Self {
            up: "1-19,10-19".to_string(),
            down: "1-20,10-20".to_string(),
            left: "1-21,10-21".to_string(),
            right: "1-22,10-22".to_string(),
            triangle: "1-49,10-188".to_string(), // U (Heavy Attack)
            square: "1-38,10-191".to_string(),   // J (Light Attack)
            circle: "1-40,10-190".to_string(),   // L (Grab / Interact)
            cross: "1-39,10-189".to_string(),    // K (Jump)
            l: "1-45,10-194".to_string(),        // Q (Parry / Block)
            r: "1-33,10-195".to_string(),        // E (Roll / Evade / Magic)
            start: "1-66,10-197".to_string(),    // Return (Start)
            select: "1-67,10-196".to_string(),   // Backspace (Select)
            an_up: "1-51,10-4003".to_string(),   // W (Move Up)
            an_down: "1-47,10-4002".to_string(), // S (Move Down)
            an_left: "1-29,10-4001".to_string(), // A (Move Left)
            an_right: "1-32,10-4000".to_string(),// D (Move Right)
        }
    }

    /// Pure Gamepad / Controller profile
    pub fn gamepad_preset() -> Self {
        Self {
            up: "10-19".to_string(),
            down: "10-20".to_string(),
            left: "10-21".to_string(),
            right: "10-22".to_string(),
            triangle: "10-188".to_string(),
            square: "10-191".to_string(),
            circle: "10-190".to_string(),
            cross: "10-189".to_string(),
            l: "10-194".to_string(),
            r: "10-195".to_string(),
            start: "10-197".to_string(),
            select: "10-196".to_string(),
            an_up: "10-4003".to_string(),
            an_down: "10-4002".to_string(),
            an_left: "10-4001".to_string(),
            an_right: "10-4000".to_string(),
        }
    }

    pub fn get_binding(&self, action: &str) -> String {
        match action {
            "triangle" => self.triangle.clone(),
            "square" => self.square.clone(),
            "circle" => self.circle.clone(),
            "cross" => self.cross.clone(),
            "l" => self.l.clone(),
            "r" => self.r.clone(),
            "start" => self.start.clone(),
            "select" => self.select.clone(),
            "up" => self.up.clone(),
            "down" => self.down.clone(),
            "left" => self.left.clone(),
            "right" => self.right.clone(),
            "an_up" => self.an_up.clone(),
            "an_down" => self.an_down.clone(),
            "an_left" => self.an_left.clone(),
            "an_right" => self.an_right.clone(),
            _ => String::new(),
        }
    }

    pub fn set_keyboard_key(&mut self, action: &str, key_name: &str) {
        if let Some(code) = Self::key_name_to_ppsspp_code(key_name) {
            let current = self.get_binding(action);
            // Replace or prepend the keyboard 1-XX part while keeping 10-XX gamepad bindings
            let mut parts: Vec<String> = current
                .split(',')
                .filter(|p| !p.trim().starts_with("1-"))
                .map(|s| s.trim().to_string())
                .collect();
            parts.insert(0, format!("1-{}", code));
            let new_val = parts.join(",");

            match action {
                "triangle" => self.triangle = new_val,
                "square" => self.square = new_val,
                "circle" => self.circle = new_val,
                "cross" => self.cross = new_val,
                "l" => self.l = new_val,
                "r" => self.r = new_val,
                "start" => self.start = new_val,
                "select" => self.select = new_val,
                "up" => self.up = new_val,
                "down" => self.down = new_val,
                "left" => self.left = new_val,
                "right" => self.right = new_val,
                "an_up" => self.an_up = new_val,
                "an_down" => self.an_down = new_val,
                "an_left" => self.an_left = new_val,
                "an_right" => self.an_right = new_val,
                _ => {}
            }
        }
    }

    pub fn key_name_to_ppsspp_code(key_name: &str) -> Option<u32> {
        let clean = key_name.trim().to_uppercase();
        if clean.len() == 1 {
            let ch = clean.chars().next()?;
            if ch.is_ascii_alphabetic() {
                return Some((ch as u32) - ('A' as u32) + 29); // A=29 .. Z=54
            }
            if ch.is_ascii_digit() {
                return Some((ch as u32) - ('0' as u32) + 7);  // 0=7 .. 9=16
            }
        }

        match clean.as_str() {
            "UP" | "ARROWUP" => Some(19),
            "DOWN" | "ARROWDOWN" => Some(20),
            "LEFT" | "ARROWLEFT" => Some(21),
            "RIGHT" | "ARROWRIGHT" => Some(22),
            "SPACE" => Some(62),
            "ENTER" | "RETURN" => Some(66),
            "TAB" => Some(61),
            "ESCAPE" | "ESC" => Some(111),
            "BACKSPACE" => Some(67),
            "LEFTSHIFT" | "LSHIFT" => Some(59),
            "RIGHTSHIFT" | "RSHIFT" => Some(60),
            "LEFTCONTROL" | "LCTRL" => Some(113),
            "RIGHTCONTROL" | "RCTRL" => Some(114),
            "LEFTALT" | "LALT" => Some(57),
            "RIGHTALT" | "RALT" => Some(58),
            _ => None,
        }
    }

    pub fn format_binding_display(raw: &str) -> String {
        if raw.is_empty() {
            return "Atanmadı".to_string();
        }

        let parts: Vec<String> = raw
            .split(',')
            .map(|part| {
                let part = part.trim();
                if let Some(stripped) = part.strip_prefix("1-") {
                    if let Ok(code) = stripped.parse::<u32>() {
                        if (29..=54).contains(&code) {
                            if let Some(ch) = char::from_u32(code - 29 + ('A' as u32)) {
                                return ch.to_string();
                            }
                        } else if (7..=16).contains(&code) {
                            if let Some(ch) = char::from_u32(code - 7 + ('0' as u32)) {
                                return ch.to_string();
                            }
                        } else {
                            match code {
                                19 => return "Yukarı Ok (↑)".to_string(),
                                20 => return "Aşağı Ok (↓)".to_string(),
                                21 => return "Sol Ok (←)".to_string(),
                                22 => return "Sağ Ok (→)".to_string(),
                                62 => return "Space".to_string(),
                                66 => return "Enter".to_string(),
                                61 => return "Tab".to_string(),
                                67 => return "Backspace".to_string(),
                                111 => return "Esc".to_string(),
                                _ => return format!("Key #{}", code),
                            }
                        }
                    }
                } else if let Some(stripped) = part.strip_prefix("10-") {
                    if let Ok(code) = stripped.parse::<u32>() {
                        match code {
                            188 => return "Kol △ (Y)".to_string(),
                            189 => return "Kol ✕ (A)".to_string(),
                            190 => return "Kol ○ (B)".to_string(),
                            191 => return "Kol □ (X)".to_string(),
                            194 => return "Kol L1 (LB)".to_string(),
                            195 => return "Kol R1 (RB)".to_string(),
                            196 => return "Kol Select".to_string(),
                            197 => return "Kol Start".to_string(),
                            19 => return "Kol D-Pad ↑".to_string(),
                            20 => return "Kol D-Pad ↓".to_string(),
                            21 => return "Kol D-Pad ←".to_string(),
                            22 => return "Kol D-Pad →".to_string(),
                            4000 => return "Sol Analog →".to_string(),
                            4001 => return "Sol Analog ←".to_string(),
                            4002 => return "Sol Analog ↓".to_string(),
                            4003 => return "Sol Analog ↑".to_string(),
                            _ => return format!("Kol #{}", code),
                        }
                    }
                }
                part.to_string()
            })
            .collect();

        parts.join("  |  ")
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PpssppConfig {
    /// 3 = Vulkan, 0 = OpenGL, 1 = D3D11
    pub graphics_backend: i32,
    /// 0=Auto, 1=1x PSP (480x272), 2=2x, 3=3x (720p), 4=4x (1080p), 5=5x, 6=6x (1440p), 8=8x, 10=10x (4K)
    pub internal_resolution: u32,
    pub fullscreen: bool,
    pub vsync: bool,
    pub low_latency_present: bool,
    /// 0 = Off, 1 = 2x, 2 = 4x, 3 = 8x, 4 = 16x
    pub anisotropy_level: u32,
    /// 1 = Auto, 2 = Nearest, 3 = Linear, 4 = Linear on FMV
    pub texture_filtering: u32,
    /// Texture Replacement (HD Textures)
    pub replace_textures: bool,
    /// Dump Replaceable Textures to disk
    pub save_new_textures: bool,
    /// 1 = Off, 2 = 2x, 3 = 3x, 4 = 4x, 5 = 5x
    pub tex_scaling_level: u32,
    /// 0 = xBRZ, 1 = Hybrid, 2 = Bicubic, 3 = Hybrid + Bicubic
    pub tex_scaling_type: u32,
    pub tex_deposterize: bool,
    /// 0 = Off, 1, 2, 3...
    pub frame_skip: u32,
    pub auto_frame_skip: bool,
    pub shader_cache: bool,
    pub display_crop_16_9: bool,
    pub controls: PpssppControls,
}

impl Default for PpssppConfig {
    fn default() -> Self {
        Self {
            graphics_backend: 3,     // Vulkan
            internal_resolution: 4,  // 4x (1080p Full HD)
            fullscreen: true,
            vsync: true,
            low_latency_present: false,
            anisotropy_level: 4,     // 16x
            texture_filtering: 1,    // Auto
            replace_textures: true,  // Load HD Textures
            save_new_textures: false,
            tex_scaling_level: 1,    // Off by default when HD textures used
            tex_scaling_type: 0,     // xBRZ
            tex_deposterize: false,
            frame_skip: 0,           // Off (smooth 60 fps)
            auto_frame_skip: false,
            shader_cache: true,
            display_crop_16_9: true,
            controls: PpssppControls::default(),
        }
    }
}

impl PpssppConfig {
    /// Resolves the default PPSSPP configuration directory across Linux & Windows
    pub fn locate_ppsspp_dir() -> Option<PathBuf> {
        crate::platform::locate_ppsspp_config_dir()
    }

    pub fn get_serial_for_game(game_id: &str) -> Option<&'static str> {
        match game_id {
            "gow_coo" => Some("UCUS98653"),
            "gow_gos" => Some("UCUS98737"),
            _ => None,
        }
    }

    pub fn get_all_serials_for_game(game_id: &str) -> &'static [&'static str] {
        match game_id {
            "gow_coo" => &["UCUS98653", "UCUS-98653", "ULES00842", "ULES-00842", "UCES00842"],
            "gow_gos" => &["UCUS98737", "UCUS-98737", "UCES01473", "UCES-01473", "ULES01473"],
            _ => &[],
        }
    }

    /// Locates and loads PPSSPP configuration and controls
    pub fn locate_and_load(game_id: &str) -> (Option<PathBuf>, Self) {
        let ppsspp_dir = Self::locate_ppsspp_dir();
        let mut cfg = Self::default();

        let Some(dir) = ppsspp_dir else {
            return (None, cfg);
        };

        let system_dir = dir.join("PSP/SYSTEM");

        // 1. Load global ppsspp.ini
        let ini_path = system_dir.join("ppsspp.ini");
        if ini_path.is_file() {
            if let Ok(content) = fs::read_to_string(&ini_path) {
                cfg.parse_ini_content(&content);
            }
        }

        // 2. Load global controls.ini
        let controls_path = system_dir.join("controls.ini");
        if controls_path.is_file() {
            if let Ok(content) = fs::read_to_string(&controls_path) {
                cfg.parse_controls_content(&content);
            }
        }

        // 3. Check for game-specific override ini (e.g. UCUS98653_ppsspp.ini)
        if let Some(serial) = Self::get_serial_for_game(game_id) {
            let game_ini = system_dir.join(format!("{}_ppsspp.ini", serial));
            if game_ini.is_file() {
                if let Ok(content) = fs::read_to_string(&game_ini) {
                    cfg.parse_ini_content(&content);
                }
            }

            let game_ctrl = system_dir.join(format!("{}_controls.ini", serial));
            if game_ctrl.is_file() {
                if let Ok(content) = fs::read_to_string(&game_ctrl) {
                    cfg.parse_controls_content(&content);
                }
            }
        }

        (Some(dir), cfg)
    }

    pub fn parse_ini_content(&mut self, content: &str) {
        let mut current_section = "";
        for line in content.lines() {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                current_section = &trimmed[1..trimmed.len() - 1];
                continue;
            }

            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim();

                if current_section == "Graphics" {
                    match key {
                        "GraphicsBackend" => {
                            let clean = val.split_whitespace().next().unwrap_or(val);
                            if let Ok(v) = clean.parse::<i32>() {
                                self.graphics_backend = v;
                            }
                        }
                        "InternalResolution" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.internal_resolution = v;
                            }
                        }
                        "FullScreen" => {
                            self.fullscreen = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "VerticalSync" => {
                            self.vsync = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "LowLatencyPresent" => {
                            self.low_latency_present = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "AnisotropyLevel" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.anisotropy_level = v;
                            }
                        }
                        "TextureFiltering" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.texture_filtering = v;
                            }
                        }
                        "ReplaceTextures" => {
                            self.replace_textures = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "SaveNewTextures" => {
                            self.save_new_textures = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "TexScalingLevel" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.tex_scaling_level = v;
                            }
                        }
                        "TexScalingType" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.tex_scaling_type = v;
                            }
                        }
                        "TexDeposterize" => {
                            self.tex_deposterize = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "FrameSkip" => {
                            if let Ok(v) = val.parse::<u32>() {
                                self.frame_skip = v;
                            }
                        }
                        "AutoFrameSkip" => {
                            self.auto_frame_skip = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "ShaderCache" => {
                            self.shader_cache = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        "DisplayCropTo16x9" => {
                            self.display_crop_16_9 = val.eq_ignore_ascii_case("true") || val == "1";
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    pub fn parse_controls_content(&mut self, content: &str) {
        let mut in_mapping = false;
        for line in content.lines() {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let sec = &trimmed[1..trimmed.len() - 1];
                in_mapping = sec == "ControlMapping";
                continue;
            }

            if in_mapping {
                if let Some((key, val)) = trimmed.split_once('=') {
                    let key = key.trim();
                    let val = val.trim();
                    match key {
                        "Up" => self.controls.up = val.to_string(),
                        "Down" => self.controls.down = val.to_string(),
                        "Left" => self.controls.left = val.to_string(),
                        "Right" => self.controls.right = val.to_string(),
                        "Triangle" => self.controls.triangle = val.to_string(),
                        "Square" => self.controls.square = val.to_string(),
                        "Circle" => self.controls.circle = val.to_string(),
                        "Cross" => self.controls.cross = val.to_string(),
                        "L" => self.controls.l = val.to_string(),
                        "R" => self.controls.r = val.to_string(),
                        "Start" => self.controls.start = val.to_string(),
                        "Select" => self.controls.select = val.to_string(),
                        "An.Up" => self.controls.an_up = val.to_string(),
                        "An.Down" => self.controls.an_down = val.to_string(),
                        "An.Left" => self.controls.an_left = val.to_string(),
                        "An.Right" => self.controls.an_right = val.to_string(),
                        _ => {}
                    }
                }
            }
        }
    }

    /// Resolves the textures directory for this game
    pub fn get_game_textures_dir(game_id: &str) -> PathBuf {
        let ppsspp_root = Self::locate_ppsspp_dir().unwrap_or_else(|| PathBuf::from("."));
        let textures_root = ppsspp_root.join("PSP/TEXTURES");

        if let Some(serial) = Self::get_serial_for_game(game_id) {
            // Check if any alias exists
            for candidate in Self::get_all_serials_for_game(game_id) {
                let d = textures_root.join(candidate);
                if d.is_dir() {
                    return d;
                }
            }
            return textures_root.join(serial);
        }

        textures_root
    }

    /// Counts installed texture replacement files (.png, .dds, .etc, .jpg)
    pub fn count_replacement_textures(game_id: &str) -> usize {
        let dir = Self::get_game_textures_dir(game_id);
        if !dir.is_dir() {
            return 0;
        }

        let mut count = 0;
        Self::count_files_recursive(&dir, &mut count);
        count
    }

    fn count_files_recursive(dir: &Path, count: &mut usize) {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file() {
                    if let Some(ext) = p.extension() {
                        let ext_str = ext.to_string_lossy().to_lowercase();
                        if ext_str == "png" || ext_str == "dds" || ext_str == "jpg" || ext_str == "jpeg" || ext_str == "ini" {
                            *count += 1;
                        }
                    }
                } else if p.is_dir() {
                    Self::count_files_recursive(&p, count);
                }
            }
        }
    }

    /// Opens the game textures folder in system file manager
    pub fn open_textures_dir(game_id: &str) -> Result<(), String> {
        let dir = Self::get_game_textures_dir(game_id);
        let _ = fs::create_dir_all(&dir);

        crate::platform::open_path_in_file_manager(&dir)
            .map_err(|e| format!("Doku klasörü açılamadı: {}", e))?;

        Ok(())
    }

    /// Saves settings directly to ppsspp.ini and controls.ini
    pub fn save_sync(&self, game_id: &str) -> Result<(), String> {
        let ppsspp_dir = Self::locate_ppsspp_dir()
            .ok_or_else(|| "PPSSPP yapılandırma dizini bulunamadı".to_string())?;

        let system_dir = ppsspp_dir.join("PSP/SYSTEM");
        let _ = fs::create_dir_all(&system_dir);

        // 1. Update ppsspp.ini
        let ini_path = system_dir.join("ppsspp.ini");
        let mut ini_content = if ini_path.is_file() {
            fs::read_to_string(&ini_path).unwrap_or_default()
        } else {
            String::new()
        };

        let backend_str = match self.graphics_backend {
            0 => "0 (OPENGL)",
            1 => "1 (DIRECT3D9)",
            2 => "2 (DIRECT3D11)",
            _ => "3 (VULKAN)",
        };

        let patch_graphics_ini = |target_ini: &mut String| {
            Self::replace_ini_key(target_ini, "Graphics", "GraphicsBackend", backend_str);
            Self::replace_ini_key(target_ini, "Graphics", "InternalResolution", &self.internal_resolution.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "FullScreen", if self.fullscreen { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "VerticalSync", if self.vsync { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "LowLatencyPresent", if self.low_latency_present { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "AnisotropyLevel", &self.anisotropy_level.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "TextureFiltering", &self.texture_filtering.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "ReplaceTextures", if self.replace_textures { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "SaveNewTextures", if self.save_new_textures { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "TexScalingLevel", &self.tex_scaling_level.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "TexScalingType", &self.tex_scaling_type.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "TexDeposterize", if self.tex_deposterize { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "FrameSkip", &self.frame_skip.to_string());
            Self::replace_ini_key(target_ini, "Graphics", "AutoFrameSkip", if self.auto_frame_skip { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "ShaderCache", if self.shader_cache { "True" } else { "False" });
            Self::replace_ini_key(target_ini, "Graphics", "DisplayCropTo16x9", if self.display_crop_16_9 { "True" } else { "False" });
        };

        patch_graphics_ini(&mut ini_content);

        fs::write(&ini_path, &ini_content)
            .map_err(|e| format!("ppsspp.ini yazılamadı: {}", e))?;

        // 2. Update controls.ini
        let ctrl_path = system_dir.join("controls.ini");
        let mut ctrl_content = if ctrl_path.is_file() {
            fs::read_to_string(&ctrl_path).unwrap_or_default()
        } else {
            String::new()
        };

        let patch_controls_ini = |target_ctrl: &mut String| {
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Up", &self.controls.up);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Down", &self.controls.down);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Left", &self.controls.left);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Right", &self.controls.right);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Triangle", &self.controls.triangle);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Square", &self.controls.square);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Circle", &self.controls.circle);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Cross", &self.controls.cross);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "L", &self.controls.l);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "R", &self.controls.r);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Start", &self.controls.start);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "Select", &self.controls.select);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "An.Up", &self.controls.an_up);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "An.Down", &self.controls.an_down);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "An.Left", &self.controls.an_left);
            Self::replace_ini_key(target_ctrl, "ControlMapping", "An.Right", &self.controls.an_right);
        };

        patch_controls_ini(&mut ctrl_content);

        fs::write(&ctrl_path, &ctrl_content)
            .map_err(|e| format!("controls.ini yazılamadı: {}", e))?;

        // 3. If game-specific ini exists across any regional serial, patch only matching keys without wiping overrides
        for serial in Self::get_all_serials_for_game(game_id) {
            let game_ini = system_dir.join(format!("{}_ppsspp.ini", serial));
            if game_ini.is_file() {
                if let Ok(mut g_ini) = fs::read_to_string(&game_ini) {
                    patch_graphics_ini(&mut g_ini);
                    let _ = fs::write(&game_ini, g_ini);
                }
            }
            let game_ctrl = system_dir.join(format!("{}_controls.ini", serial));
            if game_ctrl.is_file() {
                if let Ok(mut g_ctrl) = fs::read_to_string(&game_ctrl) {
                    patch_controls_ini(&mut g_ctrl);
                    let _ = fs::write(&game_ctrl, g_ctrl);
                }
            }
        }

        crate::log_info!(
            "PPSSPP yapılandırması başarıyla eşitlendi (Oyun: {}, Çözünürlük: {}x, Backend: {}, Textures: {})",
            game_id,
            self.internal_resolution,
            backend_str,
            self.replace_textures
        );

        Ok(())
    }

    fn replace_ini_key(content: &mut String, target_section: &str, key: &str, new_value: &str) {
        let mut lines: Vec<String> = content.lines().map(|s| s.to_string()).collect();
        let mut in_section = false;
        let mut key_found = false;
        let mut section_found = false;
        let mut last_section_line = None;

        for (i, line) in lines.iter_mut().enumerate() {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                let sec = &trimmed[1..trimmed.len() - 1];
                if in_section {
                    in_section = false;
                }
                if sec.eq_ignore_ascii_case(target_section) {
                    in_section = true;
                    section_found = true;
                }
                continue;
            }

            if in_section {
                last_section_line = Some(i);
                if let Some((k, _)) = trimmed.split_once('=') {
                    if k.trim().eq_ignore_ascii_case(key) {
                        *line = format!("{} = {}", key, new_value);
                        key_found = true;
                        break;
                    }
                }
            }
        }

        if !key_found {
            let new_line = format!("{} = {}", key, new_value);
            if section_found {
                if let Some(pos) = last_section_line {
                    lines.insert(pos + 1, new_line);
                } else {
                    for (i, line) in lines.iter().enumerate() {
                        let trimmed = line.trim().trim_start_matches('\u{feff}');
                        if trimmed.starts_with('[') && trimmed.ends_with(']') {
                            let sec = &trimmed[1..trimmed.len() - 1];
                            if sec.eq_ignore_ascii_case(target_section) {
                                lines.insert(i + 1, new_line);
                                break;
                            }
                        }
                    }
                }
            } else {
                lines.push(String::new());
                lines.push(format!("[{}]", target_section));
                lines.push(new_line);
            }
        }

        *content = lines.join("\n");
        if !content.ends_with('\n') {
            content.push('\n');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ppsspp_config_parse_and_replace() {
        let mut sample_ini = r#"[General]
Language = tr_TR
[Graphics]
GraphicsBackend = 3 (VULKAN)
InternalResolution = 4
FullScreen = False
[ControlMapping]
Triangle = 1-47,10-188
"#
        .to_string();

        let mut cfg = PpssppConfig::default();
        cfg.parse_ini_content(&sample_ini);
        assert_eq!(cfg.graphics_backend, 3);
        assert_eq!(cfg.internal_resolution, 4);
        assert!(!cfg.fullscreen);

        PpssppConfig::replace_ini_key(&mut sample_ini, "Graphics", "InternalResolution", "6");
        assert!(sample_ini.contains("InternalResolution = 6"));

        PpssppConfig::replace_ini_key(&mut sample_ini, "Graphics", "NewKey", "TestVal");
        assert!(sample_ini.contains("NewKey = TestVal"));
    }

    #[test]
    fn test_ppsspp_controls_format() {
        let disp = PpssppControls::format_binding_display("1-47,10-188");
        assert!(disp.contains('S'));
        assert!(disp.contains('△') || disp.contains('Y'));
    }
}
