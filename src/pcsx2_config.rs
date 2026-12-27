use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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
    /// Memory Cards directory (empty means default ~/.config/PCSX2/memcards)
    pub memcards_dir: String,
    /// Memory Card Slot 1 Enabled
    pub slot1_enable: bool,
    /// Memory Card Slot 1 Filename (relative to memcards/ or absolute path)
    pub slot1_filename: String,
    /// Memory Card Slot 2 Enabled
    pub slot2_enable: bool,
    /// Memory Card Slot 2 Filename (relative to memcards/ or absolute path)
    pub slot2_filename: String,
    /// Extra Core & GS settings exposed in Game Hub
    pub enable_patches: bool,
    pub enable_cheats: bool,
    pub enable_game_fixes: bool,
    pub mtvu: bool,
    pub deinterlace_mode: i32,
    pub linear_present_mode: i32,
    pub spu_volume: i32,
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
            memcards_dir: String::new(),
            slot1_enable: true,
            slot1_filename: "Mcd001.ps2".to_string(),
            slot2_enable: true,
            slot2_filename: "Mcd002.ps2".to_string(),
            enable_patches: true,
            enable_cheats: false,
            enable_game_fixes: true,
            mtvu: true,
            deinterlace_mode: 0, // Automatic
            linear_present_mode: 1,
            spu_volume: 100,
        }
    }
}

impl Pcsx2Config {
    /// Resolves the default PCSX2 configuration directory across Linux & Windows
    pub fn locate_pcsx2_dir() -> Option<PathBuf> {
        crate::platform::locate_pcsx2_config_dir()
    }

