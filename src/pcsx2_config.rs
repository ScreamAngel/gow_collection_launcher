use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pcsx2Config {
    /// Internal resolution multiplier: 1=Native (~480p), 2=720p, 3=1080p, 4=1440p, 5=3K, 6=4K, 8=5K
    pub upscale_multiplier: u32,
    /// Renderer: -1=Auto, 14=Vulkan, 13=OpenGL, 11=D3D11, 12=D3D12, 15=Software
    pub renderer: i32,
    /// Aspect Ratio: "16:9", "4:3", "Auto 4:3/16:9"
    pub aspect_ratio: String,
    /// Anisotropic filtering: 0 (Off), 2, 4, 8, 16
    pub max_anisotropy: u32,
    /// Fast Approximate Anti-Aliasing (FXAA)
    pub fxaa: bool,
    /// Accurate Blending Unit: 0=Minimum, 1=Basic, 2=Medium, 3=High, 4=Ultra
    pub accurate_blending_unit: u32,
    /// V-Sync Enable
    pub vsync: bool,
    /// Enable Widescreen Patches
    pub widescreen_patches: bool,
    /// Texture Replacement (HD Textures)
    pub load_texture_replacements: bool,
    /// Precache Texture Replacements into RAM
    pub precache_texture_replacements: bool,
    /// Dump Replaceable Textures to disk
    pub dump_replaceable_textures: bool,
    /// RetroAchievements Enabled
    pub achievements_enabled: bool,
    /// Textures root directory (empty means default ~/.config/PCSX2/textures)
    pub textures_dir: String,
}

impl Default for Pcsx2Config {
    fn default() -> Self {
        Self {
            upscale_multiplier: 3, // 1080p Full HD by default
            renderer: 14,          // Vulkan recommended
            aspect_ratio: "16:9".to_string(),
            max_anisotropy: 16,
            fxaa: true,
            accurate_blending_unit: 2, // Medium
            vsync: false,
            widescreen_patches: true,
            load_texture_replacements: true,
            precache_texture_replacements: false,
            dump_replaceable_textures: false,
            achievements_enabled: true,
            textures_dir: String::new(),
        }
    }
}

impl Pcsx2Config {
    /// Resolves the default PCSX2 configuration directory on Linux
    pub fn locate_pcsx2_dir() -> Option<PathBuf> {
        let home = std::env::var("HOME").ok()?;
        let standard_path = PathBuf::from(&home).join(".config/PCSX2");
        if standard_path.is_dir() {
            return Some(standard_path);
        }

        let flatpak_path = PathBuf::from(&home).join(".var/app/net.pcsx2.PCSX2/config/PCSX2");
        if flatpak_path.is_dir() {
            return Some(flatpak_path);
        }

        Some(standard_path)
    }

