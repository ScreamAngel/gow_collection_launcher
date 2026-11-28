use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameConfig {
    pub game_path: String,
    pub emulator_bin: String,
    pub custom_args: String,
    pub fullscreen: bool,
    #[serde(default = "default_true")]
    pub gamemode_enabled: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            game_path: String::new(),
            emulator_bin: String::new(),
            custom_args: String::new(),
            fullscreen: true,
            gamemode_enabled: true,
        }
    }
}

fn default_display_mode() -> String {
    "Pencereli".to_string()
}

fn default_language() -> String {
    "Türkçe".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LauncherConfig {
    pub user_profile_name: String,
    #[serde(default)]
    pub user_avatar_path: String,
    pub sound_effects_enabled: bool,
    pub music_enabled: bool,
    pub sfx_volume: f32,
    pub music_volume: f32,
    #[serde(default = "default_display_mode")]
    pub display_mode: String,
    #[serde(default = "default_language")]
    pub language: String,
    pub last_selected_id: String,
    #[serde(default)]
    pub controller_prompt_mode: crate::gamepad::ControllerPromptMode,
    #[serde(default)]
    pub total_play_time_seconds: u64,
    #[serde(default)]
    pub last_played_game: String,
    pub games: HashMap<String, GameConfig>,
}

impl Default for LauncherConfig {
    fn default() -> Self {
        let mut games = HashMap::new();

        // Auto-detect default paths
        let gow1_default_path = if Path::new("/home/screamangel/Games/PS2/God of War (USA).iso").exists() {
            "/home/screamangel/Games/PS2/God of War (USA).iso".to_string()
        } else {
            String::new()
        };

        let gow2_default_path = if Path::new("/home/screamangel/Games/PS2/God of War II (USA).iso").exists() {
            "/home/screamangel/Games/PS2/God of War II (USA).iso".to_string()
        } else {
            String::new()
        };

        // GOW3 launcher binary location
        let gow3_launcher_path = if Path::new("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher").exists() {
            "/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher".to_string()
        } else if Path::new("../gow3-launcher").exists() {
            "../gow3-launcher".to_string()
        } else {
            String::new()
        };

        // GOW Ascension check
        let gow_a_path = if Path::new("/home/screamangel/Games/PS3/God of War - Ascension (Europe, Australia) (En,Fr,De,Es,It,Nl,Pt,Pl,Ru,El,Tr)").exists() {
            "/home/screamangel/Games/PS3/God of War - Ascension (Europe, Australia) (En,Fr,De,Es,It,Nl,Pt,Pl,Ru,El,Tr)".to_string()
        } else {
            String::new()
        };

        games.insert(
            "gow1".to_string(),
            GameConfig {
                game_path: gow1_default_path,
                emulator_bin: "/usr/bin/pcsx2".to_string(),
                custom_args: "-nogui -fullscreen --".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow2".to_string(),
            GameConfig {
                game_path: gow2_default_path,
                emulator_bin: "/usr/bin/pcsx2".to_string(),
                custom_args: "-nogui -fullscreen --".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        // PPSSPP emulator binary location
        let ppsspp_bin = if Path::new("/usr/bin/PPSSPPSDL").exists() {
            "/usr/bin/PPSSPPSDL".to_string()
        } else if Path::new("/usr/bin/ppsspp").exists() {
            "/usr/bin/ppsspp".to_string()
        } else {
            "/usr/bin/PPSSPPSDL".to_string()
        };

        // PSP ISO paths
        let gow_coo_default_path = if Path::new("/home/screamangel/Games/PSP/God of War - Chains of Olympus (USA).iso").exists() {
            "/home/screamangel/Games/PSP/God of War - Chains of Olympus (USA).iso".to_string()
        } else {
            String::new()
        };

        let gow_gos_default_path = if Path::new("/home/screamangel/Games/PSP/God of War - Ghost of Sparta (USA) (En,Fr,Es).iso").exists() {
            "/home/screamangel/Games/PSP/God of War - Ghost of Sparta (USA) (En,Fr,Es).iso".to_string()
        } else {
            String::new()
        };

        games.insert(
            "gow_coo".to_string(),
            GameConfig {
                game_path: gow_coo_default_path,
                emulator_bin: ppsspp_bin.clone(),
                custom_args: "--escape-exit".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow3".to_string(),
            GameConfig {
                game_path: gow3_launcher_path,
                emulator_bin: String::new(),
                custom_args: "--play".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow_gos".to_string(),
            GameConfig {
                game_path: gow_gos_default_path,
                emulator_bin: ppsspp_bin,
                custom_args: "--escape-exit".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow_a".to_string(),
            GameConfig {
                game_path: gow_a_path,
                emulator_bin: "/usr/bin/rpcs3".to_string(),
                custom_args: "--fullscreen".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        Self {
            user_profile_name: "ScreamAngel".to_string(),
            user_avatar_path: String::new(),
            sound_effects_enabled: true,
            music_enabled: true,
            sfx_volume: 0.75,
            music_volume: 0.40,
            display_mode: "Pencereli".to_string(),
            language: "Türkçe".to_string(),
            last_selected_id: "gow3".to_string(),
            controller_prompt_mode: Default::default(),
            total_play_time_seconds: 0,
            last_played_game: String::new(),
            games,
        }
    }
}

impl LauncherConfig {
    pub fn config_file_path(base_dir: &Path) -> PathBuf {
        base_dir.join("gow_hub_config.json")
    }

    pub fn load(base_dir: &Path) -> Self {
        let p = Self::config_file_path(base_dir);
        if let Ok(data) = std::fs::read_to_string(&p) {
            if let Ok(mut cfg) = serde_json::from_str::<LauncherConfig>(&data) {
                let def = Self::default();
                for (k, v) in &def.games {
                    let entry = cfg.games.entry(k.clone()).or_insert_with(|| v.clone());
                    // Auto-heal empty paths or broken emulator binaries if default has a valid detected path
                    if (entry.game_path.is_empty() || !Path::new(&entry.game_path).exists()) && !v.game_path.is_empty() && Path::new(&v.game_path).exists() {
                        entry.game_path = v.game_path.clone();
                    }
                    if (entry.emulator_bin.is_empty() || !Path::new(&entry.emulator_bin).exists()) && !v.emulator_bin.is_empty() && Path::new(&v.emulator_bin).exists() {
                        entry.emulator_bin = v.emulator_bin.clone();
                    }
                }
                let _ = cfg.save(base_dir);
                return cfg;
            }
        }
        let def = Self::default();
        let _ = def.save(base_dir);
        def
    }

    pub fn save(&self, base_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
        let p = Self::config_file_path(base_dir);
        let s = serde_json::to_string_pretty(self)?;
        std::fs::write(p, s)?;
        Ok(())
    }
}