    pub fn get_serial_for_game(game_id: &str) -> Option<&'static str> {
        match game_id {
            "gow1" => Some("SCUS-97399"),
            "gow2" => Some("SCUS-97481"),
            _ => None,
        }
    }

    pub fn get_all_serials_for_game(game_id: &str) -> &'static [&'static str] {
        match game_id {
            "gow1" => &["SCUS-97399", "SCUS-97465", "SCES-53133", "SCES-53134", "SCES-53135", "SCPS-15091"],
            "gow2" => &["SCUS-97481", "SCUS-97482", "SCES-54203", "SCES-54204", "SCES-54205", "SCPS-15121"],
            _ => &[],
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

        // Check for game-specific override in gamesettings/ across all regional serials
        let serials = Self::get_all_serials_for_game(game_id);
        let gs_dir = dir.join("gamesettings");
        if gs_dir.is_dir() && !serials.is_empty() {
            if let Ok(entries) = fs::read_dir(&gs_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if serials.iter().any(|s| name.starts_with(s)) && name.ends_with(".ini") {
                        if let Ok(content) = fs::read_to_string(entry.path()) {
                            cfg.parse_ini_content(&content);
                        }
                        break;
                    }
                }
            }
        }

        (Some(dir), cfg)
    }

    pub fn parse_ini_content(&mut self, content: &str) {
        let mut current_section = "";
        for line in content.lines() {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
                continue;
            }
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
                        } else if let Ok(f) = val.parse::<f32>() {
                            self.upscale_multiplier = f.round().clamp(1.0, 8.0) as u32;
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
                    ("Folders", "MemoryCards") => {
                        if !val.is_empty() {
                            self.memcards_dir = val.to_string();
                        }
                    }
                    ("MemoryCards", "Slot1_Enable") => {
                        self.slot1_enable = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("MemoryCards", "Slot1_Filename") => {
                        if !val.is_empty() {
                            self.slot1_filename = val.to_string();
                        }
                    }
                    ("MemoryCards", "Slot2_Enable") => {
                        self.slot2_enable = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("MemoryCards", "Slot2_Filename") => {
                        if !val.is_empty() {
                            self.slot2_filename = val.to_string();
                        }
                    }
                    ("EmuCore", "EnablePatches") => {
                        self.enable_patches = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore", "EnableCheats") => {
                        self.enable_cheats = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore", "EnableGameFixes") => {
                        self.enable_game_fixes = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore/Speedhacks", "vuThread") => {
                        self.mtvu = val.eq_ignore_ascii_case("true") || val == "1";
                    }
                    ("EmuCore/GS", "deinterlace_mode") => {
                        if let Ok(v) = val.parse::<i32>() {
                            self.deinterlace_mode = v;
                        }
                    }
                    ("EmuCore/GS", "linear_present_mode") => {
                        if let Ok(v) = val.parse::<i32>() {
                            self.linear_present_mode = v;
                        }
                    }
                    ("SPU2/Output", "OutputVolume") | ("SPU2/Mixing", "FinalVolume") => {
                        if let Ok(v) = val.parse::<i32>() {
                            self.spu_volume = v.clamp(0, 200);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// Resolves PCSX2 MemoryCards directory (`~/.config/PCSX2/memcards` or configured override)
    pub fn get_memcards_dir(&self) -> PathBuf {
        if !self.memcards_dir.is_empty() {
            let p = PathBuf::from(&self.memcards_dir);
            if p.is_absolute() {
                return p;
            }
            if let Some(dir) = Self::locate_pcsx2_dir() {
                return dir.join(p);
            }
        }
        if let Some(dir) = Self::locate_pcsx2_dir() {
            dir.join("memcards")
        } else if let Some(cfg_dir) = crate::platform::locate_pcsx2_config_dir() {
            cfg_dir.join("memcards")
        } else {
            PathBuf::from("memcards")
        }
    }

    /// Lists all `.ps2` memory card files inside PCSX2's memcards folder
    pub fn list_memory_cards(&self) -> Vec<String> {
        let dir = self.get_memcards_dir();
        let mut cards = Vec::new();
        if dir.is_dir() {
            if let Ok(entries) = fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_file()
                        && p.extension()
                            .map_or(false, |e| e.to_string_lossy().eq_ignore_ascii_case("ps2"))
                    {
                        cards.push(entry.file_name().to_string_lossy().to_string());
                    }
                }
            }
        }
        cards.sort_by_key(|s| s.to_lowercase());
        cards
    }

    /// Creates a blank PS2 8MB Memory Card image (8,650,752 bytes with ECC) in memcards_dir
    /// so PCSX2 recognizes and mounts it immediately.
    pub fn create_blank_memory_card(&self, filename: &str) -> Result<PathBuf, String> {
        let clean = Path::new(filename)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("McdCustom.ps2");
        let final_name = if clean.to_lowercase().ends_with(".ps2") {
            clean.to_string()
        } else {
            format!("{}.ps2", clean)
        };
        let dir = self.get_memcards_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Memcard klasörü oluşturulamadı: {}", e))?;
        let dest = dir.join(&final_name);
        if dest.exists() {
            return Err(format!("'{}' zaten mevcut!", final_name));
        }
        // Standard unformatted 8MB PS2 memory card size (8192 KB + 256 KB ECC spare = 8,650,752 bytes)
        // filled with 0xFF (erased flash pattern; PCSX2 auto-formats erased cards or mounts seamlessly).
        let buf = vec![0xFFu8; 8 * 1024 * 1024 + 256 * 1024];
        fs::write(&dest, buf).map_err(|e| format!("Memory Card oluşturulamadı: {}", e))?;
        Ok(dest)
    }

    /// Copies an external `.ps2` card into PCSX2's memcards directory and returns its filename.
    pub fn import_memory_card(&self, src_path: &std::path::Path) -> Result<String, String> {
        if !src_path.is_file() {
            return Err("Geçerli bir Memory Card (.ps2) dosyası seçilmedi.".into());
        }
        let fname = src_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| "Geçersiz dosya adı.".to_string())?
            .to_string();
        let dir = self.get_memcards_dir();
        fs::create_dir_all(&dir).map_err(|e| format!("Memcard klasörü oluşturulamadı: {}", e))?;
        let dest = dir.join(&fname);
        let same_file = match (fs::canonicalize(src_path), fs::canonicalize(&dest)) {
            (Ok(a), Ok(b)) => a == b,
            _ => dest.exists() && src_path == dest,
        };
        if !same_file {
            fs::copy(src_path, &dest).map_err(|e| format!("Memory Card kopyalanamadı: {}", e))?;
        }
        Ok(fname)
    }

    /// Opens the MemoryCards directory in native file manager.
    pub fn open_memcards_dir(&self) {
        let dir = self.get_memcards_dir();
        let _ = fs::create_dir_all(&dir);
        let _ = crate::platform::open_path_in_file_manager(&dir);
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
        let _ = crate::platform::open_path_in_file_manager(&dir);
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
        if !self.memcards_dir.is_empty() {
            Self::replace_or_insert_section_key(
                &mut content,
                "Folders",
                "MemoryCards",
                &self.memcards_dir,
            );
        }
        Self::replace_or_insert_section_key(
            &mut content,
            "MemoryCards",
            "Slot1_Enable",
            if self.slot1_enable { "true" } else { "false" },
        );
        if !self.slot1_filename.is_empty() {
            Self::replace_or_insert_section_key(
                &mut content,
                "MemoryCards",
                "Slot1_Filename",
                &self.slot1_filename,
            );
        }
        Self::replace_or_insert_section_key(
            &mut content,
            "MemoryCards",
            "Slot2_Enable",
            if self.slot2_enable { "true" } else { "false" },
        );
        if !self.slot2_filename.is_empty() {
            Self::replace_or_insert_section_key(
                &mut content,
                "MemoryCards",
                "Slot2_Filename",
                &self.slot2_filename,
            );
        }
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore",
            "EnablePatches",
            if self.enable_patches { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore",
            "EnableCheats",
            if self.enable_cheats { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore",
            "EnableGameFixes",
            if self.enable_game_fixes { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/Speedhacks",
            "vuThread",
            if self.mtvu { "true" } else { "false" },
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "deinterlace_mode",
            &self.deinterlace_mode.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "EmuCore/GS",
            "linear_present_mode",
            &self.linear_present_mode.to_string(),
        );
        Self::replace_or_insert_section_key(
            &mut content,
            "SPU2/Output",
            "OutputVolume",
            &self.spu_volume.to_string(),
        );

        fs::write(&ini_path, &content).map_err(|e| format!("PCSX2.ini yazılamadı: {}", e))?;

        // 2. Also update any existing game-specific INIs in gamesettings/ across matching serials
        let serials = Self::get_all_serials_for_game(game_id);
        let gs_dir = dir.join("gamesettings");
        let mut target_gs_files: Vec<PathBuf> = Vec::new();
        if gs_dir.is_dir() && !serials.is_empty() {
            if let Ok(entries) = fs::read_dir(&gs_dir) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if serials.iter().any(|s| name.starts_with(s)) && name.ends_with(".ini") {
                        target_gs_files.push(entry.path());
                    }
                }
            }
        }

        for target_gs_file in target_gs_files {
            let mut gs_content = fs::read_to_string(&target_gs_file).unwrap_or_else(|_| "[EmuCore/GS]\n".to_string());

            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "upscale_multiplier", &self.upscale_multiplier.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "Renderer", &self.renderer.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "AspectRatio", &self.aspect_ratio);
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "MaxAnisotropy", &self.max_anisotropy.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "fxaa", if self.fxaa { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "accurate_blending_unit", &self.accurate_blending_unit.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "VsyncEnable", if self.vsync { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore", "EnableWideScreenPatches", if self.widescreen_patches { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "LoadTextureReplacements", if self.load_texture_replacements { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "PrecacheTextureReplacements", if self.precache_texture_replacements { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "DumpReplaceableTextures", if self.dump_replaceable_textures { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore", "EnablePatches", if self.enable_patches { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore", "EnableCheats", if self.enable_cheats { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore", "EnableGameFixes", if self.enable_game_fixes { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/Speedhacks", "vuThread", if self.mtvu { "true" } else { "false" });
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "deinterlace_mode", &self.deinterlace_mode.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "EmuCore/GS", "linear_present_mode", &self.linear_present_mode.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "SPU2/Output", "OutputVolume", &self.spu_volume.to_string());
            Self::replace_or_insert_section_key(&mut gs_content, "Achievements", "Enabled", if self.achievements_enabled { "true" } else { "false" });

            let _ = fs::write(&target_gs_file, gs_content);
        }

        crate::log_info!("PCSX2 yapılandırması başarıyla kaydedildi (Game ID: {})", game_id);
        Ok(())
    }

    /// Replaces or inserts a key=value inside a specific INI section (anchored per-line, ignoring comments)
    pub fn replace_or_insert_section_key(content: &mut String, section: &str, key: &str, val: &str) {
        let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();
        let section_header = format!("[{}]", section);
        let mut section_start: Option<usize> = None;
        let mut section_end = lines.len();

        for (i, line) in lines.iter().enumerate() {
            let trimmed = line.trim().trim_start_matches('\u{feff}');
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if section_start.is_some() {
                    section_end = i;
                    break;
                }
                if trimmed == section_header {
                    section_start = Some(i);
                }
            }
        }

        let new_line = format!("{} = {}", key, val);
        if let Some(start) = section_start {
            for i in (start + 1)..section_end {
                let trimmed = lines[i].trim();
                if trimmed.starts_with('#') || trimmed.starts_with(';') {
                    continue;
                }
                if let Some((k, _)) = trimmed.split_once('=') {
                    if k.trim() == key {
                        lines[i] = new_line;
                        *content = lines.join("\n");
                        if !content.ends_with('\n') {
                            content.push('\n');
                        }
                        return;
                    }
                }
            }
            lines.insert(section_end, new_line);
        } else {
            lines.push(section_header);
            lines.push(new_line);
        }

        *content = lines.join("\n");
        if !content.ends_with('\n') {
            content.push('\n');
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

    #[test]
    fn test_pcsx2_memory_card_ini_roundtrip() {
        let mut sample = String::new();
        Pcsx2Config::replace_or_insert_section_key(&mut sample, "MemoryCards", "Slot1_Enable", "true");
        Pcsx2Config::replace_or_insert_section_key(&mut sample, "MemoryCards", "Slot1_Filename", "GowSlot1.ps2");
        Pcsx2Config::replace_or_insert_section_key(&mut sample, "MemoryCards", "Slot2_Enable", "false");
        Pcsx2Config::replace_or_insert_section_key(&mut sample, "MemoryCards", "Slot2_Filename", "GowSlot2.ps2");

        let mut cfg = Pcsx2Config::default();
        cfg.parse_ini_content(&sample);
        assert!(cfg.slot1_enable);
        assert_eq!(cfg.slot1_filename, "GowSlot1.ps2");
        assert!(!cfg.slot2_enable);
        assert_eq!(cfg.slot2_filename, "GowSlot2.ps2");
    }
}
