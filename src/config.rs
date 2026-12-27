use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn default_true() -> bool {
    true
}

fn default_bg_preset() -> String {
    "ps4_blue".to_string()
}

fn default_bg_rgb() -> [u8; 3] {
    [10, 48, 130]
}

fn default_wave_rgb() -> [u8; 3] {
    [0, 220, 255]
}

fn default_crop_zoom() -> f32 {
    1.0
}

/// Customizable PS4 Hub / Discovery background appearance (colors, waves, PS symbols, user wallpaper).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BackgroundThemeConfig {
    #[serde(default = "default_bg_preset")]
    pub color_preset: String,
    #[serde(default = "default_bg_rgb")]
    pub custom_bg_rgb: [u8; 3],
    #[serde(default = "default_wave_rgb")]
    pub custom_wave_rgb: [u8; 3],
    #[serde(default = "default_true")]
    pub normal_waves_enabled: bool,
    #[serde(default = "default_true")]
    pub normal_ps_symbols_enabled: bool,
    #[serde(default)]
    pub custom_image_path: String,
    #[serde(default = "default_crop_zoom")]
    pub custom_image_crop_zoom: f32,
    #[serde(default)]
    pub custom_image_crop_offset_x: f32,
    #[serde(default)]
    pub custom_image_crop_offset_y: f32,
    #[serde(default)]
    pub apply_image_to_discovery: bool,
    #[serde(default = "default_true")]
    pub discovery_waves_enabled: bool,
    #[serde(default = "default_true")]
    pub discovery_ps_symbols_enabled: bool,
}

impl Default for BackgroundThemeConfig {
    fn default() -> Self {
        Self {
            color_preset: default_bg_preset(),
            custom_bg_rgb: default_bg_rgb(),
            custom_wave_rgb: default_wave_rgb(),
            normal_waves_enabled: true,
            normal_ps_symbols_enabled: true,
            custom_image_path: String::new(),
            custom_image_crop_zoom: 1.0,
            custom_image_crop_offset_x: 0.0,
            custom_image_crop_offset_y: 0.0,
            apply_image_to_discovery: false,
            discovery_waves_enabled: true,
            discovery_ps_symbols_enabled: true,
        }
    }
}

