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
    "Tam Ekran".to_string()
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
    #[serde(default = "default_true")]
    pub startup_intro_enabled: bool,
    #[serde(default = "default_language")]
    pub language: String,
    pub last_selected_id: String,
    #[serde(default)]
    pub controller_prompt_mode: crate::gamepad::ControllerPromptMode,
    #[serde(default)]
    pub total_play_time_seconds: u64,
    #[serde(default)]
    pub last_played_game: String,
    /// Active OS game configs in memory.
    /// On disk (gow_hub_config.json): stores Linux game configs for 100% backwards compatibility.
    pub games: HashMap<String, GameConfig>,
    /// Dual-Boot support: stores Windows game configs separately in the same shared config file
    /// so switching between Linux and Windows never overwrites the other OS's paths or binaries.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub games_windows: HashMap<String, GameConfig>,
    /// Internal shadow copy of Linux games when running on Windows so saving preserves Linux paths.
    #[serde(skip)]
    linux_games_shadow: HashMap<String, GameConfig>,
}

fn find_first_existing_game_file(relative_candidates: &[&str]) -> String {
    let roots = crate::platform::common_games_roots();
    for root in &roots {
        for rel in relative_candidates {
            let p = root.join(rel);
            if p.exists() {
                return p.to_string_lossy().to_string();
            }
        }
    }
    String::new()
}

impl Default for LauncherConfig {
    fn default() -> Self {
        Self::default_for_os(crate::platform::is_windows())
    }
}

