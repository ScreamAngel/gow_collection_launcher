use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedHardware {
    #[serde(default)]
    pub gpu_name: String,
    #[serde(default)]
    pub vram_mb: u64,
    #[serde(default)]
    pub ram_mb: u64,
    #[serde(default)]
    pub refresh_rate_hz: u32,
    #[serde(default)]
    pub cpu_name: String,
    #[serde(default)]
    pub cpu_cores: usize,
    #[serde(default)]
    pub cpu_threads: usize,
}

impl Default for CachedHardware {
    fn default() -> Self {
        Self {
            gpu_name: "Auto-detected GPU".into(),
            vram_mb: 8192,
            ram_mb: 16384,
            refresh_rate_hz: 60,
            cpu_name: "Auto-detected CPU".into(),
            cpu_cores: 8,
            cpu_threads: 16,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeyboardBindings {
    #[serde(default = "default_triangle")]
    pub triangle: String,
    #[serde(default = "default_circle")]
    pub circle: String,
    #[serde(default = "default_cross")]
    pub cross: String,
    #[serde(default = "default_square")]
    pub square: String,
    #[serde(default = "default_l1")]
    pub l1: String,
    #[serde(default = "default_r1")]
    pub r1: String,
    #[serde(default = "default_l2")]
    pub l2: String,
    #[serde(default = "default_r2")]
    pub r2: String,
    #[serde(default = "default_l3")]
    pub l3: String,
    #[serde(default = "default_r3")]
    pub r3: String,
    #[serde(default = "default_options")]
    pub options: String,
    #[serde(default = "default_touchpad")]
    pub touchpad_center: String,
    #[serde(default = "default_up")]
    pub pad_up: String,
    #[serde(default = "default_down")]
    pub pad_down: String,
    #[serde(default = "default_left")]
    pub pad_left: String,
    #[serde(default = "default_right")]
    pub pad_right: String,
    #[serde(default = "default_ax_lx_min")]
    pub axis_left_x_minus: String,
    #[serde(default = "default_ax_lx_plus")]
    pub axis_left_x_plus: String,
    #[serde(default = "default_ax_ly_min")]
    pub axis_left_y_minus: String,
    #[serde(default = "default_ax_ly_plus")]
    pub axis_left_y_plus: String,
    #[serde(default = "default_ax_rx_min")]
    pub axis_right_x_minus: String,
    #[serde(default = "default_ax_rx_plus")]
    pub axis_right_x_plus: String,
    #[serde(default = "default_ax_ry_min")]
    pub axis_right_y_minus: String,
    #[serde(default = "default_ax_ry_plus")]
    pub axis_right_y_plus: String,
}

fn default_triangle() -> String { "u".into() }
fn default_circle() -> String { "j".into() }
fn default_cross() -> String { "g".into() }
fn default_square() -> String { "t".into() }
fn default_l1() -> String { "q".into() }
fn default_r1() -> String { "e".into() }
fn default_l2() -> String { "z".into() }
fn default_r2() -> String { "x".into() }
fn default_l3() -> String { "c".into() }
fn default_r3() -> String { "v".into() }
fn default_options() -> String { "enter".into() }
fn default_touchpad() -> String { "backspace".into() }
fn default_up() -> String { "up".into() }
fn default_down() -> String { "down".into() }
fn default_left() -> String { "left".into() }
fn default_right() -> String { "right".into() }
fn default_ax_lx_min() -> String { "a".into() }
fn default_ax_lx_plus() -> String { "d".into() }
fn default_ax_ly_min() -> String { "w".into() }
fn default_ax_ly_plus() -> String { "s".into() }
fn default_ax_rx_min() -> String { "kp4".into() }
fn default_ax_rx_plus() -> String { "kp6".into() }
fn default_ax_ry_min() -> String { "kp8".into() }
fn default_ax_ry_plus() -> String { "kp2".into() }

impl Default for KeyboardBindings {
    fn default() -> Self {
        Self::recommended()
    }
}

impl KeyboardBindings {
    pub fn recommended() -> Self {
        Self {
            triangle: "u".into(),
            circle: "j".into(),
            cross: "g".into(),
            square: "t".into(),
            l1: "q".into(),
            r1: "e".into(),
            l2: "z".into(),
            r2: "x".into(),
            l3: "c".into(),
            r3: "v".into(),
            options: "enter".into(),
            touchpad_center: "backspace".into(),
            pad_up: "up".into(),
            pad_down: "down".into(),
            pad_left: "left".into(),
            pad_right: "right".into(),
            axis_left_x_minus: "a".into(),
            axis_left_x_plus: "d".into(),
            axis_left_y_minus: "w".into(),
            axis_left_y_plus: "s".into(),
            axis_right_x_minus: "kp4".into(),
            axis_right_x_plus: "kp6".into(),
            axis_right_y_minus: "kp8".into(),
            axis_right_y_plus: "kp2".into(),
        }
    }

    pub fn mouse_keyboard() -> Self {
        Self {
            triangle: "mouse2".into(),      // Sağ Tık = Ağır Vuruş
            square: "mouse1".into(),        // Sol Tık = Hafif Vuruş
            circle: "e".into(),             // E = Yakala / Etkileşim
            cross: "space".into(),          // Space = Zıpla
            l1: "q".into(),                 // Q = Savunma / Parry
            r1: "f".into(),                 // F = İkincil Silah
            l2: "shift".into(),             // Shift = Büyü
            r2: "ctrl".into(),              // Ctrl = Öğe / Yay
            l3: "c".into(),
            r3: "v".into(),
            options: "enter".into(),
            touchpad_center: "backspace".into(),
            pad_up: "1".into(),
            pad_down: "2".into(),
            pad_left: "3".into(),
            pad_right: "4".into(),
            axis_left_x_minus: "a".into(),
            axis_left_x_plus: "d".into(),
            axis_left_y_minus: "w".into(),
            axis_left_y_plus: "s".into(),
            axis_right_x_minus: "left".into(),
            axis_right_x_plus: "right".into(),
            axis_right_y_minus: "up".into(),
            axis_right_y_plus: "down".into(),
        }
    }

    pub fn get_binding(&self, target: &str) -> String {
        match target {
            "triangle" => self.triangle.clone(),
            "circle" => self.circle.clone(),
            "cross" => self.cross.clone(),
            "square" => self.square.clone(),
            "l1" => self.l1.clone(),
            "r1" => self.r1.clone(),
            "l2" => self.l2.clone(),
            "r2" => self.r2.clone(),
            "l3" => self.l3.clone(),
            "r3" => self.r3.clone(),
            "options" => self.options.clone(),
            "touchpad_center" => self.touchpad_center.clone(),
            "pad_up" => self.pad_up.clone(),
            "pad_down" => self.pad_down.clone(),
            "pad_left" => self.pad_left.clone(),
            "pad_right" => self.pad_right.clone(),
            "axis_left_x_minus" => self.axis_left_x_minus.clone(),
            "axis_left_x_plus" => self.axis_left_x_plus.clone(),
            "axis_left_y_minus" => self.axis_left_y_minus.clone(),
            "axis_left_y_plus" => self.axis_left_y_plus.clone(),
            "axis_right_x_minus" => self.axis_right_x_minus.clone(),
            "axis_right_x_plus" => self.axis_right_x_plus.clone(),
            "axis_right_y_minus" => self.axis_right_y_minus.clone(),
            "axis_right_y_plus" => self.axis_right_y_plus.clone(),
            _ => String::new(),
        }
    }

    pub fn set_binding(&mut self, target: &str, new_key: String) {
        match target {
            "triangle" => self.triangle = new_key,
            "circle" => self.circle = new_key,
            "cross" => self.cross = new_key,
            "square" => self.square = new_key,
            "l1" => self.l1 = new_key,
            "r1" => self.r1 = new_key,
            "l2" => self.l2 = new_key,
            "r2" => self.r2 = new_key,
            "l3" => self.l3 = new_key,
            "r3" => self.r3 = new_key,
            "options" => self.options = new_key,
            "touchpad_center" => self.touchpad_center = new_key,
            "pad_up" => self.pad_up = new_key,
            "pad_down" => self.pad_down = new_key,
            "pad_left" => self.pad_left = new_key,
            "pad_right" => self.pad_right = new_key,
            "axis_left_x_minus" => self.axis_left_x_minus = new_key,
            "axis_left_x_plus" => self.axis_left_x_plus = new_key,
            "axis_left_y_minus" => self.axis_left_y_minus = new_key,
            "axis_left_y_plus" => self.axis_left_y_plus = new_key,
            "axis_right_x_minus" => self.axis_right_x_minus = new_key,
            "axis_right_x_plus" => self.axis_right_x_plus = new_key,
            "axis_right_y_minus" => self.axis_right_y_minus = new_key,
            "axis_right_y_plus" => self.axis_right_y_plus = new_key,
            _ => {}
        }
    }

    pub fn format_key_display(key_str: &str) -> String {
        match key_str.trim().to_lowercase().as_str() {
            "kp0" => "Numpad 0".to_string(),
            "kp1" => "Numpad 1".to_string(),
            "kp2" => "Numpad 2".to_string(),
            "kp3" => "Numpad 3".to_string(),
            "kp4" => "Numpad 4".to_string(),
            "kp5" => "Numpad 5".to_string(),
            "kp6" => "Numpad 6".to_string(),
            "kp7" => "Numpad 7".to_string(),
            "kp8" => "Numpad 8".to_string(),
            "kp9" => "Numpad 9".to_string(),
            "kpplus" | "kp_plus" => "Numpad +".to_string(),
            "kpminus" | "kp_minus" => "Numpad -".to_string(),
            "kpasterisk" | "kp_multiply" => "Numpad *".to_string(),
            "kpslash" | "kp_divide" => "Numpad /".to_string(),
            "kpenter" | "kp_enter" => "Numpad Enter".to_string(),
            "kpperiod" | "kp_period" => "Numpad .".to_string(),
            "leftbutton" | "mouse1" => "🖱 Fare Sol Tık".to_string(),
            "rightbutton" | "mouse2" => "🖱 Fare Sağ Tık".to_string(),
            "middlebutton" | "mouse3" => "🖱 Fare Orta Tık".to_string(),
            "sidebuttonback" | "mouse4" => "🖱 Fare Yan 1 (Geri)".to_string(),
            "sidebuttonforward" | "mouse5" => "🖱 Fare Yan 2 (İleri)".to_string(),
            "shift" | "lshift" => "Shift".to_string(),
            "ctrl" | "lctrl" => "Ctrl".to_string(),
            "alt" | "lalt" => "Alt".to_string(),
            "space" => "Boşluk (Space)".to_string(),
            "enter" | "return" => "Enter".to_string(),
            "backspace" => "Backspace".to_string(),
            "up" => "Yukarı Ok (↑)".to_string(),
            "down" => "Aşağı Ok (↓)".to_string(),
            "left" => "Sol Ok (←)".to_string(),
            "right" => "Sağ Ok (→)".to_string(),
            s if s.len() == 1 => s.to_uppercase(),
            s => s.to_uppercase(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gow3Config {
    #[serde(default)]
    pub first_launch_done: bool,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub game_dir: String,

    // Performance & Engine
    #[serde(default = "default_target_fps")]
    pub target_fps: u32,
    #[serde(default = "default_true")]
    pub patch_delta_time: bool,
    #[serde(default = "default_true")]
    pub patch_readbacks: bool,
    #[serde(default = "default_true")]
    pub async_readbacks: bool,
    #[serde(default)]
    pub launch_while_compiling_shaders: bool,
    #[serde(default)]
    pub show_shader_compile_rage_meter: bool,
    #[serde(default = "default_true")]
    pub skip_cinematics: bool,
    #[serde(default = "default_true")]
    pub use_gamemode: bool,
    #[serde(default = "default_vram_budget")]
    pub vram_gc_budget_mb: u64,
    #[serde(default = "default_dmem")]
    pub dmem_mb: u64,

    // Hardware cache
    #[serde(default)]
    pub cached_hardware: CachedHardware,
    #[serde(default)]
    pub last_git_commit: String,
    #[serde(default)]
    pub launcher_version: String,

    // Mods
    #[serde(default)]
    pub disabled_mods: Vec<String>,

    // Graphics
    #[serde(default = "default_render_resolution")]
    pub render_resolution: String, // "native", "720p", "800p", "1440p", "1800p", "4K", "480p"
    #[serde(default)]
    pub fsr_enabled: bool,
    #[serde(default)]
    pub disable_motion_blur: bool,
    #[serde(default)]
    pub disable_dof: bool,
    #[serde(default = "default_preset")]
    pub graphic_preset: String, // "Balanced", "Ultra", "Low", "SteamDeck", "UltraLow", "Custom"

    // Display
    #[serde(default = "default_display_mode")]
    pub display_mode: String, // "Borderless", "Fullscreen", "Windowed"
    #[serde(default = "default_true")]
    pub vsync: bool,

    // Controls
    #[serde(default)]
    pub background_controller_input: bool,
    #[serde(default = "default_true")]
    pub hide_mouse_cursor: bool,
    #[serde(default = "default_true")]
    pub is_motion_controls_enabled: bool,
    #[serde(default = "default_deadzone")]
    pub deadzone_left: u32,
    #[serde(default = "default_deadzone")]
    pub deadzone_right: u32,
    #[serde(default)]
    pub keyboard_bindings: KeyboardBindings,

    // Discord RPC
    #[serde(default = "default_true")]
    pub discord_rpc_enabled: bool,
    #[serde(default)]
    pub discord_client_id: String,
}

fn default_language() -> String { "tr".into() }
fn default_target_fps() -> u32 { 60 }
fn default_true() -> bool { true }
fn default_vram_budget() -> u64 { 6144 }
fn default_dmem() -> u64 { 8192 }
fn default_render_resolution() -> String { "native".into() }
fn default_preset() -> String { "Balanced".into() }
fn default_display_mode() -> String { "Borderless".into() }
fn default_deadzone() -> u32 { 2 }

impl Default for Gow3Config {
    fn default() -> Self {
        Self {
            first_launch_done: true,
            language: "tr".into(),
            game_dir: String::new(),
            target_fps: 60,
            patch_delta_time: true,
            patch_readbacks: true,
            async_readbacks: true,
            launch_while_compiling_shaders: false,
            show_shader_compile_rage_meter: false,
            skip_cinematics: true,
            use_gamemode: true,
            vram_gc_budget_mb: 6144,
            dmem_mb: 8192,
            cached_hardware: CachedHardware::default(),
            last_git_commit: String::new(),
            launcher_version: "v2.0".into(),
            disabled_mods: Vec::new(),
            render_resolution: "native".into(),
            fsr_enabled: false,
            disable_motion_blur: false,
            disable_dof: false,
            graphic_preset: "Balanced".into(),
            display_mode: "Borderless".into(),
            vsync: true,
            background_controller_input: false,
            hide_mouse_cursor: true,
            is_motion_controls_enabled: true,
            deadzone_left: 2,
            deadzone_right: 2,
            keyboard_bindings: KeyboardBindings::recommended(),
            discord_rpc_enabled: true,
            discord_client_id: "1440140183675867156".into(),
        }
    }
}

impl Gow3Config {
    /// Builds GOW3 SDL key map environment string
    pub fn build_gow3_key_map(&self) -> String {
        let b = &self.keyboard_bindings;
        let to_sdl = |k: &str| -> String {
            let k_low = k.trim().to_lowercase();
            match k_low.as_str() {
                "enter" | "return" => "Return".to_string(),
                "space" => "Space".to_string(),
                "escape" | "esc" => "Escape".to_string(),
                "backspace" => "Backspace".to_string(),
                "tab" => "Tab".to_string(),
                "up" => "Up".to_string(),
                "down" => "Down".to_string(),
                "left" => "Left".to_string(),
                "right" => "Right".to_string(),
                s if s.starts_with("kp") && s.len() == 3 && s[2..].chars().all(|c| c.is_ascii_digit()) => {
                    format!("Keypad {}", &s[2..])
                }
                "kp_plus" | "kpplus" => "Keypad +".to_string(),
                "kp_minus" | "kpminus" => "Keypad -".to_string(),
                "kp_multiply" | "kpasterisk" => "Keypad *".to_string(),
                "kp_divide" | "kpslash" => "Keypad /".to_string(),
                "kp_enter" | "kpenter" => "Keypad Enter".to_string(),
                "kp_period" | "kpperiod" => "Keypad .".to_string(),
                "leftbutton" | "mouse1" | "leftclick" => "F13".to_string(),
                "rightbutton" | "mouse2" | "rightclick" => "F14".to_string(),
                "middlebutton" | "mouse3" | "middleclick" => "F15".to_string(),
                "sidebuttonback" | "mouse4" | "side1" => "F16".to_string(),
                "sidebuttonforward" | "mouse5" | "side2" => "F17".to_string(),
                "mousewheelup" | "wheelup" => "F18".to_string(),
                "mousewheeldown" | "wheeldown" => "F19".to_string(),
                "shift" | "lshift" => "Left Shift".to_string(),
                "rshift" => "Right Shift".to_string(),
                "ctrl" | "lctrl" => "Left Ctrl".to_string(),
                "rctrl" => "Right Ctrl".to_string(),
                "alt" | "lalt" => "Left Alt".to_string(),
                "ralt" => "Right Alt".to_string(),
                s if s.len() == 1 => s.to_uppercase(),
                s => s.to_string(),
            }
        };

        format!(
            "triangle={},square={},circle={},cross={},l1={},r1={},l2={},r2={},l3={},r3={},options={},touchpad={},up={},down={},left={},right={}",
            to_sdl(&b.triangle),
            to_sdl(&b.square),
            to_sdl(&b.circle),
            to_sdl(&b.cross),
            to_sdl(&b.l1),
            to_sdl(&b.r1),
            to_sdl(&b.l2),
            to_sdl(&b.r2),
            to_sdl(&b.l3),
            to_sdl(&b.r3),
            to_sdl(&b.options),
            to_sdl(&b.touchpad_center),
            to_sdl(&b.pad_up),
            to_sdl(&b.pad_down),
            to_sdl(&b.pad_left),
            to_sdl(&b.pad_right),
        )
    }

    /// Locate and load the active God of War 3 configuration file
    pub fn locate_and_load(base_dir: &Path) -> (Option<PathBuf>, Self) {
        let candidate_dirs = [
            base_dir.to_path_buf(),
            base_dir.join(".."),
            base_dir.join("gow3-linux"),
            base_dir.join("../gow3-linux"),
        ];

        for dir in &candidate_dirs {
            let json_path = dir.join("launcher_config.json");
            if json_path.is_file() {
                if let Ok(content) = fs::read_to_string(&json_path) {
                    if let Ok(cfg) = serde_json::from_str::<Gow3Config>(&content) {
                        return (Some(dir.clone()), cfg);
                    }
                }
            }
        }

        // Fallback to default if not found
        (None, Self::default())
    }

    /// Save configuration directly to launcher_config.json, mods_config.json, gow3.ini, user configs and run.sh
    pub fn save_sync(&self, target_dir: &Path) -> Result<(), String> {
        // 1. Write launcher_config.json
        let json_path = target_dir.join("launcher_config.json");
        let json_str = serde_json::to_string_pretty(self)
            .map_err(|e| format!("JSON serileştirme hatası: {}", e))?;
        fs::write(&json_path, json_str)
            .map_err(|e| format!("launcher_config.json yazılamadı: {}", e))?;

        // 2. Synchronize mods_config.json with exact format expected by scripts/mods.py
        let mods_cfg_path = target_dir.join("mods_config.json");
        let mods_json = serde_json::json!({
            "disabled": self.disabled_mods,
            "order": []
        });
        if let Ok(mods_text) = serde_json::to_string_pretty(&mods_json) {
            let _ = fs::write(&mods_cfg_path, mods_text);
        }

        // 3. Synchronize gow3.ini
        let ini_path = target_dir.join("gow3.ini");
        let mut ini_content = if ini_path.is_file() {
            fs::read_to_string(&ini_path).unwrap_or_default()
        } else {
            String::new()
        };

        Self::replace_ini_key(&mut ini_content, "render_resolution", &self.render_resolution);
        let (w, h) = self.get_resolution_dimensions();
        Self::replace_ini_key(&mut ini_content, "internal_width", &w.to_string());
        Self::replace_ini_key(&mut ini_content, "internal_height", &h.to_string());
        Self::replace_ini_key(&mut ini_content, "engine_fps", &self.target_fps.to_string());
        Self::replace_ini_key(&mut ini_content, "fps_limit", &self.target_fps.to_string());
        Self::replace_ini_key(&mut ini_content, "upscaler", if self.fsr_enabled { "fsr" } else { "off" });
        Self::replace_ini_key(&mut ini_content, "fsr1", if self.fsr_enabled { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "rcas", if self.fsr_enabled { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "sharpen", if self.fsr_enabled { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "sharpness", if self.fsr_enabled { "0.80" } else { "0.00" });
        Self::replace_ini_key(&mut ini_content, "rcas_strength", "250");
        Self::replace_ini_key(&mut ini_content, "object_motion", if self.disable_motion_blur { "0" } else { "1" });
        Self::replace_ini_key(&mut ini_content, "budget", &self.vram_gc_budget_mb.to_string());
        Self::replace_ini_key(&mut ini_content, "vsync", if self.vsync { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "display_mode", &self.display_mode.to_lowercase());
        Self::replace_ini_key(&mut ini_content, "readbacks", if self.patch_readbacks { "true" } else { "false" });
        Self::replace_ini_key(&mut ini_content, "readbackLinearImages", if self.patch_readbacks { "true" } else { "false" });
        Self::replace_ini_key(&mut ini_content, "deferred_readback", if self.async_readbacks { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "stale_readback", if self.async_readbacks { "1" } else { "0" });
        Self::replace_ini_key(&mut ini_content, "async_shaders", "1");
        Self::replace_ini_key(&mut ini_content, "frames_queued", "1");

        let _ = fs::write(&ini_path, ini_content);

        // 4. Update user/input_config/default.ini
        let input_dir = target_dir.join("user/input_config");
        let _ = fs::create_dir_all(&input_dir);
        let default_ini_path = input_dir.join("default.ini");
        let b = &self.keyboard_bindings;
        let input_ini_content = format!(
            "# God of War III Remastered - Input Configuration\n\
             # Auto-generated by God of War Hub\n\n\
             # Keyboard bindings\n\n\
             triangle = {triangle}\n\
             circle = {circle}\n\
             cross = {cross}\n\
             square = {square}\n\n\
             l1 = {l1}\n\
             r1 = {r1}\n\
             l2 = {l2}\n\
             r2 = {r2}\n\
             l3 = {l3}\n\
             r3 = {r3}\n\n\
             options = {options}\n\
             touchpad_center = {touchpad}\n\n\
             pad_up = {pad_up}\n\
             pad_down = {pad_down}\n\
             pad_left = {pad_left}\n\
             pad_right = {pad_right}\n\n\
             axis_left_x_minus = {ax_lx_min}\n\
             axis_left_x_plus = {ax_lx_plus}\n\
             axis_left_y_minus = {ax_ly_min}\n\
             axis_left_y_plus = {ax_ly_plus}\n\n\
             axis_right_x_minus = {ax_rx_min}\n\
             axis_right_x_plus = {ax_rx_plus}\n\
             axis_right_y_minus = {ax_ry_min}\n\
             axis_right_y_plus = {ax_ry_plus}\n\n\
             # Controller bindings\n\n\
             triangle = triangle\n\
             cross = cross\n\
             square = square\n\
             circle = circle\n\n\
             l1 = l1\n\
             l2 = l2\n\
             l3 = l3\n\
             r1 = r1\n\
             r2 = r2\n\
             r3 = r3\n\n\
             options = options\n\
             touchpad_center = back\n\n\
             pad_up = pad_up\n\
             pad_down = pad_down\n\
             pad_left = pad_left\n\
             pad_right = pad_right\n\n\
             axis_left_x = axis_left_x\n\
             axis_left_y = axis_left_y\n\
             axis_right_x = axis_right_x\n\
             axis_right_y = axis_right_y\n\n\
             analog_deadzone = leftjoystick, {deadzone_l}, 127\n\
             analog_deadzone = rightjoystick, {deadzone_r}, 127\n\n\
             override_controller_color = false, 0, 0, 255\n",
            triangle = b.triangle,
            circle = b.circle,
            cross = b.cross,
            square = b.square,
            l1 = b.l1,
            r1 = b.r1,
            l2 = b.l2,
            r2 = b.r2,
            l3 = b.l3,
            r3 = b.r3,
            options = b.options,
            touchpad = b.touchpad_center,
            pad_up = b.pad_up,
            pad_down = b.pad_down,
            pad_left = b.pad_left,
            pad_right = b.pad_right,
            ax_lx_min = b.axis_left_x_minus,
            ax_lx_plus = b.axis_left_x_plus,
            ax_ly_min = b.axis_left_y_minus,
            ax_ly_plus = b.axis_left_y_plus,
            ax_rx_min = b.axis_right_x_minus,
            ax_rx_plus = b.axis_right_x_plus,
            ax_ry_min = b.axis_right_y_minus,
            ax_ry_plus = b.axis_right_y_plus,
            deadzone_l = self.deadzone_left,
            deadzone_r = self.deadzone_right,
        );
        let _ = fs::write(&default_ini_path, input_ini_content);

        // 5. Update XML delta-time patches for target FPS
        if self.patch_delta_time && self.target_fps > 0 {
            let dt = 1.0f32 / (self.target_fps as f32);
            let bytes = dt.to_le_bytes();
            let hex_val = format!("{:02x}{:02x}{:02x}{:02x}", bytes[0], bytes[1], bytes[2], bytes[3]);

            let patch_candidates = [
                target_dir.join(".runtime/patches/God_of_War_III_Remastered.xml"),
                target_dir.join("patches/God_of_War_III_Remastered.xml"),
                target_dir.join("CUSA01715-patch/patches/patch.xml"),
                target_dir.join("patches/CUSA01715.xml"),
                target_dir.join("patches/CUSA01623.xml"),
            ];

            for p_file in &patch_candidates {
                if p_file.is_file() {
                    if let Ok(c) = fs::read_to_string(p_file) {
                        let mut new_lines = Vec::new();
                        for line in c.lines() {
                            let low = line.to_lowercase();
                            if (line.contains("Delta-Time") || line.contains("FPS")) && low.contains("value=\"") {
                                if let Some(start) = low.find("value=\"") {
                                    let prefix = &line[..start + 7];
                                    if let Some(end) = line[start + 7..].find('\"') {
                                        let suffix = &line[start + 7 + end..];
                                        new_lines.push(format!("{}{}{}", prefix, hex_val, suffix));
                                        continue;
                                    }
                                }
                            }
                            new_lines.push(line.to_string());
                        }
                        let _ = fs::write(p_file, new_lines.join("\n"));
                    }
                }
            }
        }

        // 6. Update run.sh if present
        let run_sh = target_dir.join("run.sh");
        if run_sh.is_file() {
            if let Ok(mut sh_content) = fs::read_to_string(&run_sh) {
                Self::replace_or_insert_env(&mut sh_content, "GOW3_RENDER_RES", &self.render_resolution);
                Self::replace_or_insert_env(&mut sh_content, "GOW3_INTERNAL_WIDTH", &w.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_INTERNAL_HEIGHT", &h.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_UPSCALER", if self.fsr_enabled { "fsr" } else { "none" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_FSR1", if self.fsr_enabled { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_RCAS", if self.fsr_enabled { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_OBJECT_MOTION", if self.disable_motion_blur { "0" } else { "1" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_GC_BUDGET_MB", &self.vram_gc_budget_mb.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_DMEM_POOL_MB", &self.dmem_mb.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_DEFAULT_ENGINE_FPS", &self.target_fps.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_FPS_LIMIT", &self.target_fps.to_string());
                Self::replace_or_insert_env(&mut sh_content, "GOW3_FORCE_READBACK", if self.patch_readbacks { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_READBACKS", if self.patch_readbacks { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_DEFERRED_READBACK", if self.async_readbacks { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_STALE_READBACK", if self.async_readbacks { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_FULLSCREEN", if self.display_mode != "Windowed" { "1" } else { "0" });
                Self::replace_or_insert_env(&mut sh_content, "GOW3_HIDE_CURSOR", if self.hide_mouse_cursor { "1" } else { "0" });
                let key_map = self.build_gow3_key_map();
                Self::replace_or_insert_env(&mut sh_content, "GOW3_KEY_MAP", &key_map);
                let _ = fs::write(&run_sh, sh_content);
            }
        }

        crate::log_info!("GOW3 yapılandırması senkronize edildi (target_fps: {}, res: {}, mods: {})", self.target_fps, self.render_resolution, self.disabled_mods.len());
        Ok(())
    }

    pub fn get_resolution_dimensions(&self) -> (u32, u32) {
        match self.render_resolution.as_str() {
            "480p" => (854, 480),
            "720p" => (1280, 720),
            "800p" => (1280, 800),
            "1080p" | "native" => (1920, 1080),
            "1440p" => (2560, 1440),
            "1800p" => (3200, 1800),
            "4K" => (3840, 2160),
            _ => (1920, 1080),
        }
    }

    pub fn apply_preset(&mut self, preset_name: &str) {
        self.graphic_preset = preset_name.to_string();
        match preset_name {
            "Balanced" => {
                self.render_resolution = "native".into();
                self.fsr_enabled = false;
                self.target_fps = 60;
                self.disable_motion_blur = false;
                self.disable_dof = false;
                self.vram_gc_budget_mb = 6144;
            }
            "Ultra" => {
                self.render_resolution = "1440p".into();
                self.fsr_enabled = true;
                self.target_fps = 144;
                self.disable_motion_blur = false;
                self.disable_dof = false;
                self.vram_gc_budget_mb = 8192;
            }
            "Low" => {
                self.render_resolution = "720p".into();
                self.fsr_enabled = true;
                self.target_fps = 60;
                self.disable_motion_blur = true;
                self.disable_dof = true;
                self.vram_gc_budget_mb = 4096;
            }
            "SteamDeck" => {
                self.render_resolution = "800p".into();
                self.fsr_enabled = true;
                self.target_fps = 60;
                self.disable_motion_blur = true;
                self.disable_dof = true;
                self.vram_gc_budget_mb = 4096;
            }
            "UltraLow" => {
                self.render_resolution = "480p".into();
                self.fsr_enabled = true;
                self.target_fps = 30;
                self.disable_motion_blur = true;
                self.disable_dof = true;
                self.vram_gc_budget_mb = 3072;
            }
            _ => {}
        }
    }

    fn replace_ini_key(content: &mut String, key: &str, val: &str) {
        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        for line in lines.iter_mut() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') || trimmed.starts_with('[') {
                continue;
            }
            if let Some((k, _)) = trimmed.split_once('=') {
                if k.trim() == key {
                    *line = format!("{}={}", key, val);
                    *content = lines.join("\n");
                    if !content.ends_with('\n') {
                        content.push('\n');
                    }
                    return;
                }
            }
        }
        if !content.is_empty() && !content.ends_with('\n') {
            content.push('\n');
        }
        content.push_str(&format!("{}={}\n", key, val));
    }

    fn replace_or_insert_env(content: &mut String, var_name: &str, value: &str) {
        let prefix_export = format!("export {}=", var_name);
        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        for line in lines.iter_mut() {
            let trimmed = line.trim_start();
            if trimmed.starts_with('#') {
                continue;
            }
            if trimmed.starts_with(&prefix_export) {
                let indent = &line[..line.len() - trimmed.len()];
                *line = format!("{}export {}=\"{}\"", indent, var_name, value);
                *content = lines.join("\n");
                if !content.ends_with('\n') {
                    content.push('\n');
                }
                return;
            }
        }

        let insertion = format!("export {}=\"{}\"\n", var_name, value);
        if let Some(idx) = content.find("exec ") {
            content.insert_str(idx, &insertion);
        } else {
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(&insertion);
        }
    }
}

#[cfg(test)]
mod tests {


    use super::*;

    #[test]
    fn test_gow3_config_locate_and_load() {
        let current_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let (dir_opt, cfg) = Gow3Config::locate_and_load(&current_dir);
        assert!(dir_opt.is_some(), "Should find GOW3 external directory");
        assert_eq!(cfg.language, "tr");
        assert!(cfg.target_fps >= 30 && cfg.target_fps <= 240);
    }

    #[test]
    fn test_ini_key_replacement() {
        let mut sample_ini = "[Render]\nrender_resolution=720p\nvsync=0\nfps_limit=30\n".to_string();
        Gow3Config::replace_ini_key(&mut sample_ini, "render_resolution", "1440p");
        Gow3Config::replace_ini_key(&mut sample_ini, "vsync", "1");
        assert!(sample_ini.contains("render_resolution=1440p"));
        assert!(sample_ini.contains("vsync=1"));
    }
}