impl BackgroundThemeConfig {
    /// Available built-in color presets: `(id, turkish_label, base_rgb, wave_accent_rgb)`.
    pub const PRESETS: &'static [(&'static str, &'static str, [u8; 3], [u8; 3])] = &[
        ("ps4_blue", "PS4 Klasik Mavi", [10, 48, 130], [0, 220, 255]),
        ("spartan_crimson", "Sparta Kırmızısı", [105, 16, 26], [255, 95, 75]),
        ("olympus_gold", "Olimpos Altını", [92, 68, 14], [255, 200, 70]),
        ("hades_emerald", "Yeraltı Zümrütü", [12, 76, 56], [55, 245, 185]),
        ("kratos_obsidian", "Obsidyen Mor", [42, 18, 88], [180, 125, 255]),
    ];

    /// Returns `(base_rgb, wave_accent_rgb)` for the active preset or custom user RGB colors.
    pub fn resolved_base_and_accent(&self) -> ([u8; 3], [u8; 3]) {
        if self.color_preset == "custom_rgb" {
            return (self.custom_bg_rgb, self.custom_wave_rgb);
        }
        for &(id, _, base, accent) in Self::PRESETS {
            if self.color_preset == id {
                return (base, accent);
            }
        }
        ([10, 48, 130], [0, 220, 255])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum GameSortMode {
    #[default]
    ReleaseYear,
    StoryOrder,
    LastPlayed,
}

impl GameSortMode {
    pub fn label(&self) -> &'static str {
        match self {
            GameSortMode::ReleaseYear => "Çıkış Yılı",
            GameSortMode::StoryOrder => "Hikaye Yolu",
            GameSortMode::LastPlayed => "Son Oynanan",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            GameSortMode::ReleaseYear => GameSortMode::StoryOrder,
            GameSortMode::StoryOrder => GameSortMode::LastPlayed,
            GameSortMode::LastPlayed => GameSortMode::ReleaseYear,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PerGamePlayStats {
    #[serde(default)]
    pub play_time_seconds: u64,
    #[serde(default)]
    pub last_played_at: u64,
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
    /// Target UI refresh rate (Hz) chosen by the user (`0` = match detected monitor Hz, clamped to `<= detected_hz`).
    #[serde(default)]
    pub target_refresh_hz: u32,
    /// User-customizable background theme (colors, waves, PS symbols, custom wallpaper).
    #[serde(default)]
    pub background_theme: BackgroundThemeConfig,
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
    /// When false (default), pressing Esc / Circle / B on the home shelf opens an exit confirmation modal.
    #[serde(default)]
    pub direct_exit_enabled: bool,
    /// Active shelf sort mode ("Çıkış Yılı", "Hikaye Yolu", "Son Oynanan").
    #[serde(default)]
    pub game_sort_mode: GameSortMode,
    /// Per-game playtime & last-played timestamp statistics (game_id -> stats).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub per_game_stats: HashMap<String, PerGamePlayStats>,
    /// User-chosen custom executable paths for emulators / tools ("pcsx2", "ppsspp", "rpcs3", "gow3_launcher", "gow3_engine").
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub custom_tool_bins: HashMap<String, String>,
    /// Windows shadow map for custom_tool_bins (Dual-Boot safe).
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub custom_tool_bins_windows: HashMap<String, String>,
    #[serde(skip)]
    linux_tool_bins_shadow: HashMap<String, String>,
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

/// Checks RPCS3's `games.yml` plus standard roots/download folders for a valid God of War: Ascension directory.
fn find_first_ascension_dir() -> String {
    let rpcs3_games_yml = crate::platform::locate_rpcs3_config_dir().join("games.yml");
    if let Ok(content) = std::fs::read_to_string(&rpcs3_games_yml) {
        for line in content.lines() {
            let trimmed = line.trim();
            for tid in ["BCES01741:", "BCUS98232:", "NPEA00445:", "NPUA80918:"] {
                if let Some(rest) = trimmed.strip_prefix(tid) {
                    let candidate = rest.trim().trim_matches('"').trim_matches('\'').trim_end_matches('/');
                    let p = Path::new(candidate);
                    if p.exists() && crate::scanner::validate_ascension_path(p).is_ok() {
                        return p.to_string_lossy().to_string();
                    }
                }
            }
        }
    }

    let direct = find_first_existing_game_file(&[
        "PS3/God of War - Ascension (Europe, Australia) (En,Fr,De,Es,It,Nl,Pt,Pl,Ru,El,Tr)",
        "PS3/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)",
        "PS3/God of War Ascension",
    ]);
    if !direct.is_empty() {
        return direct;
    }

    if let Some(home) = crate::platform::user_home_dir() {
        let extra_candidates = [
            home.join("İndirilenler/God of War Ascension/GowA-linux/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)"),
            home.join("Downloads/God of War Ascension/GowA-linux/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)"),
            home.join("Belgeler/gowa/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)"),
            home.join("Documents/gowa/God of War - Ascension (Europe Australia) (EnFrDeEsItNlPtPlRuElTr)"),
        ];
        for p in &extra_candidates {
            if p.exists() && crate::scanner::validate_ascension_path(p).is_ok() {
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
        } else {
            crate::platform::find_gow3_launcher_binary(Path::new("."))
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        };

        let gow_a_path = if scan_local {
            find_first_ascension_dir()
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
            target_refresh_hz: 0,
            background_theme: BackgroundThemeConfig::default(),
            startup_intro_enabled: true,
            language: default_language(),
            last_selected_id: "gow3".to_string(),
            controller_prompt_mode: Default::default(),
            total_play_time_seconds: 0,
            last_played_game: String::new(),
            direct_exit_enabled: false,
            game_sort_mode: GameSortMode::ReleaseYear,
            per_game_stats: HashMap::new(),
            custom_tool_bins: HashMap::new(),
            custom_tool_bins_windows: HashMap::new(),
            linux_tool_bins_shadow: HashMap::new(),
            games: Self::default_games_for_os(is_windows),
            games_windows: HashMap::new(),
            linux_games_shadow: HashMap::new(),
        }
    }

    pub const REFRESH_RATE_OPTIONS: &'static [u32] = &[60, 75, 90, 120, 144, 165, 240];

    /// Builds the ordered list of `(hz, unlocked)` refresh-rate presets for the UI.
    /// Any preset above `detected_hz` is returned locked (`unlocked = false`) so users cannot exceed monitor limits.
    pub fn available_refresh_options(detected_hz: u32) -> Vec<(u32, bool)> {
        let cap_hz = detected_hz.max(60);
        let mut rates: Vec<u32> = Self::REFRESH_RATE_OPTIONS.to_vec();
        if !rates.contains(&cap_hz) {
            rates.push(cap_hz);
            rates.sort_unstable();
        }
        rates.into_iter().map(|hz| (hz, hz <= cap_hz)).collect()
    }

    /// Returns the effective target refresh rate clamped to the detected monitor refresh rate.
    pub fn effective_refresh_hz(&self, detected_hz: u32) -> u32 {
        let cap_hz = detected_hz.max(60);
        if self.target_refresh_hz == 0 || self.target_refresh_hz > cap_hz {
            cap_hz
        } else {
            self.target_refresh_hz.max(30)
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
            self.linux_tool_bins_shadow = std::mem::take(&mut self.custom_tool_bins);
            self.custom_tool_bins = std::mem::take(&mut self.custom_tool_bins_windows);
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
            disk.custom_tool_bins_windows = self.custom_tool_bins.clone();
            disk.custom_tool_bins = self.linux_tool_bins_shadow.clone();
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
            // Back up unparseable config before falling back to defaults
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let backup_path = base_dir.join(format!("gow_hub_config.corrupt.{}.json", ts));
            let _ = std::fs::write(&backup_path, &data);
            crate::log_warn!(
                "Bozuk gow_hub_config.json yedeği alındı: {}",
                backup_path.display()
            );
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
        let tmp = base_dir.join("gow_hub_config.json.tmp");
        if std::fs::write(&tmp, &s).is_ok() {
            if std::fs::rename(&tmp, &p).is_err() {
                let _ = std::fs::remove_file(&tmp);
                std::fs::write(&p, &s)?;
            }
        } else {
            std::fs::write(&p, &s)?;
        }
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

    #[test]
    fn test_background_theme_config_defaults_and_presets() {
        let mut cfg = BackgroundThemeConfig::default();
        assert_eq!(cfg.color_preset, "ps4_blue");
        assert!(cfg.normal_waves_enabled);
        assert!(cfg.normal_ps_symbols_enabled);
        assert!(cfg.discovery_waves_enabled);
        assert!(cfg.discovery_ps_symbols_enabled);
        assert!(!cfg.apply_image_to_discovery);
        assert!((cfg.custom_image_crop_zoom - 1.0).abs() < 1e-6);
        assert!(cfg.custom_image_crop_offset_x.abs() < 1e-6);
        assert!(cfg.custom_image_crop_offset_y.abs() < 1e-6);
        assert_eq!(cfg.resolved_base_and_accent(), ([10, 48, 130], [0, 220, 255]));

        cfg.color_preset = "spartan_crimson".to_string();
        assert_eq!(cfg.resolved_base_and_accent(), ([105, 16, 26], [255, 95, 75]));

        cfg.color_preset = "custom_rgb".to_string();
        cfg.custom_bg_rgb = [33, 66, 99];
        cfg.custom_wave_rgb = [255, 120, 0];
        assert_eq!(cfg.resolved_base_and_accent(), ([33, 66, 99], [255, 120, 0]));
    }
}