impl LauncherConfig {
    pub fn default_games_for_os(is_windows: bool) -> HashMap<String, GameConfig> {
        let mut games = HashMap::new();

        let scan_local = is_windows == crate::platform::is_windows();

        let gow1_default_path = if scan_local {
            find_first_existing_game_file(&[
                "PS2/God of War (USA).iso",
                "PS2/God of War.iso",
                "God of War (USA).iso",
            ])
        } else {
            String::new()
        };

        let gow2_default_path = if scan_local {
            find_first_existing_game_file(&[
                "PS2/God of War II (USA).iso",
                "PS2/God of War II.iso",
                "God of War II (USA).iso",
            ])
        } else {
            String::new()
        };

        let gow3_launcher_path = if !scan_local {
            String::new()
        } else if is_windows {
            crate::platform::find_gow3_launcher_binary(Path::new("."))
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        } else if Path::new("/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher").exists() {
            "/home/screamangel/İndirilenler/GOW3 Emu Linux/gow3-launcher".to_string()
        } else if Path::new("../gow3-launcher").exists() {
            "../gow3-launcher".to_string()
        } else {
            String::new()
        };

        let gow_a_path = if scan_local {
            find_first_existing_game_file(&[
                "PS3/God of War - Ascension (Europe, Australia) (En,Fr,De,Es,It,Nl,Pt,Pl,Ru,El,Tr)",
                "PS3/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)",
                "PS3/God of War Ascension",
            ])
        } else {
            String::new()
        };

        let gow_coo_default_path = if scan_local {
            find_first_existing_game_file(&[
                "PSP/God of War - Chains of Olympus (USA).iso",
                "PSP/God of War - Chains of Olympus.iso",
            ])
        } else {
            String::new()
        };

        let gow_gos_default_path = if scan_local {
            find_first_existing_game_file(&[
                "PSP/God of War - Ghost of Sparta (USA) (En,Fr,Es).iso",
                "PSP/God of War - Ghost of Sparta (USA).iso",
                "PSP/God of War - Ghost of Sparta.iso",
            ])
        } else {
            String::new()
        };

        let pcsx2_bin = if is_windows == crate::platform::is_windows() {
            crate::platform::default_emulator_bin_str("pcsx2")
        } else if is_windows {
            "pcsx2-qt.exe".to_string()
        } else {
            "/usr/bin/pcsx2".to_string()
        };

        let ppsspp_bin = if is_windows == crate::platform::is_windows() {
            crate::platform::default_emulator_bin_str("ppsspp")
        } else if is_windows {
            "PPSSPPWindows64.exe".to_string()
        } else {
            "/usr/bin/PPSSPPSDL".to_string()
        };

        let rpcs3_bin = if is_windows == crate::platform::is_windows() {
            crate::platform::default_emulator_bin_str("rpcs3")
        } else if is_windows {
            "rpcs3.exe".to_string()
        } else {
            "/usr/bin/rpcs3".to_string()
        };

        let pcsx2_args = if is_windows {
            "-batch -fullscreen --".to_string()
        } else {
            "-nogui -fullscreen --".to_string()
        };

        let ppsspp_args = if is_windows {
            "--fullscreen --escape-exit".to_string()
        } else {
            "--escape-exit".to_string()
        };

        games.insert(
            "gow1".to_string(),
            GameConfig {
                game_path: gow1_default_path,
                emulator_bin: pcsx2_bin.clone(),
                custom_args: pcsx2_args.clone(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow2".to_string(),
            GameConfig {
                game_path: gow2_default_path,
                emulator_bin: pcsx2_bin,
                custom_args: pcsx2_args,
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow_coo".to_string(),
            GameConfig {
                game_path: gow_coo_default_path,
                emulator_bin: ppsspp_bin.clone(),
                custom_args: ppsspp_args.clone(),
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
                custom_args: ppsspp_args,
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games.insert(
            "gow_a".to_string(),
            GameConfig {
                game_path: gow_a_path,
                emulator_bin: rpcs3_bin,
                custom_args: "--fullscreen".to_string(),
                fullscreen: true,
                gamemode_enabled: true,
            },
        );

        games
    }

    pub fn default_for_os(is_windows: bool) -> Self {
        Self {
            user_profile_name: "ScreamAngel".to_string(),
            user_avatar_path: String::new(),
            sound_effects_enabled: true,
            music_enabled: true,
            sfx_volume: 0.75,
            music_volume: 0.40,
            display_mode: default_display_mode(),
            startup_intro_enabled: true,
            language: default_language(),
            last_selected_id: "gow3".to_string(),
            controller_prompt_mode: Default::default(),
            total_play_time_seconds: 0,
            last_played_game: String::new(),
            games: Self::default_games_for_os(is_windows),
            games_windows: HashMap::new(),
            linux_games_shadow: HashMap::new(),
        }
    }

    pub fn config_file_path(base_dir: &Path) -> PathBuf {
        base_dir.join("gow_hub_config.json")
    }

    /// Activates the right OS slice (`games` vs `games_windows`) after deserialization.
    fn activate_os_slice(&mut self, is_windows: bool) {
        let def_games = Self::default_games_for_os(is_windows);

        if is_windows {
            // Preserve existing Linux configs in shadow so saving on Windows never clobbers Linux paths
            self.linux_games_shadow = std::mem::take(&mut self.games);
            let mut win_games = std::mem::take(&mut self.games_windows);

            for (k, def_val) in &def_games {
                let entry = win_games.entry(k.clone()).or_insert_with(|| {
                    let mut gc = def_val.clone();
                    // Inherit user boolean preferences from Linux side on first Dual-Boot run
                    if let Some(linux_cfg) = self.linux_games_shadow.get(k) {
                        gc.fullscreen = linux_cfg.fullscreen;
                        gc.gamemode_enabled = linux_cfg.gamemode_enabled;
                    }
                    gc
                });
                if (entry.game_path.is_empty() || !Path::new(&entry.game_path).exists())
                    && !def_val.game_path.is_empty()
                    && Path::new(&def_val.game_path).exists()
                {
                    entry.game_path = def_val.game_path.clone();
                }
                if (entry.emulator_bin.is_empty() || !Path::new(&entry.emulator_bin).exists())
                    && !def_val.emulator_bin.is_empty()
                    && Path::new(&def_val.emulator_bin).exists()
                {
                    entry.emulator_bin = def_val.emulator_bin.clone();
                }
            }

            self.games = win_games;
        } else {
            for (k, def_val) in &def_games {
                let entry = self.games.entry(k.clone()).or_insert_with(|| def_val.clone());
                if (entry.game_path.is_empty() || !Path::new(&entry.game_path).exists())
                    && !def_val.game_path.is_empty()
                    && Path::new(&def_val.game_path).exists()
                {
                    entry.game_path = def_val.game_path.clone();
                }
                if (entry.emulator_bin.is_empty() || !Path::new(&entry.emulator_bin).exists())
                    && !def_val.emulator_bin.is_empty()
                    && Path::new(&def_val.emulator_bin).exists()
                {
                    entry.emulator_bin = def_val.emulator_bin.clone();
                }
            }
        }
    }

    /// Produces a Dual-Boot safe clone ready to serialize to disk without clobbering the other OS.
    fn to_disk_representation(&self, is_windows: bool) -> LauncherConfig {
        let mut disk = self.clone();
        if is_windows {
            disk.games_windows = self.games.clone();
            disk.games = if self.linux_games_shadow.is_empty() {
                Self::default_games_for_os(false)
            } else {
                self.linux_games_shadow.clone()
            };
        }
        disk
    }

    pub fn load(base_dir: &Path) -> Self {
        Self::load_for_os(base_dir, crate::platform::is_windows())
    }

    pub fn load_for_os(base_dir: &Path, is_windows: bool) -> Self {
        let p = Self::config_file_path(base_dir);
        if let Ok(data) = std::fs::read_to_string(&p) {
            if let Ok(mut cfg) = serde_json::from_str::<LauncherConfig>(&data) {
                cfg.activate_os_slice(is_windows);
                let _ = cfg.save_for_os(base_dir, is_windows);
                return cfg;
            }
        }
        let def = Self::default_for_os(is_windows);
        let _ = def.save_for_os(base_dir, is_windows);
        def
    }

    pub fn save(&self, base_dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
        self.save_for_os(base_dir, crate::platform::is_windows())
    }

    pub fn save_for_os(&self, base_dir: &Path, is_windows: bool) -> Result<(), Box<dyn std::error::Error>> {
        let p = Self::config_file_path(base_dir);
        let disk = self.to_disk_representation(is_windows);
        let s = serde_json::to_string_pretty(&disk)?;
        std::fs::write(p, s)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_dual_boot_config_preserves_both_os_paths() {
        let tmp = std::env::temp_dir().join("test_gow_dual_boot_config_v1");
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(&tmp);

        // Create a real dummy file for Linux path so auto-heal respects it as an existing path
        let linux_iso = tmp.join("gow1_linux.iso");
        std::fs::write(&linux_iso, b"dummy").unwrap();
        let linux_iso_str = linux_iso.to_string_lossy().to_string();

        // 1. User configures Linux paths and saves on Linux
        let mut linux_cfg = LauncherConfig::default_for_os(false);
        linux_cfg.user_profile_name = "DualBootKratos".to_string();
        linux_cfg.total_play_time_seconds = 7200;
        linux_cfg.games.get_mut("gow1").unwrap().game_path = linux_iso_str.clone();
        linux_cfg.games.get_mut("gow1").unwrap().emulator_bin = "/usr/bin/pcsx2".to_string();
        linux_cfg.save_for_os(&tmp, false).unwrap();

        // 2. User reboots into Windows and opens the same shared folder
        let mut win_cfg = LauncherConfig::load_for_os(&tmp, true);
        assert_eq!(win_cfg.user_profile_name, "DualBootKratos");
        assert_eq!(win_cfg.total_play_time_seconds, 7200);
        // Set Windows-specific paths
        win_cfg.games.get_mut("gow1").unwrap().game_path = r"D:\Games\PS2\gow1.iso".to_string();
        win_cfg.games.get_mut("gow1").unwrap().emulator_bin = r"C:\Program Files\PCSX2\pcsx2-qt.exe".to_string();
        win_cfg.total_play_time_seconds = 10800; // +1 hour played on Windows
        win_cfg.save_for_os(&tmp, true).unwrap();

        // 3. User reboots back into Linux -> Linux paths MUST still be intact AND playtime synced!
        let linux_reloaded = LauncherConfig::load_for_os(&tmp, false);
        assert_eq!(linux_reloaded.games.get("gow1").unwrap().game_path, linux_iso_str);
        assert_eq!(linux_reloaded.games.get("gow1").unwrap().emulator_bin, "/usr/bin/pcsx2");
        assert_eq!(linux_reloaded.total_play_time_seconds, 10800);

        // 4. User reboots back into Windows -> Windows paths MUST still be intact!
        let win_reloaded = LauncherConfig::load_for_os(&tmp, true);
        assert_eq!(win_reloaded.games.get("gow1").unwrap().game_path, r"D:\Games\PS2\gow1.iso");
        assert_eq!(win_reloaded.games.get("gow1").unwrap().emulator_bin, r"C:\Program Files\PCSX2\pcsx2-qt.exe");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