    pub fn get_serial_for_game(game_id: &str) -> Option<&'static str> {
        match game_id {
            "gow1" => Some("SCUS-97399"),
            "gow2" => Some("SCUS-97481"),
            _ => None,
        }
    }

    /// Locates and loads PCSX2 config, merging global PCSX2.ini with game-specific overrides
    pub fn locate_and_load(game_id: &str) -> (Option<PathBuf>, Self) {
        let pcsx2_dir = Self::locate_pcsx2_dir();
        let mut cfg = Self::default();

        let Some(dir) = pcsx2_dir else {
            return (None, cfg);
        };

        let ini_path = dir.join("inis/PCSX2.ini");
        if ini_path.is_file() {
            if let Ok(content) = fs::read_to_string(&ini_path) {
                cfg.parse_ini_content(&content);
            }
        }

        // Check for game-specific override in gamesettings/
        if let Some(serial) = Self::get_serial_for_game(game_id) {
            let gs_dir = dir.join("gamesettings");
            if gs_dir.is_dir() {
                if let Ok(entries) = fs::read_dir(&gs_dir) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().to_string();
                        if name.starts_with(serial) && name.ends_with(".ini") {
                            if let Ok(content) = fs::read_to_string(entry.path()) {
                                cfg.parse_ini_content(&content);
                            }
                            break;
                        }
                    }
                }
            }
        }

        (Some(dir), cfg)
    }

    pub fn parse_ini_content(&mut self, content: &str) {
        let mut current_section = "";
        for line in content.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                current_section = &trimmed[1..trimmed.len() - 1];
                continue;
            }

            if let Some((key, val)) = trimmed.split_once('=') {
                let key = key.trim();
                let val = val.trim();

                match (current_section, key) {
                    ("EmuCore/GS", "upscale_multiplier") => {
                        if let Ok(v) = val.parse::<u32>() {
                            self.upscale_multiplier = v;
                        }
                    }
                    ("EmuCore/GS", "Renderer") => {
                        if let Ok(v) = val.parse::<i32>() {
                            self.renderer = v;
                        }
                    }
                    ("EmuCore/GS", "AspectRatio") => {
                        self.aspect_ratio = val.to_string();
                    }
                    ("EmuCore/GS", "MaxAnisotropy") => {
                        if let Ok(v) = val.parse::<u32>() {
                            self.max_anisotropy = v;
                        }
                    }
                    ("EmuCore/GS", "fxaa") => {
                        self.fxaa = val == "true" || val == "1";
                    }
                    ("EmuCore/GS", "accurate_blending_unit") => {
                        if let Ok(v) = val.parse::<u32>() {
                            self.accurate_blending_unit = v;
                        }
                    }
                    ("EmuCore/GS", "VsyncEnable") => {
                        self.vsync = val == "true" || val == "1";
                    }
                    ("EmuCore", "EnableWideScreenPatches") => {
                        self.widescreen_patches = val == "true" || val == "1";
                    }
                    ("EmuCore/GS", "LoadTextureReplacements") => {
                        self.load_texture_replacements = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore/GS", "PrecacheTextureReplacements") => {
                        self.precache_texture_replacements = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore/GS", "DumpReplaceableTextures") => {
                        self.dump_replaceable_textures = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("Achievements", "Enabled") => {
                        self.achievements_enabled = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("Folders", "Textures") => {
                        if !val.is_empty() {
                            self.textures_dir = val.to_string();
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Resolves the root textures directory for PCSX2
    pub fn get_textures_root(&self) -> PathBuf {
        if !self.textures_dir.is_empty() {
            let p = PathBuf::from(&self.textures_dir);
            if p.is_absolute() {
                return p;
            }
            if let Some(dir) = Self::locate_pcsx2_dir() {
                return dir.join(p);
            }
        }
        if let Some(dir) = Self::locate_pcsx2_dir() {
            dir.join("textures")
        } else {
            PathBuf::from("textures")
        }
    }

    /// Resolves the game-specific replacement textures folder (e.g. ~/.config/PCSX2/textures/SCUS-97399/replacements)
    pub fn get_game_textures_dir(&self, game_id: &str) -> PathBuf {
        let root = self.get_textures_root();
        if let Some(serial) = Self::get_serial_for_game(game_id) {
            root.join(serial).join("replacements")
        } else {
            root
        }
    }

    /// Counts installed texture replacement files (.png, .dds, .jpg)
    pub fn count_replacement_textures(&self, game_id: &str) -> usize {
        let dir = self.get_game_textures_dir(game_id);
        if !dir.is_dir() {
            return 0;
        }
        let mut count = 0;
        let mut stack = vec![dir];
        while let Some(current) = stack.pop() {
            if let Ok(entries) = fs::read_dir(current) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() {
                        stack.push(p);
                    } else if p.is_file() {
                        if let Some(ext) = p.extension() {
                            let ext_str = ext.to_string_lossy().to_lowercase();
                            if ext_str == "png" || ext_str == "dds" || ext_str == "jpg" {
                                count += 1;
                            }
                        }
                    }
                }
            }
        }
        count
    }

    /// Opens the game replacements directory in system file manager (creates if missing)
    pub fn open_replacements_dir(&self, game_id: &str) {
        let dir = self.get_game_textures_dir(game_id);
        let _ = fs::create_dir_all(&dir);
        let _ = std::process::Command::new("xdg-open").arg(&dir).spawn();
    }

    /// Saves settings with 2-way persistence into PCSX2.ini and gamesettings/<Serial>.ini
    pub fn save_sync(&self, game_id: &str) -> Result<(), String> {
        let dir = Self::locate_pcsx2_dir().ok_or_else(|| "PCSX2 dizini bulunamadı.".to_string())?;

        // 1. Update main inis/PCSX2.ini
        let inis_dir = dir.join("inis");
        let _ = fs::create_dir_all(&inis_dir);
        let ini_path = inis_dir.join("PCSX2.ini");

        let mut content = if ini_path.is_file() {
            fs::read_to_string(&ini_path).unwrap_or_default()
        } else {
            String::new()
        };

        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "upscale_multiplier",
            &self.upscale_multiplier.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "Renderer",
            &self.renderer.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "AspectRatio",
            &self.aspect_ratio,
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "MaxAnisotropy",
            &self.max_anisotropy.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "fxaa",
            if self.fxaa { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "accurate_blending_unit",
            &self.accurate_blending_unit.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "VsyncEnable",
            if self.vsync { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore",
            "EnableWideScreenPatches",
            if self.widescreen_patches { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "LoadTextureReplacements",
            if self.load_texture_replacements { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "LoadTextureReplacementsAsync",
            if self.load_texture_replacements { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "PrecacheTextureReplacements",
            if self.precache_texture_replacements { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "DumpReplaceableTextures",
            if self.dump_replaceable_textures { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "Achievements",
            "Enabled",
            if self.achievements_enabled { "true" } else { "false" },
        );
        if !self.textures_dir.is_empty() {
            Self::replace_or_insert_section_key(
                &mut content,
                "Folders",
                "Textures",
                &self.textures_dir,
            );
        }

        fs::write(&ini_path, &content).map_err(|e| format!("PCSX2.ini yazılamadı: {}", e))?;

        // 2. Also write/update game-specific INI in gamesettings/
        if let Some(serial) = Self::get_serial_for_game(game_id) {
            let gs_dir = dir.join("gamesettings");
            let _ = fs::create_dir_all(&gs_dir);

            // Find existing matching file or create default <serial>.ini
            let mut target_gs_file = gs_dir.join(format!("{}.ini", serial));
            if let Ok(entries) = fs::read_dir(&gs_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.starts_with(serial) && name.ends_with(".ini") {
                        target_gs_file = entry.path();
                        break;
                    }
                }
            }

            let mut gs_content = if target_gs_file.is_file() {
                fs::read_to_string(&target_gs_file).unwrap_or_default()
            } else {
                format!("[EmuCore/GS]\n")
            };

            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "upscale_multiplier",
                &self.upscale_multiplier.to_string(),
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "Renderer",
                &self.renderer.to_string(),
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "AspectRatio",
                &self.aspect_ratio,
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "MaxAnisotropy",
                &self.max_anisotropy.to_string(),
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "fxaa",
                if self.fxaa { "true" } else { "false" },
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "accurate_blending_unit",
                &self.accurate_blending_unit.to_string(),
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "LoadTextureReplacements",
                if self.load_texture_replacements { "true" } else { "false" },
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "PrecacheTextureReplacements",
                if self.precache_texture_replacements { "true" } else { "false" },
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "EmuCore/GS",
                "DumpReplaceableTextures",
                if self.dump_replaceable_textures { "true" } else { "false" },
            );
            Self::replace_or_insert_section_key(
                &mut gs_content,
                "Achievements",
                "Enabled",
                if self.achievements_enabled { "true" } else { "false" },
            );

            let _ = fs::write(&target_gs_file, gs_content);
        }

        crate::log_info!("PCSX2 yapılandırması başarıyla kaydedildi (Game ID: {})", game_id);
        Ok(())
    }

    /// Replaces or inserts a key=value inside a specific INI section
    pub fn replace_or_insert_section_key(content: &mut String, section: &str, key: &str, val: &str) {
        let section_header = format!("[{}]", section);
        let sec_idx = content.find(&section_header);

        if let Some(s_pos) = sec_idx {
            let body_start = s_pos + section_header.len();
            let next_sec_rel = content[body_start..].find("\n[");
            let body_end = match next_sec_rel {
                Some(rel) => body_start + rel + 1,
                None => content.len(),
            };

            let section_body = &content[body_start..body_end];
            let key_pattern = format!("{} = ", key);
            let key_pattern_tight = format!("{}=", key);

            let key_pos = section_body
                .find(&key_pattern)
                .or_else(|| section_body.find(&key_pattern_tight));

            if let Some(k_rel) = key_pos {
                let abs_k = body_start + k_rel;
                let line_end_rel = content[abs_k..].find('\n').unwrap_or(content.len() - abs_k);
                let abs_line_end = abs_k + line_end_rel;

                let prefix = &content[..abs_k];
                let suffix = &content[abs_line_end..];
                *content = format!("{}{} = {}{}", prefix, key, val, suffix);
            } else {
                // Key not found in section, insert at the end of section body
                let prefix = &content[..body_end];
                let suffix = &content[body_end..];
                if prefix.ends_with('\n') {
                    *content = format!("{}{} = {}\n{}", prefix, key, val, suffix);
                } else {
                    *content = format!("{}\n{} = {}\n{}", prefix, key, val, suffix);
                }
            }
        } else {
            // Section doesn't exist, append it
            if !content.is_empty() && !content.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(&format!("[{}]\n{} = {}\n", section, key, val));
        }
    }

    #[allow(dead_code)]
    pub fn renderer_label(&self) -> &'static str {
        match self.renderer {
            14 => "Vulkan (Önerilen)",
            13 => "OpenGL",
            11 => "Direct3D 11",
            12 => "Direct3D 12",
            15 => "Yazılımsal (Software)",
            _ => "Otomatik (Auto)",
        }
    }

    #[allow(dead_code)]
    pub fn resolution_label(&self) -> &'static str {
        match self.upscale_multiplier {
            1 => "1x Native (~480p PS2)",
            2 => "2x (720p HD)",
            3 => "3x (1080p Full HD)",
            4 => "4x (1440p 2K)",
            5 => "5x (1800p 3K)",
            6 => "6x (2160p 4K UHD)",
            8 => "8x (2880p 5K)",
            _ => "Özel Çözünürlük",
        }
    }

    #[allow(dead_code)]
    pub fn blending_label(&self) -> &'static str {
        match self.accurate_blending_unit {
            0 => "Minimum (En Yüksek Hız)",
            1 => "Temel (Basic)",
            2 => "Orta (Medium - Dengeli)",
            3 => "Yüksek (High)",
            4 => "Ultra / Maksimum",
            _ => "Dengeli",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pcsx2_config_parse_and_replace() {
        let mut sample = r#"
[EmuCore]
EnableWideScreenPatches = false

[Achievements]
Enabled = false

[EmuCore/GS]
upscale_multiplier = 2
Renderer = 13
AspectRatio = 4:3
"#
        .to_string();

        let mut cfg = Pcsx2Config::default();
        cfg.parse_ini_content(&sample);
        assert_eq!(cfg.upscale_multiplier, 2);
        assert_eq!(cfg.renderer, 13);
        assert_eq!(cfg.aspect_ratio, "4:3");
        assert_eq!(cfg.widescreen_patches, false);
        assert_eq!(cfg.achievements_enabled, false);

        Pcsx2Config::replace_or_insert_section_key(
            &mut sample,
            "EmuCore/GS",
            "upscale_multiplier",
            "6",
        );
        Pcsx2Config::replace_or_insert_section_key(&mut sample, "EmuCore/GS", "Renderer", "14");
        Pcsx2Config::replace_or_insert_section_key(
            &mut sample,
            "EmuCore",
            "EnableWideScreenPatches",
            "true",
        );
        Pcsx2Config::replace_or_insert_section_key(
            &mut sample,
            "Achievements",
            "Enabled",
            "true",
        );

        let mut updated = Pcsx2Config::default();
        updated.parse_ini_content(&sample);
        assert_eq!(updated.upscale_multiplier, 6);
        assert_eq!(updated.renderer, 14);
        assert_eq!(updated.widescreen_patches, true);
        assert_eq!(updated.achievements_enabled, true);
    }
}
