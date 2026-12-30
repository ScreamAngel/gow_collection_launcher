use crate::audio::AudioEngine;
use crate::config::LauncherConfig;
use crate::discord_rpc::DiscordRpcService;
use crate::game::GameItem;
use crate::gow3_config::Gow3Config;
use crate::hardware::HardwareProfile;
use crate::mod_manager::{scan_installed_mods, InstalledMod, ModsConfig};
use crate::ps4_ui::{Ps4Dashboard, Ps4Theme};
use crate::scanner::scan_available_emulators;
use crate::shader_splash::{ShaderSplashOverlay, ShaderSplashState};
use crate::textures::TextureStore;
use eframe::egui::{self, Pos2, Rect, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

pub const SYSTEM_CARD_COUNT: usize = 4;

/// Smoothly interpolates `current` toward `target` independently of frame rate (60..240+ Hz).
#[inline]
pub fn exp_smooth(current: f32, target: f32, rate: f32, dt: f32) -> f32 {
    let alpha = 1.0 - (-rate * dt.max(0.0005)).exp();
    current + (target - current) * alpha.clamp(0.0, 1.0)
}

pub enum UiDialogAction {
    AvatarImage(PathBuf),
    CustomBgImage(PathBuf),
    Pcsx2BiosDir(PathBuf),
    Pcsx2BiosImport(PathBuf),
    Ps3PupFile(PathBuf),
    Gow3ImportDir(PathBuf),
    BackupExportZip(PathBuf),
    BackupImportZip(PathBuf),
}

#[derive(Debug, Clone)]
pub struct BgFadeManager {
    pub displayed_index: usize,
    pub target_index: usize,
    pub progress: f32, // 0.0 to 1.0 (0.0 to 0.5: fade to black; 0.5: switch; 0.5 to 1.0: fade from black)
    pub is_fading: bool,
    pub duration: f32, // 0.38s (380ms)
}

impl BgFadeManager {
    pub fn new(initial_index: usize) -> Self {
        Self {
            displayed_index: initial_index,
            target_index: initial_index,
            progress: 1.0,
            is_fading: false,
            duration: 0.38,
        }
    }

    /// Maps carousel indices to their visual background group so cards sharing
    /// the exact same background (0: Güncellemeleri Denetle, 1: BIOS & Firmware, 2: Launcher Ayarları)
    /// switch seamlessly without fading to black.
    pub fn background_group(index: usize) -> usize {
        match index {
            0 | 1 | 2 => 0,
            other => other,
        }
    }

    pub fn set_target(&mut self, new_target: usize) {
        if self.target_index == new_target {
            return;
        }

        let same_target_bg =
            Self::background_group(self.target_index) == Self::background_group(new_target);
        let same_displayed_bg =
            Self::background_group(self.displayed_index) == Self::background_group(new_target);

        self.target_index = new_target;

        if same_target_bg {
            if !self.is_fading {
                self.displayed_index = new_target;
            }
            return;
        }

        if same_displayed_bg && self.is_fading && self.progress < 0.5 {
            self.displayed_index = new_target;
            self.progress = 1.0 - self.progress;
            return;
        }

        self.is_fading = true;
        if self.progress >= 0.5 {
            // If we were fading in, smoothly reverse back toward black
            self.progress = 1.0 - self.progress;
        } else if self.progress == 0.0 {
            self.progress = 0.0;
        }
    }

    pub fn update(&mut self, dt: f32) {
        if !self.is_fading {
            return;
        }

        self.progress += dt / self.duration;

        // Switch displayed background at peak blackness (50% progress)
        if self.progress >= 0.5 && self.displayed_index != self.target_index {
            self.displayed_index = self.target_index;
        }

        if self.progress >= 1.0 {
            self.progress = 1.0;
            self.displayed_index = self.target_index;
            self.is_fading = false;
        }
    }

    pub fn black_opacity(&self) -> f32 {
        if !self.is_fading {
            return 0.0;
        }

        if self.progress <= 0.5 {
            // Phase 1: Fade out current image to black (0.0 -> 1.0)
            let p = (self.progress / 0.5).clamp(0.0, 1.0);
            p * p * (3.0 - 2.0 * p) // Cubic ease-in-out
        } else {
            // Phase 2: Fade in target image from black (1.0 -> 0.0)
            let p = ((self.progress - 0.5) / 0.5).clamp(0.0, 1.0);
            1.0 - (p * p * (3.0 - 2.0 * p))
        }
    }
}

#[derive(Debug)]
pub struct RunningProcessInfo {
    pub child: std::process::Child,
    pub game_title: String,
    #[allow(dead_code)]
    pub game_id: String,
    pub start_time: Instant,
    #[allow(dead_code)]
    pub gamemode_guard: crate::platform::LinuxGameModeGuard,
    pub log_lines: std::sync::Arc<std::sync::Mutex<std::collections::VecDeque<String>>>,
    pub force_killed_by_user: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubFocusPane {
    LeftTabs,
    RightContent,
}

#[derive(Debug)]
pub enum FilePickerResponse {
    Selected { game_id: String, path: PathBuf },
    Gow3LauncherSelected { path: PathBuf },
    Invalid { #[allow(dead_code)] game_id: String, error: String },
    AutoScanSuccess { game_id: String, path: PathBuf },
    AutoScanNotFound { #[allow(dead_code)] game_id: String },
    BulkScanCompleted { root: PathBuf, matches: Vec<(String, PathBuf)> },
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubPathAction {
    None,
    Browse,
    BrowseGow3Launcher,
    AutoScanGow3,
    RevealInFileManager,
    ResetPath,
}

pub struct KeyboardNavRepeat {
    pub left_next: Option<Instant>,
    pub right_next: Option<Instant>,
    pub up_next: Option<Instant>,
    pub down_next: Option<Instant>,
}

impl KeyboardNavRepeat {
    pub fn new() -> Self {
        Self {
            left_next: None,
            right_next: None,
            up_next: None,
            down_next: None,
        }
    }

    /// Fires once on initial key press (~310ms hold delay, then ~95ms smooth interval matching Gamepad speed).
    pub fn poll_key_pair(ctx: &egui::Context, slot: &mut Option<Instant>, k1: egui::Key, k2: egui::Key) -> bool {
        let down = ctx.input(|i| i.key_down(k1) || i.key_down(k2));
        let fresh_press = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { key, pressed: true, repeat: false, .. }
                        if *key == k1 || *key == k2
                )
            })
        });

        let now = Instant::now();
        if fresh_press {
            *slot = Some(now + std::time::Duration::from_millis(310));
            return true;
        }
        if !down {
            *slot = None;
            return false;
        }
        match *slot {
            None => {
                // Key was already down prior to opening this context without a fresh press:
                // arm hold timer instead of firing immediately across drawer boundaries!
                *slot = Some(now + std::time::Duration::from_millis(310));
                false
            }
            Some(next_at) if now >= next_at => {
                *slot = Some(now + std::time::Duration::from_millis(95));
                true
            }
            _ => false,
        }
    }

    pub fn poll_nav_vertical(&mut self, ctx: &egui::Context) -> i32 {
        let up = Self::poll_key_pair(ctx, &mut self.up_next, egui::Key::ArrowUp, egui::Key::W);
        let down = Self::poll_key_pair(ctx, &mut self.down_next, egui::Key::ArrowDown, egui::Key::S);
        match (up, down) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        }
    }

    pub fn poll_nav_horizontal(&mut self, ctx: &egui::Context) -> i32 {
        let left = Self::poll_key_pair(ctx, &mut self.left_next, egui::Key::ArrowLeft, egui::Key::A);
        let right = Self::poll_key_pair(ctx, &mut self.right_next, egui::Key::ArrowRight, egui::Key::D);
        match (left, right) {
            (true, false) => -1,
            (false, true) => 1,
            _ => 0,
        }
    }
}

pub enum CustomToolPickerResponse {
    Selected { key: String, path: PathBuf },
    Cancelled,
}

#[derive(Debug, Clone)]
pub enum HubTaskProgress {
    Progress { percent: f32, msg: String },
    Complete(String),
    Error(String),
}

pub struct LauncherHubApp {
    pub base_dir: PathBuf,
    pub config: LauncherConfig,
    pub gow3_config: Option<(PathBuf, Gow3Config)>,
    pub pcsx2_configs: HashMap<String, crate::pcsx2_config::Pcsx2Config>,
    pub ppsspp_configs: HashMap<String, crate::ppsspp_config::PpssppConfig>,
    pub running_game: Option<RunningProcessInfo>,
    /// All 6 God of War games in active sort order (shown in Library Hub).
    pub all_games: Vec<GameItem>,
    /// Subset of games currently visible on Home Shelf (ready game files + installed emulator/launcher).
    pub games: Vec<GameItem>,
    pub selected_index: usize,
    pub theme: Ps4Theme,
    pub audio: AudioEngine,
    pub game_music: crate::game_music::GameMusicLoader,
    pub music_debounce_until: Option<Instant>,
    pub music_sync_needed: bool,
    pub last_music_source_key: String,
    pub textures: TextureStore,
    pub bg_fade: BgFadeManager,
    pub settings_tab: usize,
    pub open_settings: bool,
    pub open_story: bool,
    pub open_trophies: bool,
    pub status_msg: Option<(String, bool)>,
    pub status_msg_set_at: Option<Instant>,
    pub last_seen_status_msg: Option<(String, bool)>,
    pub popup_modal: Option<crate::ps4_ui::PopupModal>,
    pub open_exit_confirm: bool,
    pub exit_confirm_focus_yes: usize,
    pub should_exit: bool,
    pub initial_display_mode_applied: bool,
    pub pending_display_mode_sync: bool,
    pub pending_fullscreen_restore_until: Option<Instant>,
    pub last_fullscreen_restore_attempt: Option<Instant>,
    pub was_window_focused: bool,
    // Smooth animation states
    pub start_time: Instant,
    pub anim_scroll_x: f32,
    pub current_card_scale: Vec<f32>,
    pub game_transition: crate::ps4_ui::GameTransitionAnim,
    pub startup_intro: crate::ps4_ui::StartupIntroAnim,
    pub factory_reset_confirm: crate::ps4_ui::FactoryResetModalStep,
    pub factory_reset_anim: crate::ps4_ui::FactoryResetAnim,
    pub initial_setup: crate::ps4_ui::InitialSetupWizardState,
    pub home_tour: crate::ps4_ui::HomeTourState,

    // Top Hub Management & Utility Drawer
    pub top_hub_open: bool,
    pub anim_top_hub_progress: f32,
    pub top_hub_focus_idx: usize,
    pub top_hub_focus_col: usize,
    pub top_hub_down_arm_guard: bool,
    pub top_hub_up_arm_guard: bool,

    // Dedicated Launcher Settings Drawer (Card 2) & Background Theme Preview Studio
    pub launcher_settings_open: bool,
    pub anim_launcher_settings_progress: f32,
    pub launcher_settings_focus_idx: usize,
    pub launcher_settings_focus_col: usize,
    pub avatar_crop_modal: crate::ps4_ui::AvatarCropModalState,
    pub image_crop_modal: crate::ps4_ui::ImageCropModalState,
    pub bg_theme_modal: crate::ps4_ui::BackgroundThemeModalState,

    pub last_frame_instant: Instant,
    pub ui_dialog_tx: std::sync::mpsc::Sender<UiDialogAction>,
    pub ui_dialog_rx: std::sync::mpsc::Receiver<UiDialogAction>,
    pub kb_repeat: KeyboardNavRepeat,
    pub last_scroll_time: Instant,

    // PS4 Game Hub & Integrated Services
    pub hardware: HardwareProfile,
    pub discord_rpc: DiscordRpcService,
    pub shader_splash: ShaderSplashState,
    pub mods_config: ModsConfig,
    pub installed_mods: Vec<InstalledMod>,
    pub available_emulators: HashMap<String, String>,
    pub hub_open: bool,
    pub anim_hub_progress: f32,
    pub hub_tab: usize,
    pub hub_focus_pane: HubFocusPane,
    pub hub_content_focus_idx: usize,
    pub hub_content_focus_col: usize,
    pub listening_key_target: Option<String>,
    pub import_in_progress: bool,
    pub import_source_path: Option<PathBuf>,
    pub import_rx: Option<std::sync::mpsc::Receiver<Result<(usize, usize), String>>>,
    pub pending_launch_game: Option<usize>,

    // Gamepad & Requirements Hub additions
    pub gamepad: crate::gamepad::GamepadManager,
    pub library_hub_open: bool,
    pub anim_library_hub_progress: f32,
    pub library_entry_timer: f32,
    pub library_card_anim: crate::ps4_ui::LibraryCardLaunchAnim,
    pub library_filter: crate::ps4_ui::LibraryFilterMode,
    pub library_selected_item: usize,
    pub library_header_focus: Option<usize>,
    pub library_setup_game_id: Option<String>,
    pub library_modal_focus_row: usize,
    pub library_modal_focus_col: usize,
    pub library_bg_fade: BgFadeManager,
    pub requirements_hub_open: bool,
    pub anim_requirements_hub_progress: f32,
    pub requirements_selected_item: usize,
    pub requirements_category: usize,
    pub requirements_focus_pane: HubFocusPane,
    pub requirements_content_focus_col: usize,
    pub dependency_tx: std::sync::mpsc::Sender<Result<String, String>>,
    pub dependency_rx: std::sync::mpsc::Receiver<Result<String, String>>,
    pub pkg_guide_tx: std::sync::mpsc::Sender<crate::dependency_manager::PackageInstallOutcome>,
    pub pkg_guide_rx: std::sync::mpsc::Receiver<crate::dependency_manager::PackageInstallOutcome>,
    pub custom_tool_tx: std::sync::mpsc::Sender<CustomToolPickerResponse>,
    pub custom_tool_rx: std::sync::mpsc::Receiver<CustomToolPickerResponse>,
    pub backup_tx: std::sync::mpsc::Sender<Result<crate::save_backup::BackupReport, String>>,
    pub backup_rx: std::sync::mpsc::Receiver<Result<crate::save_backup::BackupReport, String>>,
    pub backup_task_active: bool,
    pub backup_task_name: String,
    pub dependency_task_active: bool,
    pub dependency_task_name: String,
    pub requirements_cache: crate::dependency_manager::RequirementsStatusCache,

    // PS4 Trophy System
    pub trophy_manager: std::sync::Arc<std::sync::Mutex<crate::trophy::TrophyManager>>,
    #[allow(dead_code)]
    pub trophy_watcher: Option<crate::trophy::TrophyWatcherService>,

    // Direct Path Linking & Validation Service
    pub file_picker_tx: std::sync::mpsc::Sender<FilePickerResponse>,
    pub file_picker_rx: std::sync::mpsc::Receiver<FilePickerResponse>,

    // Unified BIOS & Firmware Hub Drawer
    pub bios_hub_open: bool,
    pub anim_bios_hub_progress: f32,
    pub open_bios_firmware_modal: bool,
    pub bios_firmware_tab: usize,
    pub bios_focus_pane: HubFocusPane,
    pub bios_content_focus_idx: usize,
    pub bios_content_focus_col: usize,
    pub pcsx2_bios_dir: PathBuf,
    pub pcsx2_bios_list: Vec<crate::bios_firmware_manager::Pcsx2BiosItem>,
    pub last_bios_scan_time: Instant,
    pub pcsx2_fast_boot: bool,
    pub ps3_firmware_info: crate::bios_firmware_manager::Ps3FirmwareInfo,
    pub selected_ps3_pup_path: Option<PathBuf>,
    pub fw_task_active: bool,
    pub fw_task_name: String,
    pub fw_progress_pct: f32,
    pub fw_task_msg: String,
    pub fw_task_tx: std::sync::mpsc::Sender<HubTaskProgress>,
    pub fw_task_rx: std::sync::mpsc::Receiver<HubTaskProgress>,

    // God of War: Ascension RPCS3 Deep Integration
    pub ascension_sfo: Option<crate::param_sfo::ParamSfo>,
    pub ascension_rpcs3_cfg: crate::rpcs3_config::Rpcs3GameConfig,
    pub ascension_patches: Vec<crate::rpcs3_config::Rpcs3PatchItem>,
    pub ascension_update_info: Option<crate::rpcs3_config::GameUpdateInfo>,
    pub ascension_checking_update: bool,
    pub ascension_update_status: Option<String>,
    pub pkg_download_active: bool,
    pub pkg_progress_pct: f32,
    pub pkg_task_msg: String,
    pub pkg_task_tx: std::sync::mpsc::Sender<HubTaskProgress>,
    pub pkg_task_rx: std::sync::mpsc::Receiver<HubTaskProgress>,
    pub ascension_update_rx: Option<std::sync::mpsc::Receiver<Result<crate::rpcs3_config::GameUpdateInfo, String>>>,
}

impl LauncherHubApp {
    pub fn new(cc: &eframe::CreationContext<'_>, base_dir: PathBuf) -> Self {
        let config = LauncherConfig::load(&base_dir);
        let all_games = GameItem::sorted_catalog(config.game_sort_mode, &config.per_game_stats);
        let games = all_games.clone();
        let mut textures = TextureStore::new(&cc.egui_ctx, &base_dir);
        if !config.user_avatar_path.is_empty() {
            let p = Path::new(&config.user_avatar_path);
            if p.is_file() {
                textures.reload_avatar(&cc.egui_ctx, p);
            }
        }
        if !config.background_theme.custom_image_path.trim().is_empty() {
            let p = Path::new(&config.background_theme.custom_image_path);
            if p.is_file() {
                textures.reload_custom_bg(&cc.egui_ctx, p);
            }
        }

        // Ensure RPCS3 configuration is safe from excessive VRAM limits and corrupted cache
        crate::rpcs3_config::Ps3UpdateEngine::ensure_rpcs3_memory_safety();

        // Load God of War 3 external config for direct sync
        let (gow3_dir, gow3_cfg) = Gow3Config::locate_and_load(&base_dir);
        let gow3_config = gow3_dir.map(|d| (d, gow3_cfg));

        // Start directly on "Güncellemeleri Denetle" (Index 0) by default, or via env
        let selected_index = if let Ok(s) = std::env::var("SELECT_INDEX") {
            s.parse::<usize>().unwrap_or(0)
        } else {
            0
        };
        let open_settings = std::env::var("OPEN_SETTINGS").is_ok();
        let settings_tab = if let Ok(s) = std::env::var("SETTINGS_TAB") {
            s.parse::<usize>().unwrap_or(0)
        } else {
            0
        };
        let startup_intro = crate::ps4_ui::StartupIntroAnim::new(config.startup_intro_enabled);
        let initial_setup = crate::ps4_ui::InitialSetupWizardState {
            active: !config.first_run_completed,
            step: 0,
            focus_idx: 0,
            focus_col: 0,
        };
        let home_tour = crate::ps4_ui::HomeTourState::default();
        let bg_fade = if startup_intro.full_boot_mode {
            BgFadeManager::new(0)
        } else {
            BgFadeManager::new(selected_index)
        };

        let mut audio = AudioEngine::new_with_autoplay(
            base_dir.clone(),
            config.sound_effects_enabled,
            config.music_enabled,
            config.sfx_volume,
            config.music_volume,
            !startup_intro.full_boot_mode,
        );

        // Ensure menu BGM does NOT play during the black logo/legal boot screens;
        // when logo/legal intro is disabled, BGM starts right away on the main screen.
        if audio.music_enabled && !startup_intro.full_boot_mode {
            audio.play_calm_menu();
        }

        let total_items = all_games.len() + SYSTEM_CARD_COUNT + 1; // System(0..3) + Games + Library(last)
        // Start all cards uniform so the startup CardIntro grows all cards equally before popping the selected card!
        let current_card_scale = vec![0.90; total_items];

        let hardware = HardwareProfile::detect();
        let discord_rpc = DiscordRpcService::new();
        let shader_splash = ShaderSplashState::new();
        let mut mods_config = ModsConfig::load(&base_dir);
        if let Some((_, ref cfg)) = gow3_config {
            if !cfg.disabled_mods.is_empty() && mods_config.disabled.is_empty() {
                mods_config.disabled = cfg.disabled_mods.clone();
            }
        }
        let installed_mods = scan_installed_mods(&base_dir, &mods_config.disabled);
        let available_emulators = scan_available_emulators();

        let mut pcsx2_configs = HashMap::new();
        for gid in &["gow1", "gow2"] {
            let (_, pcfg) = crate::pcsx2_config::Pcsx2Config::locate_and_load(gid);
            pcsx2_configs.insert(gid.to_string(), pcfg);
        }

        let mut ppsspp_configs = HashMap::new();
        for gid in &["gow_coo", "gow_gos"] {
            let (_, pcfg) = crate::ppsspp_config::PpssppConfig::locate_and_load(gid);
            ppsspp_configs.insert(gid.to_string(), pcfg);
        }

        let hub_open = std::env::var("OPEN_HUB").is_ok();
        let top_hub_open = std::env::var("OPEN_TOP_HUB").is_ok();
        let hub_tab = if let Ok(s) = std::env::var("HUB_TAB") {
            s.parse::<usize>().unwrap_or(0)
        } else {
            0
        };

        let gamepad = crate::gamepad::GamepadManager::new(config.controller_prompt_mode);
        let (dependency_tx, dependency_rx) = std::sync::mpsc::channel();
        let (pkg_guide_tx, pkg_guide_rx) = std::sync::mpsc::channel();
        let (custom_tool_tx, custom_tool_rx) = std::sync::mpsc::channel();
        let (backup_tx, backup_rx) = std::sync::mpsc::channel();
        let (file_picker_tx, file_picker_rx) = std::sync::mpsc::channel();
        let (ui_dialog_tx, ui_dialog_rx) = std::sync::mpsc::channel();
        let bios_open = std::env::var("OPEN_BIOS").is_ok() || (selected_index == 1 && std::env::var("OPEN_HUB").is_ok());
        let req_open = std::env::var("OPEN_REQUIREMENTS").is_ok() || (selected_index == 3 && std::env::var("OPEN_HUB").is_ok());

        let trophy_manager = std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&base_dir)));
        let trophy_watcher = Some(crate::trophy::TrophyWatcherService::start(
            base_dir.clone(),
            trophy_manager.clone(),
            "tr".to_string(),
        ));

        let pcsx2_bios_dir = crate::bios_firmware_manager::BiosFirmwareManager::get_pcsx2_bios_dir();
        let pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&pcsx2_bios_dir);
        let pcsx2_fast_boot = crate::bios_firmware_manager::BiosFirmwareManager::is_fast_boot_enabled();
        let ps3_firmware_info = crate::bios_firmware_manager::BiosFirmwareManager::detect_ps3_firmware();
        let (fw_task_tx, fw_task_rx) = std::sync::mpsc::channel();
        let (pkg_task_tx, pkg_task_rx) = std::sync::mpsc::channel();

        let gow_a_path = config.games.get("gow_a").map(|g| g.game_path.as_str()).unwrap_or("");
        let (ascension_sfo, ascension_rpcs3_cfg, ascension_patches) = Self::load_ascension_data(gow_a_path);

        let mut requirements_cache = crate::dependency_manager::RequirementsStatusCache::new(&base_dir);
        requirements_cache.refresh_with_custom(&base_dir, &config.custom_tool_bins);
        let initial_bg_theme = config.background_theme.clone();

        let mut app = Self {
            base_dir: base_dir.clone(),
            config,
            gow3_config,
            pcsx2_configs,
            ppsspp_configs,
            running_game: None,
            all_games,
            games,
            selected_index,
            theme: Ps4Theme::default(),
            audio,
            game_music: crate::game_music::GameMusicLoader::new(),
            music_debounce_until: if selected_index >= SYSTEM_CARD_COUNT {
                Some(Instant::now())
            } else {
                None
            },
            music_sync_needed: selected_index >= SYSTEM_CARD_COUNT,
            last_music_source_key: String::new(),
            textures,
            bg_fade,
            settings_tab,
            open_settings,
            open_story: false,
            open_trophies: false,
            status_msg: None,
            status_msg_set_at: None,
            last_seen_status_msg: None,
            popup_modal: None,
            open_exit_confirm: false,
            exit_confirm_focus_yes: 1,
            should_exit: false,
            start_time: Instant::now(),
            anim_scroll_x: 0.0,
            current_card_scale,
            top_hub_open,
            anim_top_hub_progress: if top_hub_open { 1.0 } else { 0.0 },
            top_hub_focus_idx: 0,
            top_hub_focus_col: 0,
            top_hub_down_arm_guard: false,
            top_hub_up_arm_guard: false,
            launcher_settings_open: selected_index == 2 && std::env::var("OPEN_LAUNCHER_SETTINGS").is_ok(),
            anim_launcher_settings_progress: if selected_index == 2 && std::env::var("OPEN_LAUNCHER_SETTINGS").is_ok() { 1.0 } else { 0.0 },
            launcher_settings_focus_idx: 0,
            launcher_settings_focus_col: 0,
            avatar_crop_modal: crate::ps4_ui::AvatarCropModalState::default(),
            image_crop_modal: crate::ps4_ui::ImageCropModalState::default(),
            bg_theme_modal: crate::ps4_ui::BackgroundThemeModalState {
                draft: initial_bg_theme,
                ..Default::default()
            },
            last_frame_instant: Instant::now(),
            ui_dialog_tx,
            ui_dialog_rx,
            kb_repeat: KeyboardNavRepeat::new(),
            last_scroll_time: Instant::now(),

            hardware,
            discord_rpc,
            shader_splash,
            mods_config,
            installed_mods,
            available_emulators,
            hub_open,
            anim_hub_progress: if hub_open { 1.0 } else { 0.0 },
            hub_tab,
            hub_focus_pane: if std::env::var("HUB_PANE").map(|s| s == "1" || s == "right").unwrap_or(false) { HubFocusPane::RightContent } else { HubFocusPane::LeftTabs },
            hub_content_focus_idx: std::env::var("HUB_IDX").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            hub_content_focus_col: std::env::var("HUB_COL").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            listening_key_target: None,
            initial_display_mode_applied: false,
            pending_display_mode_sync: false,
            pending_fullscreen_restore_until: None,
            last_fullscreen_restore_attempt: None,
            was_window_focused: false,
            game_transition: crate::ps4_ui::GameTransitionAnim::new(),
            startup_intro,
            factory_reset_confirm: crate::ps4_ui::FactoryResetModalStep::None,
            factory_reset_anim: crate::ps4_ui::FactoryResetAnim::new(),
            initial_setup,
            home_tour,
            import_in_progress: false,
            import_source_path: None,
            import_rx: None,
            pending_launch_game: None,

            gamepad,
            library_hub_open: std::env::var("OPEN_LIBRARY").is_ok(),
            anim_library_hub_progress: if std::env::var("OPEN_LIBRARY").is_ok() { 1.0 } else { 0.0 },
            library_entry_timer: if std::env::var("OPEN_LIBRARY").is_ok() { 1.0 } else { 0.0 },
            library_card_anim: crate::ps4_ui::LibraryCardLaunchAnim::default(),
            library_filter: crate::ps4_ui::LibraryFilterMode::All,
            library_selected_item: 0,
            library_header_focus: None,
            library_setup_game_id: None,
            library_modal_focus_row: 0,
            library_modal_focus_col: 0,
            library_bg_fade: BgFadeManager::new(SYSTEM_CARD_COUNT),
            requirements_hub_open: req_open,
            anim_requirements_hub_progress: if req_open { 1.0 } else { 0.0 },
            requirements_selected_item: std::env::var("REQ_ITEM").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            requirements_category: std::env::var("REQ_CAT").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            requirements_focus_pane: HubFocusPane::LeftTabs,
            requirements_content_focus_col: 0,
            dependency_tx,
            dependency_rx,
            pkg_guide_tx,
            pkg_guide_rx,
            custom_tool_tx,
            custom_tool_rx,
            backup_tx,
            backup_rx,
            backup_task_active: false,
            backup_task_name: String::new(),
            dependency_task_active: false,
            dependency_task_name: String::new(),
            requirements_cache,

            trophy_manager,
            trophy_watcher,

            file_picker_tx,
            file_picker_rx,

            bios_hub_open: bios_open,
            anim_bios_hub_progress: if bios_open { 1.0 } else { 0.0 },
            open_bios_firmware_modal: std::env::var("OPEN_BIOS_MODAL").is_ok(),
            bios_firmware_tab: std::env::var("BIOS_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
            bios_focus_pane: HubFocusPane::LeftTabs,
            bios_content_focus_idx: 0,
            bios_content_focus_col: 0,
            pcsx2_bios_dir,
            pcsx2_bios_list,
            last_bios_scan_time: Instant::now(),
            pcsx2_fast_boot,
            ps3_firmware_info,
            selected_ps3_pup_path: std::env::var("TEST_PUP_PATH").ok().map(PathBuf::from),
            fw_task_active: false,
            fw_task_name: String::new(),
            fw_progress_pct: 0.0,
            fw_task_msg: String::new(),
            fw_task_tx,
            fw_task_rx,

            ascension_sfo,
            ascension_rpcs3_cfg,
            ascension_patches,
            ascension_update_info: None,
            ascension_checking_update: false,
            ascension_update_status: None,
            pkg_download_active: false,
            pkg_progress_pct: 0.0,
            pkg_task_msg: String::new(),
            pkg_task_tx,
            pkg_task_rx,
            ascension_update_rx: None,
        };
        app.refresh_visible_games();
        if app.selected_index >= app.total_carousel_items() {
            app.selected_index = 0;
            app.bg_fade.set_target(0);
        }
        app.update_discord_rpc();
        app
    }

    pub fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        let m = (msg.into(), is_err);
        self.status_msg = Some(m.clone());
        self.last_seen_status_msg = Some(m);
        self.status_msg_set_at = Some(Instant::now());
    }

    pub fn show_popup(&mut self, popup: crate::ps4_ui::PopupModal) {
        self.popup_modal = Some(popup);
    }

    pub fn is_pcsx2_installed(&self) -> bool {
        crate::dependency_manager::find_custom_tool_bin(&self.config.custom_tool_bins, "pcsx2").is_some()
            || crate::platform::find_emulator_binary("pcsx2").is_some()
    }

    pub fn library_card_index(&self) -> usize {
        SYSTEM_CARD_COUNT + self.games.len()
    }

    pub fn total_carousel_items(&self) -> usize {
        SYSTEM_CARD_COUNT + self.games.len() + 1
    }

    pub fn is_library_card_selected(&self) -> bool {
        self.selected_index == self.library_card_index()
    }

    /// Checks whether the required emulator or standalone GOW3 launcher exists for `game`.
    /// Returns `Ok(tool_path_or_label)` when ready, or `Err((requirements_item_idx, turkish_error_msg))`.
    pub fn check_game_emulator_ready(&self, game: &GameItem) -> Result<String, (usize, String)> {
        let cfg = self.config.games.get(game.id).cloned().unwrap_or_default();
        match game.platform {
            crate::game::Platform::PS2 => {
                if !cfg.emulator_bin.trim().is_empty()
                    && (Path::new(&cfg.emulator_bin).is_file() || crate::platform::which_binary(&cfg.emulator_bin))
                {
                    return Ok(cfg.emulator_bin);
                }
                if let Some(p) = crate::dependency_manager::find_custom_tool_bin(&self.config.custom_tool_bins, "pcsx2")
                    .or_else(|| crate::platform::find_emulator_binary("pcsx2"))
                {
                    return Ok(p.to_string_lossy().to_string());
                }
                Err((
                    0,
                    "PCSX2 emülatörü sistemde bulunamadı!\n\nGod of War (PS2) oyunlarını açabilmek için Gereksinimler Merkezinden PCSX2'yi kurabilir veya hazır çalıştırıcı (.exe / binary) dosyanızı seçebilirsiniz.".into(),
                ))
            }
            crate::game::Platform::PSP => {
                if !cfg.emulator_bin.trim().is_empty()
                    && (Path::new(&cfg.emulator_bin).is_file() || crate::platform::which_binary(&cfg.emulator_bin))
                {
                    return Ok(cfg.emulator_bin);
                }
                if let Some(p) = crate::dependency_manager::find_custom_tool_bin(&self.config.custom_tool_bins, "ppsspp")
                    .or_else(|| crate::platform::find_emulator_binary("ppsspp"))
                {
                    return Ok(p.to_string_lossy().to_string());
                }
                Err((
                    1,
                    "PPSSPP emülatörü sistemde bulunamadı!\n\nPSP oyunlarını açabilmek için Gereksinimler Merkezinden PPSSPP'yi kurabilir veya hazır çalıştırıcı dosyanızı seçebilirsiniz.".into(),
                ))
            }
            crate::game::Platform::PS3 => {
                if !cfg.emulator_bin.trim().is_empty()
                    && (Path::new(&cfg.emulator_bin).is_file() || crate::platform::which_binary(&cfg.emulator_bin))
                {
                    return Ok(cfg.emulator_bin);
                }
                if let Some(p) = crate::dependency_manager::find_custom_tool_bin(&self.config.custom_tool_bins, "rpcs3")
                    .or_else(|| crate::platform::find_emulator_binary("rpcs3"))
                {
                    return Ok(p.to_string_lossy().to_string());
                }
                Err((
                    6,
                    "RPCS3 (PlayStation 3) emülatörü sistemde bulunamadı!\n\nGod of War: Ascension'ı açabilmek için Gereksinimler Merkezinden RPCS3'ü kurabilir veya elinizdeki dosyayı seçebilirsiniz.".into(),
                ))
            }
            crate::game::Platform::PS4 => {
                if !cfg.emulator_bin.trim().is_empty() && Path::new(&cfg.emulator_bin).is_file() {
                    return Ok(cfg.emulator_bin);
                }
                if let Some(p) = crate::dependency_manager::find_custom_tool_bin(&self.config.custom_tool_bins, "gow3_launcher")
                    .or_else(|| crate::platform::find_gow3_launcher_binary(&self.base_dir))
                {
                    return Ok(p.to_string_lossy().to_string());
                }
                Err((
                    2,
                    "God of War III Launcher (gow3-launcher) bulunamadı!\n\nOyunu açabilmek için Gereksinimler Merkezinden indirip kurabilir veya elinizdeki çalıştırıcı dosyasını seçebilirsiniz.".into(),
                ))
            }
        }
    }

    /// Rebuilds `all_games` (sorted catalog) and filters `games` (Home Shelf) to only games whose
    /// file path is valid AND required emulator/launcher exists, keeping the Library card last.
    pub fn refresh_visible_games(&mut self) {
        let was_library = self.is_library_card_selected();
        let prev_game_id = if self.selected_index >= SYSTEM_CARD_COUNT && self.selected_index < self.library_card_index() {
            self.games.get(self.selected_index - SYSTEM_CARD_COUNT).map(|g| g.id.to_string())
        } else {
            None
        };

        self.all_games = GameItem::sorted_catalog(self.config.game_sort_mode, &self.config.per_game_stats);
        self.games = self
            .all_games
            .iter()
            .filter(|g| {
                let cfg = self.config.games.get(g.id).cloned().unwrap_or_default();
                let file_ok = g.link_status(&cfg, &self.base_dir) == crate::scanner::GameLinkStatus::Ready;
                let emu_ok = self.check_game_emulator_ready(g).is_ok();
                file_ok && emu_ok
            })
            .cloned()
            .collect();

        let needed_scales = self.total_carousel_items().max(self.all_games.len() + SYSTEM_CARD_COUNT + 1);
        if self.current_card_scale.len() < needed_scales {
            self.current_card_scale.resize(needed_scales, 0.90);
        }

        if was_library {
            self.selected_index = self.library_card_index();
        } else if let Some(id) = prev_game_id {
            if let Some(pos) = self.games.iter().position(|g| g.id == id) {
                self.selected_index = pos + SYSTEM_CARD_COUNT;
            } else {
                self.selected_index = self.library_card_index();
            }
        } else if self.selected_index >= self.total_carousel_items() {
            self.selected_index = self.library_card_index();
        }
        self.bg_fade.set_target(self.selected_index);
        self.sync_library_bg_target();
    }

    pub fn is_library_game_installed(&self, game: &GameItem) -> bool {
        let cfg = self.config.games.get(game.id).cloned().unwrap_or_default();
        game.link_status(&cfg, &self.base_dir) == crate::scanner::GameLinkStatus::Ready
            && self.check_game_emulator_ready(game).is_ok()
    }

    pub fn library_filtered_games(&self) -> Vec<GameItem> {
        self.all_games
            .iter()
            .filter(|g| match self.library_filter {
                crate::ps4_ui::LibraryFilterMode::All => true,
                crate::ps4_ui::LibraryFilterMode::Installed => self.is_library_game_installed(g),
                crate::ps4_ui::LibraryFilterMode::Missing => !self.is_library_game_installed(g),
            })
            .cloned()
            .collect()
    }

    pub fn library_ready_count(&self) -> usize {
        self.all_games
            .iter()
            .filter(|g| self.is_library_game_installed(g))
            .count()
    }

    pub fn sync_library_bg_target(&mut self) {
        let filtered = self.library_filtered_games();
        if let Some(sel) = filtered.get(self.library_selected_item) {
            if let Some(all_pos) = self.all_games.iter().position(|g| g.id == sel.id) {
                self.library_bg_fade.set_target(SYSTEM_CARD_COUNT + all_pos);
                return;
            }
        }
        self.library_bg_fade.set_target(SYSTEM_CARD_COUNT);
    }

    fn apply_library_filter_preserve_selection(&mut self, next_filter: crate::ps4_ui::LibraryFilterMode) {
        let prev_gid = self
            .library_filtered_games()
            .get(self.library_selected_item)
            .map(|g| g.id);
        self.library_filter = next_filter;
        let filtered = self.library_filtered_games();
        if let Some(gid) = prev_gid {
            if let Some(pos) = filtered.iter().position(|g| g.id == gid) {
                self.library_selected_item = pos;
            } else {
                self.library_selected_item = 0;
            }
        } else {
            self.library_selected_item = 0;
        }
        self.library_entry_timer = 0.0;
        self.sync_library_bg_target();
        self.set_status(format!("Kütüphane filtresi: {}", self.library_filter.label()), false);
    }

    /// Saves a validated game path, refreshes Home Shelf visibility, and displays either:
    /// - an Error Pop-up if the required emulator/launcher is missing ("çalıştırıcı yoksa oyun da yok"), or
    /// - a two-option "Oyun Başarıyla Yüklendi" ("Tamam" / "Ana Menüye Dön") Success Pop-up!
    pub fn finalize_game_path_assignment(&mut self, game_id: &str, path: PathBuf) {
        self.config.games.entry(game_id.to_string()).or_default().game_path = path.to_string_lossy().to_string();
        crate::scanner::invalidate_link_status_cache();
        let _ = self.config.save(&self.base_dir);
        if game_id == "gow_a" {
            self.reload_ascension_metadata();
        }
        self.game_music.invalidate_game(game_id);
        self.refresh_visible_games();

        if let Some(lib_pos) = self.all_games.iter().position(|g| g.id == game_id) {
            self.library_selected_item = lib_pos;
        }

        let Some(game) = self.all_games.iter().find(|g| g.id == game_id).cloned() else {
            return;
        };

        match self.check_game_emulator_ready(&game) {
            Err((req_idx, err_msg)) => {
                self.audio.play_back();
                self.set_status(
                    format!("{} eklendi ancak çalıştırıcısı yüklü değil.", game.title),
                    true,
                );
                let mut popup = crate::ps4_ui::PopupModal::error(
                    "Çalıştırıcı / Emülatör Yüklü Değil",
                    format!(
                        "{} oyun dosyaları doğrulandı; ancak çalıştırıcı/emülatör yüklü olmadığı için Ana Menüye eklenemedi.\n\n{}",
                        game.title, err_msg
                    ),
                );
                popup.open_requirements_item = Some(req_idx);
                self.show_popup(popup);
            }
            Ok(_) => {
                self.library_setup_game_id = None;
                self.sync_selected_game_music();
                self.audio.play_confirm();
                self.set_status(format!("✓ {} başarıyla yüklendi ve Ana Menüye eklendi!", game.title), false);
                let mut popup = crate::ps4_ui::PopupModal::success(
                    "Oyun Başarıyla Yüklendi",
                    format!(
                        "{} başarıyla tanımlandı ve Ana Menüye eklendi! Artık ana ekrandan arkaplanı, müziği ve ayarlarıyla doğrudan başlatabilirsiniz.",
                        game.title
                    ),
                );
                popup.show_return_to_home = true;
                popup.return_to_home_game_id = Some(game_id.to_string());
                popup.focus_col = 1; // Highlight "Ana Menüye Dön" / allow switching with Left/Right to "Tamam"
                self.show_popup(popup);
            }
        }
    }

    pub fn open_library(&mut self) {
        self.library_hub_open = true;
        self.library_entry_timer = 0.0;
        self.library_card_anim.reset();
        self.library_header_focus = None;
        self.library_setup_game_id = None;
        self.library_modal_focus_row = 0;
        self.library_modal_focus_col = 0;
        let filtered_len = self.library_filtered_games().len();
        if filtered_len == 0 || self.library_selected_item >= filtered_len {
            self.library_selected_item = 0;
        }
        self.sync_library_bg_target();
    }

    pub fn start_library_open_transition(&mut self) {
        if self.game_transition.is_launching_or_running() || self.running_game.is_some() {
            return;
        }
        self.hub_open = false;
        self.top_hub_open = false;
        self.bios_hub_open = false;
        self.requirements_hub_open = false;
        self.launcher_settings_open = false;
        self.open_settings = false;
        self.open_story = false;
        self.open_trophies = false;
        self.open_bios_firmware_modal = false;
        self.audio.play_launch();
        self.game_transition.start_library_launch(self.library_card_index());
    }

    pub fn close_library_to_home(&mut self) {
        self.library_setup_game_id = None;
        self.library_header_focus = None;
        self.library_card_anim.reset();
        self.library_hub_open = false;
        self.anim_library_hub_progress = 0.0;
        self.game_transition.start_return();
    }

    pub fn start_library_game_modal_transition(&mut self, idx: usize) {
        if self.library_card_anim.is_animating() {
            return;
        }
        let filtered = self.library_filtered_games();
        if idx >= filtered.len() {
            return;
        }
        self.library_selected_item = idx;
        self.sync_library_bg_target();
        let gid = filtered[idx].id;
        self.audio.play_launch();
        self.library_card_anim.start(idx, gid);
    }

    pub fn return_to_home_with_game(&mut self, game_id_opt: Option<String>) {
        self.library_hub_open = false;
        self.anim_library_hub_progress = 0.0;
        self.library_card_anim.reset();
        self.library_setup_game_id = None;
        self.requirements_hub_open = false;
        self.bios_hub_open = false;
        self.launcher_settings_open = false;
        self.top_hub_open = false;
        self.hub_open = false;
        self.refresh_visible_games();
        if let Some(gid) = game_id_opt {
            if let Some(pos) = self.games.iter().position(|g| g.id == gid) {
                self.selected_index = pos + SYSTEM_CARD_COUNT;
                self.on_selection_changed();
            }
        }
        self.game_transition.start_return();
    }

    pub fn cycle_game_sort_mode(&mut self) {
        let prev_lib_gid = self
            .library_filtered_games()
            .get(self.library_selected_item)
            .map(|g| g.id);
        self.config.game_sort_mode = self.config.game_sort_mode.next();
        self.refresh_visible_games();
        if let Some(gid) = prev_lib_gid {
            let filtered = self.library_filtered_games();
            if let Some(pos) = filtered.iter().position(|g| g.id == gid) {
                self.library_selected_item = pos;
            } else {
                self.library_selected_item = 0;
            }
        }
        if self.library_hub_open {
            self.library_entry_timer = 0.0;
        }
        self.sync_library_bg_target();
        let _ = self.config.save(&self.base_dir);
        self.set_status(format!("Oyun sıralaması: {}", self.config.game_sort_mode.label()), false);
    }

    pub fn trigger_ui_dialog(&self, kind: &str) {
        let tx = self.ui_dialog_tx.clone();
        let kind = kind.to_string();
        let pcsx2_dir = self.pcsx2_bios_dir.clone();
        std::thread::spawn(move || match kind.as_str() {
            "avatar" => {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("Resim Dosyaları", &["png", "jpg", "jpeg", "webp"])
                    .set_title("Özel Profil Resmi Seç")
                    .pick_file()
                {
                    let _ = tx.send(UiDialogAction::AvatarImage(file));
                }
            }
            "custom_bg" => {
                if let Some(file) = rfd::FileDialog::new()
                    .add_filter("Arka Plan Görseli", &["png", "jpg", "jpeg", "webp"])
                    .set_title("Özel Arka Plan Görseli Seç")
                    .pick_file()
                {
                    let _ = tx.send(UiDialogAction::CustomBgImage(file));
                }
            }
            "bios_dir" => {
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("PCSX2 BIOS Klasörünü Seçin")
                    .set_directory(&pcsx2_dir)
                    .pick_folder()
                {
                    let _ = tx.send(UiDialogAction::Pcsx2BiosDir(folder));
                }
            }
            "bios_import" => {
                if let Some(file) = rfd::FileDialog::new()
                    .set_title("PCSX2 BIOS Dosyası Seçin (.bin, .rom0, .rom1)")
                    .add_filter("PS2 BIOS Dumps", &["bin", "rom0", "rom1", "erom", "gz", "zip"])
                    .pick_file()
                {
                    let _ = tx.send(UiDialogAction::Pcsx2BiosImport(file));
                }
            }
            "ps3_pup" => {
                if let Some(file) = rfd::FileDialog::new()
                    .set_title("PlayStation 3 Firmware / BIOS (.PUP) Seçin")
                    .add_filter("PS3 Firmware (*.PUP)", &["PUP", "pup"])
                    .pick_file()
                {
                    let _ = tx.send(UiDialogAction::Ps3PupFile(file));
                }
            }
            "gow3_import" => {
                if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                    let _ = tx.send(UiDialogAction::Gow3ImportDir(folder));
                }
            }
            "backup_export" => {
                let default_name = format!("gow_hub_backup_{}.zip", chrono::Local::now().format("%Y%m%d"));
                if let Some(file) = rfd::FileDialog::new()
                    .set_title("Save & Shader Yedeği Kaydet (.zip)")
                    .add_filter("ZIP Yedek Arşivi (*.zip)", &["zip"])
                    .set_file_name(&default_name)
                    .save_file()
                {
                    let final_path = if file.extension().and_then(|s| s.to_str()).map(|s| s.eq_ignore_ascii_case("zip")).unwrap_or(false) {
                        file
                    } else {
                        file.with_extension("zip")
                    };
                    let _ = tx.send(UiDialogAction::BackupExportZip(final_path));
                }
            }
            "backup_import" => {
                if let Some(file) = rfd::FileDialog::new()
                    .set_title("Save & Shader Yedeği Seç (.zip)")
                    .add_filter("ZIP Yedek Arşivi (*.zip)", &["zip"])
                    .pick_file()
                {
                    let _ = tx.send(UiDialogAction::BackupImportZip(file));
                }
            }
            _ => {}
        });
    }

    pub fn request_exit_flow(&mut self) {
        if self.config.direct_exit_enabled {
            self.should_exit = true;
        } else {
            self.top_hub_open = false;
            self.launcher_settings_open = false;
            self.open_exit_confirm = true;
            self.exit_confirm_focus_yes = 1; // Safe default on "Hayır, Devam Et"
        }
    }

    pub fn pick_custom_tool_binary(&mut self, item_idx: usize) {
        let key = match item_idx {
            0 => "pcsx2",
            1 => "ppsspp",
            2 => "gow3_launcher",
            4 => "gow3_engine",
            6 => "rpcs3",
            _ => return,
        }
        .to_string();
        let tx = self.custom_tool_tx.clone();
        std::thread::spawn(move || {
            let mut dialog = rfd::FileDialog::new()
                .set_title("Çalıştırılabilir Dosya (.exe / Binary) Seçin");
            if crate::platform::is_windows() {
                dialog = dialog.add_filter("Çalıştırılabilir Dosyalar (*.exe)", &["exe", "EXE"]);
            }
            if let Some(path) = dialog.pick_file() {
                let _ = tx.send(CustomToolPickerResponse::Selected { key, path });
            } else {
                let _ = tx.send(CustomToolPickerResponse::Cancelled);
            }
        });
    }

    pub fn apply_custom_tool_binary(&mut self, key: &str, path: &Path) {
        let path_str = path.to_string_lossy().to_string();
        self.config.custom_tool_bins.insert(key.to_string(), path_str.clone());
        match key {
            "pcsx2" => {
                for gid in ["gow1", "gow2"] {
                    self.config.games.entry(gid.to_string()).or_default().emulator_bin = path_str.clone();
                }
            }
            "ppsspp" => {
                for gid in ["gow_coo", "gow_gos"] {
                    self.config.games.entry(gid.to_string()).or_default().emulator_bin = path_str.clone();
                }
            }
            "rpcs3" => {
                self.config.games.entry("gow_a".to_string()).or_default().emulator_bin = path_str.clone();
            }
            "gow3_launcher" => {
                self.config.games.entry("gow3".to_string()).or_default().emulator_bin = path_str.clone();
            }
            _ => {}
        }
        let _ = self.config.save(&self.base_dir);
        self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
        self.refresh_visible_games();
        self.audio.play_confirm();
        let msg = format!("Özel çalıştırıcı başarıyla tanımlandı:\n{}", path.display());
        self.set_status("✓ Özel çalıştırıcı yolu kaydedildi.", false);
        self.show_popup(crate::ps4_ui::PopupModal::success("Çalıştırıcı Tanımlandı", msg));
    }

    pub fn reset_custom_tool_binary(&mut self, item_idx: usize) {
        let key = match item_idx {
            0 => "pcsx2",
            1 => "ppsspp",
            2 => "gow3_launcher",
            4 => "gow3_engine",
            6 => "rpcs3",
            _ => return,
        };
        self.config.custom_tool_bins.remove(key);
        match key {
            "pcsx2" => {
                let def = crate::platform::default_emulator_bin_str("pcsx2");
                for gid in ["gow1", "gow2"] {
                    self.config.games.entry(gid.to_string()).or_default().emulator_bin = def.clone();
                }
            }
            "ppsspp" => {
                let def = crate::platform::default_emulator_bin_str("ppsspp");
                for gid in ["gow_coo", "gow_gos"] {
                    self.config.games.entry(gid.to_string()).or_default().emulator_bin = def.clone();
                }
            }
            "rpcs3" => {
                let def = crate::platform::default_emulator_bin_str("rpcs3");
                self.config.games.entry("gow_a".to_string()).or_default().emulator_bin = def;
            }
            "gow3_launcher" => {
                self.config.games.entry("gow3".to_string()).or_default().emulator_bin.clear();
            }
            _ => {}
        }
        let _ = self.config.save(&self.base_dir);
        self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
        self.refresh_visible_games();
        self.set_status("Özel çalıştırıcı yolu sıfırlandı.", false);
    }

    fn apply_display_mode_viewport(&self, ctx: &egui::Context) {
        let want_fullscreen = self.config.display_mode == "Tam Ekran";
        Ps4Dashboard::apply_window_display_mode(ctx, want_fullscreen);
    }

    pub fn set_display_mode(&mut self, mode: &str, ctx: Option<&egui::Context>) {
        let want_fullscreen = mode == "Tam Ekran";
        self.config.display_mode = if want_fullscreen {
            "Tam Ekran".to_string()
        } else {
            "Pencereli".to_string()
        };
        let _ = self.config.save(&self.base_dir);
        self.pending_display_mode_sync = true;
        if want_fullscreen {
            self.pending_fullscreen_restore_until = Some(Instant::now() + std::time::Duration::from_millis(800));
            self.last_fullscreen_restore_attempt = None;
        } else {
            self.pending_fullscreen_restore_until = None;
            self.last_fullscreen_restore_attempt = None;
        }
        if let Some(c) = ctx {
            self.apply_display_mode_viewport(c);
            self.pending_display_mode_sync = false;
            if want_fullscreen {
                self.last_fullscreen_restore_attempt = Some(Instant::now());
            }
        }
    }

    fn arm_fullscreen_restore_after_game(&mut self, ctx: &egui::Context) {
        if self.config.display_mode == "Tam Ekran" {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            Ps4Dashboard::apply_window_display_mode(ctx, true);
            self.pending_fullscreen_restore_until = Some(Instant::now() + std::time::Duration::from_millis(1200));
            self.last_fullscreen_restore_attempt = Some(Instant::now());
            crate::log_info!("Oyun kapandı: Launcher tam ekran modu geri yükleniyor.");
        }
    }

    /// Enforces that when "Tam Ekran" is configured, the launcher NEVER drops into windowed mode.
    fn enforce_fullscreen_policy(&mut self, ctx: &egui::Context, allow_wm_fullscreen: bool) {
        if self.config.display_mode != "Tam Ekran" {
            self.pending_fullscreen_restore_until = None;
            self.was_window_focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
            return;
        }

        let (is_focused, is_fullscreen, monitor_size, inner_rect) = ctx.input(|i| {
            let vp = i.viewport();
            (
                vp.focused.unwrap_or(false),
                vp.fullscreen,
                vp.monitor_size,
                vp.inner_rect,
            )
        });

        let focus_just_returned = !self.was_window_focused && is_focused;

        if is_fullscreen == Some(true) {
            self.pending_fullscreen_restore_until = None;
        } else if is_focused && allow_wm_fullscreen {
            let cooldown_ready = self
                .last_fullscreen_restore_attempt
                .map(|t| t.elapsed() >= std::time::Duration::from_millis(250))
                .unwrap_or(true);
            if focus_just_returned || cooldown_ready {
                Ps4Dashboard::apply_window_display_mode(ctx, true);
                self.last_fullscreen_restore_attempt = Some(Instant::now());
                self.pending_fullscreen_restore_until = Some(Instant::now() + std::time::Duration::from_millis(800));
            }
        } else if !is_focused || !allow_wm_fullscreen {
            #[cfg(not(target_os = "windows"))]
            {
                let shrank_below_monitor = match (monitor_size, inner_rect) {
                    (Some(mon), Some(rect)) => {
                        rect.width() < mon.x * 0.95 || rect.height() < mon.y * 0.92
                    }
                    _ => false,
                };
                let cooldown_ready = self
                    .last_fullscreen_restore_attempt
                    .map(|t| t.elapsed() >= std::time::Duration::from_millis(400))
                    .unwrap_or(true);
                if shrank_below_monitor && cooldown_ready {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                    if let Some(mon) = monitor_size {
                        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(mon));
                    }
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                    self.last_fullscreen_restore_attempt = Some(Instant::now());
                }
            }
            #[cfg(target_os = "windows")]
            let _ = (monitor_size, inner_rect);
        }

        if let Some(until) = self.pending_fullscreen_restore_until {
            if Instant::now() >= until {
                self.pending_fullscreen_restore_until = None;
            }
        }

        self.was_window_focused = is_focused;
    }

    fn handle_keyboard_inputs(&mut self, ctx: &egui::Context) {
        // Note: Display mode only changes when explicitly selected from Top Hub settings
        // so accidental hotkeys never drop the launcher out of Fullscreen.

        // Modal Pop-up dialog navigation & dismissal
        if let Some(ref mut popup) = self.popup_modal {
            let max_col = if popup.manage_library_game_id.is_some() {
                if popup.show_return_to_home { 2 } else { 1 }
            } else if popup.show_return_to_home {
                1
            } else {
                0
            };
            if max_col > 0 {
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                    popup.focus_col = if popup.focus_col == 0 { max_col } else { popup.focus_col - 1 };
                    self.audio.play_nav();
                    return;
                }
                if ctx.input(|i| {
                    i.key_pressed(egui::Key::ArrowRight)
                        || i.key_pressed(egui::Key::D)
                        || i.key_pressed(egui::Key::Tab)
                }) {
                    popup.focus_col = (popup.focus_col + 1) % (max_col + 1);
                    self.audio.play_nav();
                    return;
                }
            }
            let confirm_pressed = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let esc_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if confirm_pressed || esc_pressed {
                let open_req = if confirm_pressed { popup.open_requirements_item } else { None };
                let home_col_idx = if popup.manage_library_game_id.is_some() { 2 } else { 1 };
                let manage_gid = if confirm_pressed && popup.focus_col == 1 {
                    popup.manage_library_game_id.clone()
                } else {
                    None
                };
                let ret_home = if confirm_pressed && popup.show_return_to_home && popup.focus_col == home_col_idx {
                    Some(popup.return_to_home_game_id.clone())
                } else {
                    None
                };
                self.popup_modal = None;
                if confirm_pressed {
                    self.audio.play_confirm();
                } else {
                    self.audio.play_back();
                }
                if let Some(gid) = manage_gid {
                    self.library_hub_open = true;
                    self.library_setup_game_id = Some(gid);
                    self.library_modal_focus_row = 0;
                    self.library_modal_focus_col = 0;
                } else if let Some(gid_opt) = ret_home {
                    self.return_to_home_with_game(gid_opt);
                } else if let Some(req_item) = open_req {
                    self.bios_hub_open = false;
                    self.top_hub_open = false;
                    self.hub_open = false;
                    self.launcher_settings_open = false;
                    self.library_hub_open = false;
                    self.library_setup_game_id = None;
                    self.requirements_hub_open = true;
                    self.requirements_selected_item = req_item;
                }
            }
            return;
        }

        // Avatar Square/Circle Crop Modal navigation (Keyboard)
        if self.avatar_crop_modal.open {
            let nav = self.kb_repeat.poll_nav_vertical(ctx);
            let horiz = self.kb_repeat.poll_nav_horizontal(ctx);
            let confirm = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            self.handle_avatar_crop_modal_nav(Some(ctx), nav, horiz, confirm, cancel);
            return;
        }

        // Pre-Preview Custom Image Crop Modal navigation (Keyboard)
        if self.image_crop_modal.open {
            let nav = self.kb_repeat.poll_nav_vertical(ctx);
            let horiz = self.kb_repeat.poll_nav_horizontal(ctx);
            let confirm = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            self.handle_image_crop_modal_nav(nav, horiz, confirm, cancel);
            return;
        }

        // Background Theme Preview Studio modal navigation (Keyboard)
        if self.bg_theme_modal.open {
            let nav = self.kb_repeat.poll_nav_vertical(ctx);
            let horiz = self.kb_repeat.poll_nav_horizontal(ctx);
            let shoulder = if ctx.input(|i| i.key_pressed(egui::Key::PageUp) || i.key_pressed(egui::Key::Q)) {
                -1
            } else if ctx.input(|i| i.key_pressed(egui::Key::PageDown) || i.key_pressed(egui::Key::E)) {
                1
            } else {
                0
            };
            let confirm = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            self.handle_bg_theme_modal_nav(Some(ctx), nav, horiz, shoulder, confirm, cancel);
            return;
        }

        // Factory Reset two-step confirmation pop-up navigation (Keyboard)
        if !matches!(self.factory_reset_confirm, crate::ps4_ui::FactoryResetModalStep::None) {
            if ctx.input(|i| {
                i.key_pressed(egui::Key::ArrowLeft)
                    || i.key_pressed(egui::Key::A)
                    || i.key_pressed(egui::Key::ArrowRight)
                    || i.key_pressed(egui::Key::D)
                    || i.key_pressed(egui::Key::Tab)
            }) {
                match self.factory_reset_confirm {
                    crate::ps4_ui::FactoryResetModalStep::Step1Checklist { ref mut focus_col }
                    | crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { ref mut focus_col } => {
                        *focus_col = 1 - *focus_col;
                        self.audio.play_nav();
                    }
                    _ => {}
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                match self.factory_reset_confirm {
                    crate::ps4_ui::FactoryResetModalStep::Step1Checklist { focus_col } => {
                        if focus_col == 0 {
                            self.audio.play_confirm();
                            self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { focus_col: 1 };
                        } else {
                            self.audio.play_back();
                            self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                        }
                    }
                    crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { focus_col } => {
                        self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                        if focus_col == 0 {
                            self.execute_factory_reset(Some(ctx));
                        } else {
                            self.audio.play_back();
                        }
                    }
                    _ => {}
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                self.audio.play_back();
            }
            return;
        }

        // First-Time Initial Setup Wizard navigation (Keyboard)
        if self.initial_setup.active {
            let typing = ctx.egui_wants_keyboard_input();
            let nav = if typing {
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                    1
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                    -1
                } else {
                    0
                }
            } else {
                self.kb_repeat.poll_nav_vertical(ctx)
            };
            let horiz = if typing {
                if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft)) {
                    -1
                } else if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight)) {
                    1
                } else {
                    0
                }
            } else {
                self.kb_repeat.poll_nav_horizontal(ctx)
            };
            let confirm = ctx.input(|i| {
                i.key_pressed(egui::Key::Enter) || (!typing && i.key_pressed(egui::Key::Space))
            });
            let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            self.handle_initial_setup_nav(Some(ctx), nav, horiz, confirm, cancel);
            return;
        }

        // Quick Home Tour navigation (Keyboard)
        if self.home_tour.active {
            let horiz = self.kb_repeat.poll_nav_horizontal(ctx);
            let confirm = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let cancel = ctx.input(|i| {
                i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)
            });
            self.handle_home_tour_nav(horiz, confirm, cancel);
            return;
        }

        // Exit Confirmation Modal navigation ("Launcher kapatılsın mı?")
        if self.open_exit_confirm {
            if ctx.input(|i| {
                i.key_pressed(egui::Key::ArrowLeft)
                    || i.key_pressed(egui::Key::A)
                    || i.key_pressed(egui::Key::ArrowRight)
                    || i.key_pressed(egui::Key::D)
                    || i.key_pressed(egui::Key::Tab)
            }) {
                self.exit_confirm_focus_yes = 1 - self.exit_confirm_focus_yes;
                self.audio.play_nav();
            } else if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                if self.exit_confirm_focus_yes == 0 {
                    self.audio.play_back();
                    self.should_exit = true;
                } else {
                    self.open_exit_confirm = false;
                    self.audio.play_back();
                }
            } else if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.open_exit_confirm = false;
                self.audio.play_back();
            }
            return;
        }

        // If listening for a key rebind target
        if let Some(target) = self.listening_key_target.clone() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.listening_key_target = None;
                self.audio.play_back();
                return;
            }

            let captured_key = ctx.input(|i| {
                for key in [
                    egui::Key::A, egui::Key::B, egui::Key::C, egui::Key::D, egui::Key::E,
                    egui::Key::F, egui::Key::G, egui::Key::H, egui::Key::I, egui::Key::J,
                    egui::Key::K, egui::Key::L, egui::Key::M, egui::Key::N, egui::Key::O,
                    egui::Key::P, egui::Key::Q, egui::Key::R, egui::Key::S, egui::Key::T,
                    egui::Key::U, egui::Key::V, egui::Key::W, egui::Key::X, egui::Key::Y,
                    egui::Key::Z, egui::Key::Num0, egui::Key::Num1, egui::Key::Num2,
                    egui::Key::Num3, egui::Key::Num4, egui::Key::Num5, egui::Key::Num6,
                    egui::Key::Num7, egui::Key::Num8, egui::Key::Num9, egui::Key::Space,
                    egui::Key::Enter, egui::Key::Tab, egui::Key::Backspace,
                    egui::Key::ArrowUp, egui::Key::ArrowDown, egui::Key::ArrowLeft, egui::Key::ArrowRight,
                ] {
                    if i.key_pressed(key) {
                        return Some(key);
                    }
                }
                None
            });

            let key_name = if let Some(k) = captured_key {
                match k {
                    egui::Key::ArrowUp => Some("up".to_string()),
                    egui::Key::ArrowDown => Some("down".to_string()),
                    egui::Key::ArrowLeft => Some("left".to_string()),
                    egui::Key::ArrowRight => Some("right".to_string()),
                    egui::Key::Space => Some("space".to_string()),
                    egui::Key::Enter => Some("enter".to_string()),
                    egui::Key::Tab => Some("tab".to_string()),
                    egui::Key::Backspace => Some("backspace".to_string()),
                    other => Some(format!("{:?}", other).to_lowercase()),
                }
            } else if ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary)) {
                Some("mouse1".to_string())
            } else if ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Secondary)) {
                Some("mouse2".to_string())
            } else if ctx.input(|i| i.pointer.button_clicked(egui::PointerButton::Middle)) {
                Some("mouse3".to_string())
            } else {
                None
            };

            if let Some(key_str) = key_name {
                if let Some(action) = target.strip_prefix("ppsspp:") {
                    let cur_id = if self.selected_index >= SYSTEM_CARD_COUNT
                        && self.selected_index - SYSTEM_CARD_COUNT < self.games.len()
                    {
                        self.games[self.selected_index - SYSTEM_CARD_COUNT].id
                    } else {
                        "gow_coo"
                    };
                    if let Some(p_cfg) = self.ppsspp_configs.get_mut(cur_id) {
                        p_cfg.controls.set_keyboard_key(action, &key_str);
                        let _ = p_cfg.save_sync(cur_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("PPSSPP tuşu '{}' -> '{}' olarak kaydedildi!", action, key_str.to_uppercase()), false));
                    }
                } else if let Some((ref target_dir, ref mut cfg)) = self.gow3_config {
                    cfg.keyboard_bindings.set_binding(&target, key_str.clone());
                    let _ = cfg.save_sync(target_dir);
                    self.audio.play_confirm();
                    self.status_msg = Some((format!("'{}' tuşu '{}' olarak atandı ve kaydedildi!", target, key_str.to_uppercase()), false));
                }
                self.listening_key_target = None;
            }
            return;
        }

        // Prevent A/W/S/D/Space from navigating drawers while typing in any TextEdit
        if ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                ctx.memory_mut(|m| m.surrender_focus(egui::Id::NULL));
            }
            return;
        }

        // If shader splash is active, cancel on Escape
        if self.shader_splash.is_active {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.shader_splash.is_active = false;
                self.pending_launch_game = None;
                self.audio.play_back();
            }
            return;
        }

        // If Library Hub (2x3 Grid or Setup Pop-up) is open
        if self.library_hub_open {
            if self.library_card_anim.is_animating() {
                return;
            }
            if self.library_setup_game_id.is_none()
                && ctx.input(|i| i.key_pressed(egui::Key::Tab) || i.key_pressed(egui::Key::F))
            {
                self.audio.play_confirm();
                self.execute_library_action(crate::ps4_ui::LibraryHubAction::BulkScanLibrary);
                return;
            }
            let nav = self.kb_repeat.poll_nav_vertical(ctx);
            let horiz = self.kb_repeat.poll_nav_horizontal(ctx);
            let confirm = ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space));
            let cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace));
            self.handle_library_hub_nav(nav, horiz, confirm, cancel);
            return;
        }

        // If Requirements Hub is open
        if self.requirements_hub_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)) {
                if self.requirements_focus_pane == HubFocusPane::RightContent {
                    self.requirements_focus_pane = HubFocusPane::LeftTabs;
                    self.audio.play_back();
                } else {
                    self.requirements_hub_open = false;
                    self.audio.play_back();
                }
                return;
            }
            match self.requirements_focus_pane {
                HubFocusPane::LeftTabs => {
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
                        if self.requirements_selected_item + 1 < 7 {
                            self.requirements_selected_item += 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        if self.requirements_selected_item > 0 {
                            self.requirements_selected_item -= 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        } else {
                            self.requirements_hub_open = false;
                            self.audio.play_back();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D) || i.key_pressed(egui::Key::Enter)) {
                        self.requirements_focus_pane = HubFocusPane::RightContent;
                        self.requirements_content_focus_col = 0;
                        self.audio.play_confirm();
                        return;
                    }
                }
                HubFocusPane::RightContent => {
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        if self.requirements_selected_item > 0 {
                            self.requirements_selected_item -= 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
                        if self.requirements_selected_item + 1 < 7 {
                            self.requirements_selected_item += 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                        if self.requirements_content_focus_col > 0 {
                            self.requirements_content_focus_col -= 1;
                            self.audio.play_nav();
                        } else {
                            self.requirements_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                        let max_c = self.requirements_max_cols(self.requirements_selected_item);
                        if self.requirements_content_focus_col + 1 < max_c {
                            self.requirements_content_focus_col += 1;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::Backspace)) {
                        self.requirements_focus_pane = HubFocusPane::LeftTabs;
                        self.audio.play_nav();
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                        self.activate_current_requirement_button();
                        return;
                    }
                }
            }
            return;
        }

        // If BIOS Hub is open
        if self.bios_hub_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)) {
                if self.bios_focus_pane == HubFocusPane::RightContent {
                    self.bios_focus_pane = HubFocusPane::LeftTabs;
                    self.audio.play_back();
                } else {
                    self.bios_hub_open = false;
                    self.audio.play_back();
                }
                return;
            }
            match self.bios_focus_pane {
                HubFocusPane::LeftTabs => {
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        self.bios_hub_open = false;
                        self.audio.play_back();
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                        if self.bios_firmware_tab > 0 {
                            self.bios_firmware_tab -= 1;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                        if self.bios_firmware_tab < 1 {
                            self.bios_firmware_tab += 1;
                            self.audio.play_nav();
                        } else {
                            self.bios_focus_pane = HubFocusPane::RightContent;
                            self.bios_content_focus_idx = 0;
                            self.bios_content_focus_col = 0;
                            self.audio.play_confirm();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S) || i.key_pressed(egui::Key::Enter)) {
                        self.bios_focus_pane = HubFocusPane::RightContent;
                        self.bios_content_focus_idx = 0;
                        self.bios_content_focus_col = 0;
                        self.audio.play_confirm();
                        return;
                    }
                }
                HubFocusPane::RightContent => {
                    let total_bios_items = if self.bios_firmware_tab == 0 {
                        3 + self.pcsx2_bios_list.len()
                    } else if self.selected_ps3_pup_path.is_some() {
                        3
                    } else {
                        2
                    };
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        if self.bios_content_focus_idx > 0 {
                            self.bios_content_focus_idx -= 1;
                            self.bios_content_focus_col = 0;
                            self.audio.play_nav();
                        } else {
                            self.bios_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
                        if self.bios_content_focus_idx + 1 < total_bios_items {
                            self.bios_content_focus_idx += 1;
                            self.bios_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                        if self.bios_content_focus_col > 0 {
                            self.bios_content_focus_col -= 1;
                            self.audio.play_nav();
                        } else {
                            self.bios_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                        let max_cols = if self.bios_firmware_tab == 0 {
                            if self.bios_content_focus_idx == 0 {
                                let default_dir = crate::bios_firmware_manager::BiosFirmwareManager::find_default_pcsx2_bios_dir();
                                if default_dir.as_ref() != Some(&self.pcsx2_bios_dir) { 3 } else { 2 }
                            } else if self.bios_content_focus_idx == self.pcsx2_bios_list.len() + 2 {
                                3 // Speedhack presets
                            } else {
                                1
                            }
                        } else if self.bios_content_focus_idx == 0 && self.selected_ps3_pup_path.is_some() {
                            2
                        } else {
                            1
                        };
                        if self.bios_content_focus_col + 1 < max_cols {
                            self.bios_content_focus_col += 1;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                        self.activate_current_bios_hub_item();
                        return;
                    }
                }
            }
            return;
        }

        // If Top Hub is open (Simplified 5-row Profile, Trophies & Shortcuts Drawer)
        if self.top_hub_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.top_hub_open = false;
                self.top_hub_down_arm_guard = false;
                self.top_hub_up_arm_guard = false;
                self.audio.play_back();
                return;
            }
            let down_held = ctx.input(|i| i.key_down(egui::Key::ArrowDown) || i.key_down(egui::Key::S));
            if !down_held {
                self.top_hub_down_arm_guard = false;
            }
            let up_held = ctx.input(|i| i.key_down(egui::Key::ArrowUp) || i.key_down(egui::Key::W));
            if !up_held {
                self.top_hub_up_arm_guard = false;
            }
            if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.down_next, egui::Key::ArrowDown, egui::Key::S) {
                self.top_hub_up_arm_guard = false;
                if self.top_hub_focus_idx < 4 {
                    self.top_hub_focus_idx += 1;
                    self.top_hub_focus_col = 0;
                    if self.top_hub_focus_idx == 4 {
                        self.top_hub_down_arm_guard = true;
                    }
                    self.audio.play_nav();
                } else if !self.top_hub_down_arm_guard {
                    // User released Down after reaching bottom row and pressed Down freshly -> close Top Hub
                    self.top_hub_open = false;
                    self.audio.play_back();
                }
                return;
            }
            let fresh_up_press = ctx.input(|i| {
                i.events.iter().any(|e| {
                    matches!(
                        e,
                        egui::Event::Key { key, pressed: true, repeat: false, .. }
                            if *key == egui::Key::ArrowUp || *key == egui::Key::W
                    )
                })
            });
            if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.up_next, egui::Key::ArrowUp, egui::Key::W) {
                self.top_hub_down_arm_guard = false;
                if self.top_hub_focus_idx > 0 {
                    self.top_hub_focus_idx -= 1;
                    self.top_hub_focus_col = 0;
                    if self.top_hub_focus_idx == 0 {
                        self.top_hub_up_arm_guard = true;
                    }
                    self.audio.play_nav();
                } else if fresh_up_press && !self.top_hub_up_arm_guard {
                    self.top_hub_open = false;
                    self.audio.play_back();
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                if self.top_hub_focus_idx == 0 || self.top_hub_focus_idx == 3 {
                    if self.top_hub_focus_col > 0 {
                        self.top_hub_focus_col -= 1;
                        self.audio.play_nav();
                    }
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                if self.top_hub_focus_idx == 0 {
                    let max_c = if !self.config.user_avatar_path.is_empty() { 2 } else { 1 };
                    if self.top_hub_focus_col + 1 < max_c {
                        self.top_hub_focus_col += 1;
                        self.audio.play_nav();
                    }
                } else if self.top_hub_focus_idx == 3 && self.top_hub_focus_col < 1 {
                    self.top_hub_focus_col = 1;
                    self.audio.play_nav();
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                self.activate_current_top_hub_item(Some(ctx));
                return;
            }
            return;
        }

        // If Dedicated Launcher Settings Drawer (Card 2) is open
        if self.launcher_settings_open {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape) || i.key_pressed(egui::Key::Backspace)) {
                self.launcher_settings_open = false;
                self.audio.play_back();
                return;
            }
            if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.down_next, egui::Key::ArrowDown, egui::Key::S) {
                if self.launcher_settings_focus_idx < 15 {
                    self.launcher_settings_focus_idx += 1;
                    self.sync_launcher_settings_col();
                    self.audio.play_nav();
                }
                return;
            }
            if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.up_next, egui::Key::ArrowUp, egui::Key::W) {
                if self.launcher_settings_focus_idx > 0 {
                    self.launcher_settings_focus_idx -= 1;
                    self.sync_launcher_settings_col();
                    self.audio.play_nav();
                } else {
                    self.launcher_settings_open = false;
                    self.audio.play_back();
                }
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                self.step_launcher_settings_horizontal(-1);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                self.step_launcher_settings_horizontal(1);
                return;
            }
            if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                self.activate_current_launcher_settings_item(Some(ctx));
                return;
            }
            return;
        }

        // If modal is open
        if self.open_settings || self.open_story || self.open_trophies || self.open_bios_firmware_modal {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.open_settings = false;
                self.open_story = false;
                self.open_trophies = false;
                self.open_bios_firmware_modal = false;
                self.audio.play_back();
            }
            return;
        }

        // If Game Hub is open (Two-Pane Navigation)
        if self.hub_open {
            match self.hub_focus_pane {
                HubFocusPane::LeftTabs => {
                    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                        crate::log_info!("Game Hub kapatıldı (Escape)");
                        self.hub_open = false;
                        self.audio.play_back();
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        if self.hub_tab > 0 {
                            self.hub_tab -= 1;
                            self.status_msg = None;
                            crate::log_info!("Game Hub sekme değiştirildi (Yukarı): tab={}", self.hub_tab);
                            self.audio.play_nav();
                        } else {
                            crate::log_info!("Game Hub kapatıldı (Sekme 0'da Yukarı/W)");
                            self.hub_open = false;
                            self.audio.play_back();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
                        let max_tabs = self.get_current_game_hub_tab_count();
                        if self.hub_tab + 1 < max_tabs {
                            self.hub_tab += 1;
                            self.status_msg = None;
                            crate::log_info!("Game Hub sekme değiştirildi (Aşağı): tab={}", self.hub_tab);
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D) || i.key_pressed(egui::Key::Enter)) {
                        self.hub_focus_pane = HubFocusPane::RightContent;
                        self.hub_content_focus_idx = 0;
                        self.hub_content_focus_col = 0;
                        self.audio.play_confirm();
                        return;
                    }
                }
                HubFocusPane::RightContent => {
                    if ctx.input(|i| i.key_pressed(egui::Key::Backspace) || i.key_pressed(egui::Key::Escape)) {
                        self.hub_focus_pane = HubFocusPane::LeftTabs;
                        self.audio.play_back();
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowUp) || i.key_pressed(egui::Key::W)) {
                        if self.hub_content_focus_idx > 0 {
                            self.hub_content_focus_idx -= 1;
                            let max_cols = self.get_current_hub_row_col_count();
                            if self.hub_content_focus_col >= max_cols {
                                self.hub_content_focus_col = max_cols.saturating_sub(1);
                            }
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
                        let count = self.get_current_hub_tab_item_count();
                        if self.hub_content_focus_idx + 1 < count {
                            self.hub_content_focus_idx += 1;
                            let max_cols = self.get_current_hub_row_col_count();
                            if self.hub_content_focus_col >= max_cols {
                                self.hub_content_focus_col = max_cols.saturating_sub(1);
                            }
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::A)) {
                        if self.is_current_row_slider() {
                            self.step_slider(-1);
                        } else if self.hub_content_focus_col > 0 {
                            self.hub_content_focus_col -= 1;
                            self.audio.play_nav();
                        } else {
                            self.hub_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_nav();
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::D)) {
                        if self.is_current_row_slider() {
                            self.step_slider(1);
                        } else {
                            let max_cols = self.get_current_hub_row_col_count();
                            if self.hub_content_focus_col + 1 < max_cols {
                                self.hub_content_focus_col += 1;
                                self.audio.play_nav();
                            }
                        }
                        return;
                    }
                    if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
                        self.activate_current_hub_item();
                        return;
                    }
                }
            }
            return;
        }

        // Quick key F3 for Unified BIOS & Firmware Hub
        if ctx.input(|i| i.key_pressed(egui::Key::F3)) {
            self.bios_hub_open = !self.bios_hub_open;
            self.audio.play_confirm();
            return;
        }

        // If on main carousel shelf:
        // Open Top Hub Drawer with Up Arrow or W
        if ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { key, pressed: true, repeat: false, .. }
                        if *key == egui::Key::ArrowUp || *key == egui::Key::W
                )
            })
        }) {
            self.top_hub_open = true;
            self.top_hub_focus_idx = 0;
            self.top_hub_focus_col = 0;
            self.top_hub_up_arm_guard = true;
            self.kb_repeat.up_next = None;
            self.last_scroll_time = Instant::now();
            self.audio.play_confirm();
            return;
        }

        // Open Game Hub, Launcher Ayarları, BIOS Hub or Requirements Hub with Down Arrow or S
        if ctx.input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::S)) {
            if self.selected_index == 1 {
                self.bios_hub_open = true;
                self.audio.play_confirm();
                return;
            } else if self.selected_index == 2 {
                self.launcher_settings_open = true;
                self.sync_launcher_settings_col();
                self.audio.play_confirm();
                return;
            } else if self.selected_index == 3 {
                self.requirements_hub_open = true;
                self.audio.play_confirm();
                return;
            } else if self.is_library_card_selected() {
                self.start_library_open_transition();
                return;
            } else if self.selected_index >= SYSTEM_CARD_COUNT {
                crate::log_info!("Aşağı yön tuşu / S basıldı: Game Hub açılıyor (Seçili Oyun İndeksi: {})", self.selected_index);
                self.hub_open = true;
                self.audio.play_confirm();
                return;
            }
        }

        let total_items = self.total_carousel_items(); // Card 0..3 System + Visible Games + Library(last)
        let old_index = self.selected_index;

        // Navigate left (smooth rate-limited repeat matching Gamepad speed)
        if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.left_next, egui::Key::ArrowLeft, egui::Key::A) {
            if self.selected_index > 0 {
                self.selected_index -= 1;
            } else {
                self.selected_index = total_items - 1;
            }
        }

        // Navigate right (smooth rate-limited repeat matching Gamepad speed)
        if KeyboardNavRepeat::poll_key_pair(ctx, &mut self.kb_repeat.right_next, egui::Key::ArrowRight, egui::Key::D) {
            if self.selected_index + 1 < total_items {
                self.selected_index += 1;
            } else {
                self.selected_index = 0;
            }
        }

        if old_index != self.selected_index {
            self.on_selection_changed();
            self.audio.play_nav();
        }

        // Play / Launch / Open on Enter or Space
        if ctx.input(|i| i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)) {
            self.launch_selected();
        }

        // Settings on F2
        if ctx.input(|i| i.key_pressed(egui::Key::F2)) {
            self.open_settings = !self.open_settings;
            self.audio.play_confirm();
        }

        // Escape respects "ESC / ○ / B ile direkt kapat" toggle
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.audio.play_back();
            self.request_exit_flow();
        }
    }

    #[allow(dead_code)]
    pub fn handle_gamepad_inputs(&mut self, actions: &[crate::gamepad::GamepadNavAction]) {
        self.handle_gamepad_inputs_with_ctx(actions, None);
    }

    pub fn handle_gamepad_inputs_with_ctx(
        &mut self,
        actions: &[crate::gamepad::GamepadNavAction],
        ctx: Option<&egui::Context>,
    ) {
        if actions.is_empty() {
            // Gamepad sticks/D-Pad released -> allow fresh Down-to-close in Top Hub
            self.top_hub_down_arm_guard = false;
            return;
        }
        for action in actions {
            if self.popup_modal.is_some() {
                match action {
                    crate::gamepad::GamepadNavAction::Left => {
                        if let Some(ref mut p) = self.popup_modal {
                            let max_col = if p.manage_library_game_id.is_some() {
                                if p.show_return_to_home { 2 } else { 1 }
                            } else if p.show_return_to_home {
                                1
                            } else {
                                0
                            };
                            if max_col > 0 {
                                p.focus_col = if p.focus_col == 0 { max_col } else { p.focus_col - 1 };
                                self.audio.play_nav();
                            }
                        }
                    }
                    crate::gamepad::GamepadNavAction::Right => {
                        if let Some(ref mut p) = self.popup_modal {
                            let max_col = if p.manage_library_game_id.is_some() {
                                if p.show_return_to_home { 2 } else { 1 }
                            } else if p.show_return_to_home {
                                1
                            } else {
                                0
                            };
                            if max_col > 0 {
                                p.focus_col = (p.focus_col + 1) % (max_col + 1);
                                self.audio.play_nav();
                            }
                        }
                    }
                    crate::gamepad::GamepadNavAction::Confirm => {
                        let (open_req, manage_gid, ret_home) = self
                            .popup_modal
                            .as_ref()
                            .map(|p| {
                                let home_col_idx = if p.manage_library_game_id.is_some() { 2 } else { 1 };
                                (
                                    p.open_requirements_item,
                                    if p.focus_col == 1 {
                                        p.manage_library_game_id.clone()
                                    } else {
                                        None
                                    },
                                    if p.show_return_to_home && p.focus_col == home_col_idx {
                                        Some(p.return_to_home_game_id.clone())
                                    } else {
                                        None
                                    },
                                )
                            })
                            .unwrap_or((None, None, None));
                        self.popup_modal = None;
                        self.audio.play_confirm();
                        if let Some(gid) = manage_gid {
                            self.library_hub_open = true;
                            self.library_setup_game_id = Some(gid);
                            self.library_modal_focus_row = 0;
                            self.library_modal_focus_col = 0;
                        } else if let Some(gid_opt) = ret_home {
                            self.return_to_home_with_game(gid_opt);
                        } else if let Some(req_item) = open_req {
                            self.bios_hub_open = false;
                            self.top_hub_open = false;
                            self.hub_open = false;
                            self.launcher_settings_open = false;
                            self.library_hub_open = false;
                            self.library_setup_game_id = None;
                            self.requirements_hub_open = true;
                            self.requirements_selected_item = req_item;
                        }
                    }
                    crate::gamepad::GamepadNavAction::Cancel => {
                        self.popup_modal = None;
                        self.audio.play_back();
                    }
                    _ => {}
                }
                continue;
            }
            if self.library_hub_open {
                if self.library_card_anim.is_animating() {
                    continue;
                }
                match action {
                    crate::gamepad::GamepadNavAction::Up => self.handle_library_hub_nav(-1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Down => self.handle_library_hub_nav(1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Left => self.handle_library_hub_nav(0, -1, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_library_hub_nav(0, 1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_library_hub_nav(0, 0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_library_hub_nav(0, 0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.avatar_crop_modal.open {
                match action {
                    crate::gamepad::GamepadNavAction::Up => self.handle_avatar_crop_modal_nav(ctx, -1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Down => self.handle_avatar_crop_modal_nav(ctx, 1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Left => self.handle_avatar_crop_modal_nav(ctx, 0, -1, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_avatar_crop_modal_nav(ctx, 0, 1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_avatar_crop_modal_nav(ctx, 0, 0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_avatar_crop_modal_nav(ctx, 0, 0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.image_crop_modal.open {
                match action {
                    crate::gamepad::GamepadNavAction::Up => self.handle_image_crop_modal_nav(-1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Down => self.handle_image_crop_modal_nav(1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Left => self.handle_image_crop_modal_nav(0, -1, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_image_crop_modal_nav(0, 1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_image_crop_modal_nav(0, 0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_image_crop_modal_nav(0, 0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.bg_theme_modal.open {
                match action {
                    crate::gamepad::GamepadNavAction::Up => self.handle_bg_theme_modal_nav(ctx, -1, 0, 0, false, false),
                    crate::gamepad::GamepadNavAction::Down => self.handle_bg_theme_modal_nav(ctx, 1, 0, 0, false, false),
                    crate::gamepad::GamepadNavAction::Left => self.handle_bg_theme_modal_nav(ctx, 0, -1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_bg_theme_modal_nav(ctx, 0, 1, 0, false, false),
                    crate::gamepad::GamepadNavAction::TabPrev => self.handle_bg_theme_modal_nav(ctx, 0, 0, -1, false, false),
                    crate::gamepad::GamepadNavAction::TabNext => self.handle_bg_theme_modal_nav(ctx, 0, 0, 1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_bg_theme_modal_nav(ctx, 0, 0, 0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_bg_theme_modal_nav(ctx, 0, 0, 0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.open_story || self.open_trophies {
                if matches!(action, crate::gamepad::GamepadNavAction::Cancel) {
                    self.open_story = false;
                    self.open_trophies = false;
                    self.audio.play_back();
                }
                continue;
            }
            if !matches!(self.factory_reset_confirm, crate::ps4_ui::FactoryResetModalStep::None) {
                match action {
                    crate::gamepad::GamepadNavAction::Left | crate::gamepad::GamepadNavAction::Right => {
                        match self.factory_reset_confirm {
                            crate::ps4_ui::FactoryResetModalStep::Step1Checklist { ref mut focus_col }
                            | crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { ref mut focus_col } => {
                                *focus_col = 1 - *focus_col;
                                self.audio.play_nav();
                            }
                            _ => {}
                        }
                    }
                    crate::gamepad::GamepadNavAction::Confirm => match self.factory_reset_confirm {
                        crate::ps4_ui::FactoryResetModalStep::Step1Checklist { focus_col } => {
                            if focus_col == 0 {
                                self.audio.play_confirm();
                                self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { focus_col: 1 };
                            } else {
                                self.audio.play_back();
                                self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                            }
                        }
                        crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { focus_col } => {
                            self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                            if focus_col == 0 {
                                self.execute_factory_reset(ctx);
                            } else {
                                self.audio.play_back();
                            }
                        }
                        _ => {}
                    },
                    crate::gamepad::GamepadNavAction::Cancel => {
                        self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::None;
                        self.audio.play_back();
                    }
                    _ => {}
                }
                continue;
            }
            if self.initial_setup.active {
                match action {
                    crate::gamepad::GamepadNavAction::Up => self.handle_initial_setup_nav(ctx, -1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Down => self.handle_initial_setup_nav(ctx, 1, 0, false, false),
                    crate::gamepad::GamepadNavAction::Left => self.handle_initial_setup_nav(ctx, 0, -1, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_initial_setup_nav(ctx, 0, 1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_initial_setup_nav(ctx, 0, 0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_initial_setup_nav(ctx, 0, 0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.home_tour.active {
                match action {
                    crate::gamepad::GamepadNavAction::Left => self.handle_home_tour_nav(-1, false, false),
                    crate::gamepad::GamepadNavAction::Right => self.handle_home_tour_nav(1, false, false),
                    crate::gamepad::GamepadNavAction::Confirm => self.handle_home_tour_nav(0, true, false),
                    crate::gamepad::GamepadNavAction::Cancel => self.handle_home_tour_nav(0, false, true),
                    _ => {}
                }
                continue;
            }
            if self.open_exit_confirm {
                match action {
                    crate::gamepad::GamepadNavAction::Left | crate::gamepad::GamepadNavAction::Right => {
                        self.exit_confirm_focus_yes = 1 - self.exit_confirm_focus_yes;
                        self.audio.play_nav();
                    }
                    crate::gamepad::GamepadNavAction::Confirm => {
                        if self.exit_confirm_focus_yes == 0 {
                            self.audio.play_back();
                            self.should_exit = true;
                        } else {
                            self.open_exit_confirm = false;
                            self.audio.play_back();
                        }
                    }
                    crate::gamepad::GamepadNavAction::Cancel => {
                        self.open_exit_confirm = false;
                        self.audio.play_back();
                    }
                    _ => {}
                }
                continue;
            }
            match action {
                crate::gamepad::GamepadNavAction::Cancel => {
                    if self.listening_key_target.is_some() {
                        self.listening_key_target = None;
                        self.audio.play_back();
                    } else if self.shader_splash.is_active {
                        self.shader_splash.is_active = false;
                        self.pending_launch_game = None;
                        self.audio.play_back();
                    } else if self.open_settings || self.open_story || self.open_trophies {
                        self.open_settings = false;
                        self.open_story = false;
                        self.open_trophies = false;
                        self.audio.play_back();
                    } else if self.top_hub_open {
                        self.top_hub_open = false;
                        self.top_hub_down_arm_guard = false;
                        self.audio.play_back();
                    } else if self.launcher_settings_open {
                        self.launcher_settings_open = false;
                        self.audio.play_back();
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::RightContent {
                            self.bios_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_back();
                        } else {
                            self.bios_hub_open = false;
                            self.audio.play_back();
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_focus_pane == HubFocusPane::RightContent {
                            self.requirements_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_back();
                        } else {
                            self.requirements_hub_open = false;
                            self.audio.play_back();
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::RightContent {
                            self.hub_focus_pane = HubFocusPane::LeftTabs;
                            self.audio.play_back();
                        } else {
                            self.hub_open = false;
                            self.audio.play_back();
                        }
                    } else {
                        self.audio.play_back();
                        self.request_exit_flow();
                    }
                }
                crate::gamepad::GamepadNavAction::Settings => {
                    self.open_settings = !self.open_settings;
                    self.audio.play_confirm();
                }
                crate::gamepad::GamepadNavAction::Secondary => {
                    if self.selected_index >= SYSTEM_CARD_COUNT {
                        self.open_story = !self.open_story;
                        self.audio.play_confirm();
                    }
                }
                crate::gamepad::GamepadNavAction::TabPrev => {
                    if self.bios_hub_open {
                        self.bios_firmware_tab = 1 - self.bios_firmware_tab;
                        self.status_msg = None;
                        self.audio.play_nav();
                    } else if self.requirements_hub_open {
                        if self.requirements_category > 0 {
                            self.requirements_category -= 1;
                        } else {
                            self.requirements_category = 3;
                        }
                        self.audio.play_nav();
                    } else if self.hub_open {
                        if self.hub_tab > 0 {
                            self.hub_tab -= 1;
                            self.hub_content_focus_idx = 0;
                            self.hub_content_focus_col = 0;
                            self.status_msg = None;
                            self.audio.play_nav();
                        }
                    } else if self.open_settings {
                        if self.settings_tab > 0 {
                            self.settings_tab -= 1;
                            self.audio.play_nav();
                        }
                    }
                }
                crate::gamepad::GamepadNavAction::TabNext => {
                    if self.bios_hub_open {
                        self.bios_firmware_tab = 1 - self.bios_firmware_tab;
                        self.status_msg = None;
                        self.audio.play_nav();
                    } else if self.requirements_hub_open {
                        self.requirements_category = (self.requirements_category + 1) % 4;
                        self.audio.play_nav();
                    } else if self.hub_open {
                        let max_tabs = self.get_current_game_hub_tab_count();
                        if self.hub_tab + 1 < max_tabs {
                            self.hub_tab += 1;
                            self.hub_content_focus_idx = 0;
                            self.hub_content_focus_col = 0;
                            self.status_msg = None;
                            self.audio.play_nav();
                        }
                    } else if self.open_settings {
                        let max_stabs = if self.get_current_game_id() == "gow3" { 4 } else { 6 };
                        if self.settings_tab + 1 < max_stabs {
                            self.settings_tab += 1;
                            self.audio.play_nav();
                        }
                    }
                }
                crate::gamepad::GamepadNavAction::Left => {
                    if self.top_hub_open {
                        if self.top_hub_focus_idx == 0 || self.top_hub_focus_idx == 3 {
                            if self.top_hub_focus_col > 0 {
                                self.top_hub_focus_col -= 1;
                                self.audio.play_nav();
                            }
                        }
                    } else if self.launcher_settings_open {
                        self.step_launcher_settings_horizontal(-1);
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::RightContent {
                            if self.bios_content_focus_col > 0 {
                                self.bios_content_focus_col -= 1;
                                self.audio.play_nav();
                            } else {
                                self.bios_focus_pane = HubFocusPane::LeftTabs;
                                self.audio.play_nav();
                            }
                        } else {
                            self.bios_firmware_tab = 1 - self.bios_firmware_tab;
                            self.status_msg = None;
                            self.audio.play_nav();
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_focus_pane == HubFocusPane::RightContent {
                            if self.requirements_content_focus_col > 0 {
                                self.requirements_content_focus_col -= 1;
                                self.audio.play_nav();
                            } else {
                                self.requirements_focus_pane = HubFocusPane::LeftTabs;
                                self.audio.play_nav();
                            }
                        } else if self.requirements_selected_item > 0 {
                            self.requirements_selected_item -= 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::RightContent {
                            if self.is_current_row_slider() {
                                self.step_slider(-1);
                            } else if self.hub_content_focus_col > 0 {
                                self.hub_content_focus_col -= 1;
                                self.audio.play_nav();
                            } else {
                                self.hub_focus_pane = HubFocusPane::LeftTabs;
                                self.audio.play_nav();
                            }
                        } else if self.hub_tab > 0 {
                            self.hub_tab -= 1;
                            self.status_msg = None;
                            self.audio.play_nav();
                        }
                    } else if self.open_settings {
                        if self.settings_tab > 0 {
                            self.settings_tab -= 1;
                            self.audio.play_nav();
                        }
                    } else if !self.top_hub_open && !self.launcher_settings_open {
                        let total_items = self.total_carousel_items();
                        if self.selected_index > 0 {
                            self.selected_index -= 1;
                        } else {
                            self.selected_index = total_items - 1;
                        }
                        self.on_selection_changed();
                        self.audio.play_nav();
                    }
                }
                crate::gamepad::GamepadNavAction::Right => {
                    if self.top_hub_open {
                        if self.top_hub_focus_idx == 0 {
                            let max_c = if !self.config.user_avatar_path.is_empty() { 2 } else { 1 };
                            if self.top_hub_focus_col + 1 < max_c {
                                self.top_hub_focus_col += 1;
                                self.audio.play_nav();
                            }
                        } else if self.top_hub_focus_idx == 3 && self.top_hub_focus_col < 1 {
                            self.top_hub_focus_col = 1;
                            self.audio.play_nav();
                        }
                    } else if self.launcher_settings_open {
                        self.step_launcher_settings_horizontal(1);
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::LeftTabs {
                            self.bios_focus_pane = HubFocusPane::RightContent;
                            self.bios_content_focus_idx = 0;
                            self.bios_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else {
                            let max_cols = if self.bios_firmware_tab == 0 {
                                if self.bios_content_focus_idx == 0 {
                                    3
                                } else if self.bios_content_focus_idx == self.pcsx2_bios_list.len() + 2 {
                                    3
                                } else {
                                    1
                                }
                            } else if self.bios_content_focus_idx == 0 && self.selected_ps3_pup_path.is_some() {
                                2
                            } else {
                                1
                            };
                            if self.bios_content_focus_col + 1 < max_cols {
                                self.bios_content_focus_col += 1;
                                self.audio.play_nav();
                            }
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_focus_pane == HubFocusPane::LeftTabs {
                            self.requirements_focus_pane = HubFocusPane::RightContent;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else {
                            let max_c = self.requirements_max_cols(self.requirements_selected_item);
                            if self.requirements_content_focus_col + 1 < max_c {
                                self.requirements_content_focus_col += 1;
                                self.audio.play_nav();
                            }
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::LeftTabs {
                            self.hub_focus_pane = HubFocusPane::RightContent;
                            self.hub_content_focus_idx = 0;
                            self.hub_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else if self.is_current_row_slider() {
                            self.step_slider(1);
                        } else {
                            let max_cols = self.get_current_hub_row_col_count();
                            if self.hub_content_focus_col + 1 < max_cols {
                                self.hub_content_focus_col += 1;
                                self.audio.play_nav();
                            }
                        }
                    } else if self.open_settings {
                        if self.settings_tab + 1 < 6 {
                            self.settings_tab += 1;
                            self.audio.play_nav();
                        }
                    } else if !self.top_hub_open && !self.launcher_settings_open {
                        let total_items = self.total_carousel_items();
                        if self.selected_index + 1 < total_items {
                            self.selected_index += 1;
                        } else {
                            self.selected_index = 0;
                        }
                        self.on_selection_changed();
                        self.audio.play_nav();
                    }
                }
                crate::gamepad::GamepadNavAction::Up => {
                    self.top_hub_down_arm_guard = false;
                    if self.top_hub_open {
                        if self.top_hub_focus_idx > 0 {
                            self.top_hub_focus_idx -= 1;
                            self.top_hub_focus_col = 0;
                            self.audio.play_nav();
                        }
                    } else if self.launcher_settings_open {
                        if self.launcher_settings_focus_idx > 0 {
                            self.launcher_settings_focus_idx -= 1;
                            self.sync_launcher_settings_col();
                            self.audio.play_nav();
                        } else {
                            self.launcher_settings_open = false;
                            self.audio.play_back();
                        }
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::RightContent {
                            if self.bios_content_focus_idx > 0 {
                                self.bios_content_focus_idx -= 1;
                                self.bios_content_focus_col = 0;
                                self.audio.play_nav();
                            }
                        } else {
                            self.bios_hub_open = false;
                            self.audio.play_back();
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_focus_pane == HubFocusPane::RightContent {
                            if self.requirements_selected_item > 0 {
                                self.requirements_selected_item -= 1;
                                self.requirements_content_focus_col = 0;
                                self.audio.play_nav();
                            }
                        } else if self.requirements_selected_item > 0 {
                            self.requirements_selected_item -= 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        } else {
                            self.requirements_hub_open = false;
                            self.audio.play_back();
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::RightContent {
                            if self.hub_content_focus_idx > 0 {
                                self.hub_content_focus_idx -= 1;
                                let max_cols = self.get_current_hub_row_col_count();
                                if self.hub_content_focus_col >= max_cols {
                                    self.hub_content_focus_col = max_cols.saturating_sub(1);
                                }
                                self.audio.play_nav();
                            }
                        } else if self.hub_tab > 0 {
                            self.hub_tab -= 1;
                            self.status_msg = None;
                            self.audio.play_nav();
                        } else {
                            self.hub_open = false;
                            self.audio.play_back();
                        }
                    } else if !self.top_hub_open && !self.open_settings {
                        self.top_hub_open = true;
                        self.top_hub_focus_idx = 0;
                        self.top_hub_focus_col = 0;
                        self.audio.play_confirm();
                    }
                }
                crate::gamepad::GamepadNavAction::Down => {
                    if self.top_hub_open {
                        if self.top_hub_focus_idx < 4 {
                            self.top_hub_focus_idx += 1;
                            self.top_hub_focus_col = 0;
                            if self.top_hub_focus_idx == 4 {
                                self.top_hub_down_arm_guard = true;
                            }
                            self.audio.play_nav();
                        } else if !self.top_hub_down_arm_guard {
                            self.top_hub_open = false;
                            self.audio.play_back();
                        }
                    } else if self.launcher_settings_open {
                        if self.launcher_settings_focus_idx < 15 {
                            self.launcher_settings_focus_idx += 1;
                            self.sync_launcher_settings_col();
                            self.audio.play_nav();
                        }
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::RightContent {
                            let max_items = if self.bios_firmware_tab == 0 {
                                self.pcsx2_bios_list.len() + 3
                            } else if self.selected_ps3_pup_path.is_some() {
                                3
                            } else {
                                2
                            };
                            if self.bios_content_focus_idx + 1 < max_items {
                                self.bios_content_focus_idx += 1;
                                self.bios_content_focus_col = 0;
                                self.audio.play_nav();
                            }
                        } else {
                            self.bios_firmware_tab = 1 - self.bios_firmware_tab;
                            self.status_msg = None;
                            self.audio.play_nav();
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_selected_item + 1 < 7 {
                            self.requirements_selected_item += 1;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_nav();
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::RightContent {
                            let count = self.get_current_hub_tab_item_count();
                            if self.hub_content_focus_idx + 1 < count {
                                self.hub_content_focus_idx += 1;
                                let max_cols = self.get_current_hub_row_col_count();
                                if self.hub_content_focus_col >= max_cols {
                                    self.hub_content_focus_col = max_cols.saturating_sub(1);
                                }
                                self.audio.play_nav();
                            }
                        } else {
                            let max_tabs = self.get_current_game_hub_tab_count();
                            if self.hub_tab + 1 < max_tabs {
                                self.hub_tab += 1;
                                self.status_msg = None;
                                self.audio.play_nav();
                            }
                        }
                    } else if !self.open_settings {
                        if self.selected_index == 1 {
                            self.bios_hub_open = true;
                            self.audio.play_confirm();
                        } else if self.selected_index == 2 {
                            self.launcher_settings_open = true;
                            self.sync_launcher_settings_col();
                            self.audio.play_confirm();
                        } else if self.selected_index == 3 {
                            self.requirements_hub_open = true;
                            self.audio.play_confirm();
                        } else if self.is_library_card_selected() {
                            self.start_library_open_transition();
                        } else if self.selected_index >= SYSTEM_CARD_COUNT {
                            self.hub_open = true;
                            self.hub_focus_pane = HubFocusPane::LeftTabs;
                            self.hub_content_focus_idx = 0;
                            self.hub_content_focus_col = 0;
                            self.audio.play_confirm();
                        }
                    }
                }
                crate::gamepad::GamepadNavAction::Confirm => {
                    if self.top_hub_open {
                        self.activate_current_top_hub_item(ctx);
                    } else if self.launcher_settings_open {
                        self.activate_current_launcher_settings_item(ctx);
                    } else if self.bios_hub_open {
                        if self.bios_focus_pane == HubFocusPane::LeftTabs {
                            self.bios_focus_pane = HubFocusPane::RightContent;
                            self.bios_content_focus_idx = 0;
                            self.bios_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else {
                            self.activate_current_bios_hub_item();
                        }
                    } else if self.requirements_hub_open {
                        if self.requirements_focus_pane == HubFocusPane::LeftTabs {
                            self.requirements_focus_pane = HubFocusPane::RightContent;
                            self.requirements_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else {
                            self.activate_current_requirement_button();
                        }
                    } else if self.hub_open {
                        if self.hub_focus_pane == HubFocusPane::LeftTabs {
                            self.hub_focus_pane = HubFocusPane::RightContent;
                            self.hub_content_focus_idx = 0;
                            self.hub_content_focus_col = 0;
                            self.audio.play_confirm();
                        } else {
                            self.activate_current_hub_item();
                        }
                    } else if !self.top_hub_open && !self.launcher_settings_open && !self.open_settings {
                        self.launch_selected();
                    }
                }
            }
        }
    }

    pub fn requirements_max_cols(&self, item_idx: usize) -> usize {
        let custom_key_opt = match item_idx {
            0 => Some("pcsx2"),
            1 => Some("ppsspp"),
            2 => Some("gow3_launcher"),
            4 => Some("gow3_engine"),
            6 => Some("rpcs3"),
            _ => None,
        };
        let has_custom = custom_key_opt
            .and_then(|k| self.config.custom_tool_bins.get(k))
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        match item_idx {
            0 | 1 | 6 => {
                let mut c = if crate::platform::is_windows() { 2 } else { 3 };
                if has_custom {
                    c += 1;
                }
                c
            }
            2 | 4 => if has_custom { 3 } else { 2 },
            _ => 1,
        }
    }

    pub fn activate_current_requirement_button(&mut self) {
        let item = self.requirements_selected_item;
        let col = self.requirements_content_focus_col;
        let custom_key_opt = match item {
            0 => Some("pcsx2"),
            1 => Some("ppsspp"),
            2 => Some("gow3_launcher"),
            4 => Some("gow3_engine"),
            6 => Some("rpcs3"),
            _ => None,
        };
        let has_custom = custom_key_opt
            .and_then(|k| self.config.custom_tool_bins.get(k))
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);

        match item {
            0 | 1 | 6 => {
                let term_col = if crate::platform::is_windows() { None } else { Some(1usize) };
                let pick_col = if crate::platform::is_windows() { 1usize } else { 2usize };
                let reset_col = pick_col + 1;
                if col == 0 {
                    self.execute_requirement_action(item);
                } else if term_col == Some(col) {
                    let tool = match item {
                        0 => "pcsx2",
                        1 => "ppsspp",
                        _ => "rpcs3",
                    };
                    let (title, summary, cmds, url) =
                        crate::dependency_manager::DependencyManager::build_linux_emulator_install_guide(tool);
                    let mut p = crate::ps4_ui::PopupModal::info(title, summary);
                    p.copy_command = Some(cmds);
                    p.open_url = Some(url.to_string());
                    self.audio.play_confirm();
                    self.show_popup(p);
                } else if col == pick_col {
                    self.audio.play_confirm();
                    self.pick_custom_tool_binary(item);
                } else if has_custom && col == reset_col {
                    self.audio.play_back();
                    self.reset_custom_tool_binary(item);
                }
            }
            2 | 4 => {
                if col == 0 {
                    self.execute_requirement_action(item);
                } else if col == 1 {
                    self.audio.play_confirm();
                    self.pick_custom_tool_binary(item);
                } else if has_custom && col == 2 {
                    self.audio.play_back();
                    self.reset_custom_tool_binary(item);
                }
            }
            _ => {
                self.execute_requirement_action(item);
            }
        }
    }

    pub fn execute_requirement_action(&mut self, item_idx: usize) {
        if self.dependency_task_active {
            return;
        }
        self.audio.play_confirm();
        match item_idx {
            0 => {
                crate::dependency_manager::DependencyManager::install_emulator_smart(
                    "pcsx2",
                    self.pkg_guide_tx.clone(),
                    self.dependency_tx.clone(),
                );
            }
            1 => {
                crate::dependency_manager::DependencyManager::install_emulator_smart(
                    "ppsspp",
                    self.pkg_guide_tx.clone(),
                    self.dependency_tx.clone(),
                );
            }
            2 => {
                self.dependency_task_active = true;
                self.dependency_task_name = "ScreamAngel GOW3 Launcher".into();
                self.set_status("GOW3 Launcher GitHub'dan indiriliyor...", false);
                crate::dependency_manager::DependencyManager::start_download_gow3_launcher(&self.base_dir, self.dependency_tx.clone());
            }
            3 => {
                self.dependency_task_active = true;
                self.dependency_task_name = "Python 3.11".into();
                self.set_status("Python 3.11 taşınabilir paketi indiriliyor...", false);
                crate::dependency_manager::DependencyManager::start_download_python(&self.base_dir, self.dependency_tx.clone());
            }
            4 => {
                self.dependency_task_active = true;
                self.dependency_task_name = "GOW3 Motoru".into();
                self.set_status("GOW3 oyun motoru indiriliyor...", false);
                crate::dependency_manager::DependencyManager::start_download_engine(&self.base_dir, self.dependency_tx.clone());
            }
            5 => {
                self.dependency_task_active = true;
                self.dependency_task_name = "Shader Paketi".into();
                self.set_status("Shader arşivi indiriliyor ve açılıyor...", false);
                crate::dependency_manager::DependencyManager::start_download_shaders(&self.base_dir, self.dependency_tx.clone());
            }
            6 => {
                crate::dependency_manager::DependencyManager::install_emulator_smart(
                    "rpcs3",
                    self.pkg_guide_tx.clone(),
                    self.dependency_tx.clone(),
                );
            }
            _ => {}
        }
    }

    pub fn on_selection_changed(&mut self) {
        self.bg_fade.set_target(self.selected_index);
        if self.selected_index >= SYSTEM_CARD_COUNT {
            let game_idx = self.selected_index - SYSTEM_CARD_COUNT;
            if let Some(game) = self.games.get(game_idx) {
                self.config.last_selected_id = game.id.to_string();
                let _ = self.config.save(&self.base_dir);
            }
        }
        self.hub_tab = 0;
        self.hub_content_focus_idx = 0;
        self.hub_content_focus_col = 0;
        // Debounce dynamic per-game music switching (150ms) so fast scrolling stays smooth
        self.music_debounce_until = Some(Instant::now() + std::time::Duration::from_millis(150));
        self.music_sync_needed = true;
        self.update_discord_rpc();
    }

    /// Resolves the active game's source ISO/folder and crossfades into its extracted in-RAM theme.
    /// Falls back cleanly to `calm_menu.ogg` for system cards or games without a linked dump.
    pub fn sync_selected_game_music(&mut self) {
        if self.running_game.is_some() {
            return;
        }

        if self.selected_index < SYSTEM_CARD_COUNT {
            self.audio.play_calm_menu();
            return;
        }

        let game_idx = self.selected_index - SYSTEM_CARD_COUNT;
        let Some(game) = self.games.get(game_idx).cloned() else {
            self.audio.play_calm_menu();
            return;
        };

        let game_path_str = self
            .config
            .games
            .get(game.id)
            .map(|c| c.game_path.as_str())
            .unwrap_or("");
        let gow3_dir_opt = self
            .gow3_config
            .as_ref()
            .filter(|(_, c)| !c.game_dir.trim().is_empty())
            .map(|(_, c)| PathBuf::from(c.game_dir.trim()));
        self.last_music_source_key = format!(
            "{}|{}|{}",
            game.id,
            game_path_str,
            self.gow3_config
                .as_ref()
                .map(|(_, c)| c.game_dir.as_str())
                .unwrap_or("")
        );

        let Some(source_path) = crate::game_music::GameMusicLoader::resolve_source_path(
            game.id,
            game.platform,
            game_path_str,
            gow3_dir_opt.as_deref(),
            &self.base_dir,
        ) else {
            self.audio.play_calm_menu();
            return;
        };

        match self
            .game_music
            .get_or_request(game.id, game.platform, &source_path, &self.base_dir)
        {
            Some(Some(wav_bytes)) => {
                self.audio.play_memory_theme(game.id, wav_bytes);
            }
            Some(None) => {
                // Dump has no extractable theme (or ffmpeg unavailable for AT3/AT9)
                self.audio.play_calm_menu();
            }
            None => {
                // Background extraction in progress; poll_completed() will switch once ready
            }
        }
    }

    pub fn update_discord_rpc(&mut self) {
        if self.running_game.is_some() {
            return;
        }

        if self.top_hub_open {
            self.discord_rpc.set_top_hub();
            return;
        }

        if self.launcher_settings_open {
            self.discord_rpc.set_special_card("Launcher Ayarları", "Ekran, Hz, Ses & Kontrolcü");
            return;
        }

        if self.bios_hub_open {
            self.discord_rpc.set_special_card("BİOS ve Firmware", "PCSX2 ve RPCS3 Çekirdek Yönetimi");
            return;
        }

        if self.requirements_hub_open {
            let (item_title, target_game, is_ready) = self.get_current_requirement_rpc_info();
            self.discord_rpc.set_requirements(&item_title, &target_game, is_ready);
            return;
        }

        if self.hub_open {
            if self.selected_index >= SYSTEM_CARD_COUNT {
                let game_idx = self.selected_index - SYSTEM_CARD_COUNT;
                if let Some(game) = self.games.get(game_idx) {
                    let tab_name = self.get_hub_tab_name(game, self.hub_tab);
                    self.discord_rpc.set_game_hub(game.id, game.title, game.platform.name(), &tab_name);
                    return;
                }
            }
        }

        if self.selected_index >= SYSTEM_CARD_COUNT {
            let game_idx = self.selected_index - SYSTEM_CARD_COUNT;
            if let Some(game) = self.games.get(game_idx) {
                self.discord_rpc.set_menu_game(game.id, game.title, game.platform.name());
            }
        } else if self.selected_index == 1 {
            self.discord_rpc.set_special_card("BİOS ve Firmware", "PCSX2 ve RPCS3 Çekirdek Yönetimi");
        } else if self.selected_index == 2 {
            self.discord_rpc.set_special_card("Launcher Ayarları", "Sistem ve Görüntü Tercihleri");
        } else if self.selected_index == 3 {
            self.discord_rpc.set_special_card("Gereksinimler", "Emülatör ve Bağımlılık Merkezi");
        } else {
            self.discord_rpc.set_special_card("Güncellemeleri Denetle", "Sistem Güncelleme Kontrolü");
        }
    }

    fn get_current_requirement_rpc_info(&self) -> (String, String, bool) {
        match self.requirements_selected_item {
            0 => (
                "PCSX2 Emülatörü".into(),
                "God of War 1 & 2".into(),
                matches!(self.requirements_cache.pcsx2, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            1 => (
                "PPSSPP Emülatörü".into(),
                "Chains of Olympus & Ghost of Sparta".into(),
                matches!(self.requirements_cache.ppsspp, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            2 => (
                "GOW3 Özel Launcher".into(),
                "God of War III Remastered".into(),
                matches!(self.requirements_cache.gow3_launcher, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            3 => (
                "Python 3.11 Ortamı".into(),
                "GOW3 Script ve Yamalar".into(),
                matches!(self.requirements_cache.python, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            4 => (
                "GOW3 Motor Kancaları".into(),
                "gow3-probe Native Yürütücü".into(),
                matches!(self.requirements_cache.engine, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            5 => (
                "Vulkan Shader Paketi".into(),
                "God of War III Remastered".into(),
                self.requirements_cache.shader_count > 100,
            ),
            6 => (
                "RPCS3 Emülatörü".into(),
                "God of War: Ascension (PS3)".into(),
                matches!(self.requirements_cache.rpcs3, crate::dependency_manager::DependencyStatus::Ready(_)),
            ),
            _ => ("Gereksinimler".into(), "God of War Collection".into(), false),
        }
    }

    fn get_hub_tab_name(&self, game: &GameItem, tab: usize) -> String {
        if game.id == "gow3" {
            match tab {
                0 => "Oyna & Donanım Profili".into(),
                1 => "Hızlı Ayarlar (Grafik & FPS)".into(),
                2 => "Gelişmiş Motor Ayarları".into(),
                3 => "Klavye Konfigürasyonu".into(),
                4 => "Hikaye & Kupalar".into(),
                5 => "Entegre Mod Yöneticisi".into(),
                _ => "Ayarlar".into(),
            }
        } else if game.platform == crate::game::Platform::PS2 {
            match tab {
                0 => "Oyna & Donanım Profili".into(),
                1 => "Hızlı Ayarlar (Grafik & Çözünürlük)".into(),
                2 => "Gelişmiş PCSX2 Ayarları".into(),
                3 => "Hikaye Özeti & Bilgi".into(),
                4 => "Başarımlar & Kupalar".into(),
                5 => "Doku Değiştirme (HD Pack)".into(),
                _ => "Ayarlar".into(),
            }
        } else if game.platform == crate::game::Platform::PSP {
            match tab {
                0 => "Oyna & Donanım Profili".into(),
                1 => "Hızlı Ayarlar (Grafik & Çözünürlük)".into(),
                2 => "Gelişmiş PPSSPP Ayarları".into(),
                3 => "PPSSPP Kontrolleri".into(),
                4 => "Hikaye & Kupalar".into(),
                5 => "Doku Değiştirme (HD Pack)".into(),
                _ => "Ayarlar".into(),
            }
        } else {
            match tab {
                0 => "Oyna & Donanım Profili".into(),
                1 => "Hızlı Ayarlar".into(),
                2 => "Gelişmiş Motor Ayarları".into(),
                3 => "Hikaye Özeti & Bilgi".into(),
                4 => "Başarımlar & Kupalar".into(),
                5 => "Sistem & Emülatör Durumu".into(),
                _ => "Ayarlar".into(),
            }
        }
    }

    pub fn confirm_avatar_crop(&mut self, ctx: Option<&egui::Context>) {
        if !self.avatar_crop_modal.open {
            return;
        }
        let dst_png = self.base_dir.join("custom_avatar.png");
        match crate::textures::TextureStore::crop_and_save_square_avatar(
            &self.avatar_crop_modal.image_path,
            &dst_png,
            self.avatar_crop_modal.crop_zoom,
            self.avatar_crop_modal.crop_offset_x,
            self.avatar_crop_modal.crop_offset_y,
        ) {
            Ok(()) => {
                self.textures.clear_avatar_preview();
                if let Some(c) = ctx {
                    let _ = self.textures.reload_avatar(c, &dst_png);
                }
                self.config.user_avatar_path = dst_png.to_string_lossy().to_string();
                if !self.initial_setup.active {
                    let _ = self.config.save(&self.base_dir);
                }
                self.avatar_crop_modal.open = false;
                self.set_status("✓ Profil fotoğrafı kare alandan yuvarlak ikona göre uygulandı!", false);
            }
            Err(err) => {
                self.textures.clear_avatar_preview();
                self.avatar_crop_modal.open = false;
                self.audio.play_back();
                self.set_status(&format!("Profil fotoğrafı kırpılamadı: {err}"), true);
            }
        }
    }

    pub fn cancel_avatar_crop(&mut self) {
        self.avatar_crop_modal.open = false;
        self.textures.clear_avatar_preview();
    }

    pub fn handle_avatar_crop_modal_nav(
        &mut self,
        ctx: Option<&egui::Context>,
        nav: i32,
        horiz: i32,
        confirm: bool,
        cancel: bool,
    ) {
        if cancel {
            self.audio.play_back();
            self.cancel_avatar_crop();
            return;
        }
        if nav != 0 {
            let idx = (self.avatar_crop_modal.focus_idx as i32 + nav).rem_euclid(4) as usize;
            self.avatar_crop_modal.focus_idx = idx;
            if idx == 3 && self.avatar_crop_modal.focus_col > 2 {
                self.avatar_crop_modal.focus_col = 0;
            }
            self.audio.play_nav();
        }
        if horiz != 0 {
            match self.avatar_crop_modal.focus_idx {
                0 => {
                    self.avatar_crop_modal.crop_zoom =
                        (self.avatar_crop_modal.crop_zoom + horiz as f32 * 0.10).clamp(1.0, 4.0);
                    self.audio.play_nav();
                }
                1 => {
                    self.avatar_crop_modal.crop_offset_x =
                        (self.avatar_crop_modal.crop_offset_x + horiz as f32 * 0.08).clamp(-1.0, 1.0);
                    self.audio.play_nav();
                }
                2 => {
                    self.avatar_crop_modal.crop_offset_y =
                        (self.avatar_crop_modal.crop_offset_y + horiz as f32 * 0.08).clamp(-1.0, 1.0);
                    self.audio.play_nav();
                }
                3 => {
                    self.avatar_crop_modal.focus_col =
                        (self.avatar_crop_modal.focus_col as i32 + horiz).rem_euclid(3) as usize;
                    self.audio.play_nav();
                }
                _ => {}
            }
        }
        if confirm {
            match self.avatar_crop_modal.focus_idx {
                0..=2 => {
                    self.audio.play_confirm();
                    self.confirm_avatar_crop(ctx);
                }
                3 => match self.avatar_crop_modal.focus_col {
                    0 => {
                        self.audio.play_confirm();
                        self.confirm_avatar_crop(ctx);
                    }
                    1 => {
                        self.audio.play_nav();
                        self.avatar_crop_modal.crop_zoom = 1.0;
                        self.avatar_crop_modal.crop_offset_x = 0.0;
                        self.avatar_crop_modal.crop_offset_y = 0.0;
                    }
                    2 => {
                        self.audio.play_back();
                        self.cancel_avatar_crop();
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    pub fn confirm_image_crop_to_preview(&mut self) {
        if !self.bg_theme_modal.open && !self.image_crop_modal.reopen_preview_on_cancel {
            self.bg_theme_modal.draft = self.config.background_theme.clone();
        }
        self.bg_theme_modal.draft.custom_image_path = self.image_crop_modal.image_path.to_string_lossy().to_string();
        self.bg_theme_modal.draft.custom_image_crop_zoom = self.image_crop_modal.crop_zoom.clamp(1.0, 3.0);
        self.bg_theme_modal.draft.custom_image_crop_offset_x = self.image_crop_modal.crop_offset_x.clamp(-1.0, 1.0);
        self.bg_theme_modal.draft.custom_image_crop_offset_y = self.image_crop_modal.crop_offset_y.clamp(-1.0, 1.0);
        self.bg_theme_modal.has_unsaved_preview_tex = true;
        self.bg_theme_modal.preview_discovery = false;
        self.bg_theme_modal.focus_idx = 2;
        self.bg_theme_modal.focus_col = 1;
        self.avatar_crop_modal.open = false;
        self.image_crop_modal.open = false;
        self.image_crop_modal.reopen_preview_on_cancel = false;
        self.bg_theme_modal.open = true;
    }

    pub fn cancel_image_crop_modal(&mut self) {
        let reopen_preview = self.image_crop_modal.reopen_preview_on_cancel;
        self.avatar_crop_modal.open = false;
        self.image_crop_modal.open = false;
        self.image_crop_modal.reopen_preview_on_cancel = false;
        if reopen_preview {
            self.bg_theme_modal.open = true;
        } else {
            self.textures.clear_custom_bg_preview();
        }
    }

    pub fn open_image_crop_for_draft(&mut self, ctx: Option<&egui::Context>) {
        let p_str = self.bg_theme_modal.draft.custom_image_path.trim().to_string();
        if p_str.is_empty() {
            return;
        }
        let path = PathBuf::from(&p_str);
        if let Some(c) = ctx {
            if self.textures.get("custom_user_bg_preview").is_none() {
                let _ = self.textures.reload_custom_bg_preview(c, &path);
            }
        }
        self.image_crop_modal.image_path = path;
        self.image_crop_modal.crop_zoom = self.bg_theme_modal.draft.custom_image_crop_zoom.clamp(1.0, 3.0);
        self.image_crop_modal.crop_offset_x = self.bg_theme_modal.draft.custom_image_crop_offset_x.clamp(-1.0, 1.0);
        self.image_crop_modal.crop_offset_y = self.bg_theme_modal.draft.custom_image_crop_offset_y.clamp(-1.0, 1.0);
        self.image_crop_modal.focus_idx = 3;
        self.image_crop_modal.focus_col = 0;
        self.image_crop_modal.reopen_preview_on_cancel = true;
        self.bg_theme_modal.open = false;
        self.image_crop_modal.open = true;
    }

    pub fn apply_and_save_bg_theme_modal(&mut self, ctx: Option<&egui::Context>) {
        self.config.background_theme = self.bg_theme_modal.draft.clone();
        if self.config.background_theme.custom_image_path.trim().is_empty() {
            self.textures.clear_custom_bg();
        } else if let Some(c) = ctx {
            let p = Path::new(&self.config.background_theme.custom_image_path);
            let _ = self.textures.reload_custom_bg(c, p);
        }
        self.textures.clear_custom_bg_preview();
        self.bg_theme_modal.has_unsaved_preview_tex = false;
        self.bg_theme_modal.open = false;
        let _ = self.config.save(&self.base_dir);
        self.set_status("✓ Arka plan ve tema ayarları başarıyla kaydedildi!", false);
    }

    pub fn cancel_bg_theme_modal(&mut self) {
        self.textures.clear_custom_bg_preview();
        self.bg_theme_modal.has_unsaved_preview_tex = false;
        self.bg_theme_modal.open = false;
    }

    pub fn handle_image_crop_modal_nav(&mut self, nav: i32, horiz: i32, confirm: bool, cancel: bool) {
        if cancel {
            self.audio.play_back();
            self.cancel_image_crop_modal();
            return;
        }
        if nav != 0 {
            let idx = (self.image_crop_modal.focus_idx as i32 + nav).rem_euclid(4) as usize;
            self.image_crop_modal.focus_idx = idx;
            if idx == 3 && self.image_crop_modal.focus_col > 2 {
                self.image_crop_modal.focus_col = 0;
            }
            self.audio.play_nav();
        }
        if horiz != 0 {
            match self.image_crop_modal.focus_idx {
                0 => {
                    self.image_crop_modal.crop_zoom =
                        (self.image_crop_modal.crop_zoom + horiz as f32 * 0.10).clamp(1.0, 3.0);
                    self.audio.play_nav();
                }
                1 => {
                    self.image_crop_modal.crop_offset_x =
                        (self.image_crop_modal.crop_offset_x + horiz as f32 * 0.08).clamp(-1.0, 1.0);
                    self.audio.play_nav();
                }
                2 => {
                    self.image_crop_modal.crop_offset_y =
                        (self.image_crop_modal.crop_offset_y + horiz as f32 * 0.08).clamp(-1.0, 1.0);
                    self.audio.play_nav();
                }
                3 => {
                    // Footer visual order left->right: [Reset(1), Cancel(2), Confirm(0)]
                    self.image_crop_modal.focus_col =
                        (self.image_crop_modal.focus_col as i32 + horiz).rem_euclid(3) as usize;
                    self.audio.play_nav();
                }
                _ => {}
            }
        }
        if confirm {
            match self.image_crop_modal.focus_idx {
                0..=2 => {
                    self.audio.play_confirm();
                    self.confirm_image_crop_to_preview();
                }
                3 => match self.image_crop_modal.focus_col {
                    0 => {
                        self.audio.play_confirm();
                        self.confirm_image_crop_to_preview();
                    }
                    1 => {
                        self.audio.play_nav();
                        self.image_crop_modal.crop_zoom = 1.0;
                        self.image_crop_modal.crop_offset_x = 0.0;
                        self.image_crop_modal.crop_offset_y = 0.0;
                    }
                    _ => {
                        self.audio.play_back();
                        self.cancel_image_crop_modal();
                    }
                },
                _ => {}
            }
        }
    }

    pub fn handle_bg_theme_modal_nav(
        &mut self,
        ctx: Option<&egui::Context>,
        nav: i32,
        horiz: i32,
        shoulder: i32,
        confirm: bool,
        cancel: bool,
    ) {
        if cancel {
            self.audio.play_back();
            self.cancel_bg_theme_modal();
            return;
        }
        if shoulder != 0 {
            self.bg_theme_modal.preview_discovery = shoulder > 0;
            self.audio.play_nav();
        }
        let max_col_for_row = |row: usize, has_img: bool| -> usize {
            match row {
                0 => 1,
                1 => crate::config::BackgroundThemeConfig::PRESETS.len(),
                2 => if has_img { 2 } else { 0 },
                8 => 2,
                _ => 0,
            }
        };
        let has_img = !self.bg_theme_modal.draft.custom_image_path.trim().is_empty();

        if nav != 0 {
            let new_row = (self.bg_theme_modal.focus_idx as i32 + nav).rem_euclid(9) as usize;
            self.bg_theme_modal.focus_idx = new_row;
            let mc = max_col_for_row(new_row, has_img);
            if self.bg_theme_modal.focus_col > mc {
                self.bg_theme_modal.focus_col = mc;
            }
            match new_row {
                1..=4 => self.bg_theme_modal.preview_discovery = false,
                5..=7 => self.bg_theme_modal.preview_discovery = true,
                0 => self.bg_theme_modal.preview_discovery = self.bg_theme_modal.focus_col == 1,
                _ => {}
            }
            self.audio.play_nav();
        }
        if horiz != 0 {
            let mc = max_col_for_row(self.bg_theme_modal.focus_idx, has_img);
            if mc > 0 {
                let n = (mc + 1) as i32;
                let new_col = (self.bg_theme_modal.focus_col as i32 + horiz).rem_euclid(n) as usize;
                self.bg_theme_modal.focus_col = new_col;
                if self.bg_theme_modal.focus_idx == 0 {
                    self.bg_theme_modal.preview_discovery = new_col == 1;
                }
                self.audio.play_nav();
            }
        }
        if confirm {
            let row = self.bg_theme_modal.focus_idx;
            let col = self.bg_theme_modal.focus_col;
            match row {
                0 => {
                    self.bg_theme_modal.preview_discovery = col == 1;
                    self.audio.play_confirm();
                }
                1 => {
                    let presets = crate::config::BackgroundThemeConfig::PRESETS;
                    if let Some(&(id, _, _, _)) = presets.get(col) {
                        self.bg_theme_modal.draft.color_preset = id.to_string();
                    } else {
                        self.bg_theme_modal.draft.color_preset = "custom_rgb".to_string();
                    }
                    self.bg_theme_modal.preview_discovery = false;
                    self.audio.play_confirm();
                }
                2 => match col {
                    0 => {
                        self.audio.play_confirm();
                        self.trigger_ui_dialog("custom_bg");
                    }
                    1 if has_img => {
                        self.audio.play_confirm();
                        self.open_image_crop_for_draft(ctx);
                    }
                    2 if has_img => {
                        self.audio.play_back();
                        self.bg_theme_modal.draft.custom_image_path.clear();
                        self.bg_theme_modal.draft.custom_image_crop_zoom = 1.0;
                        self.bg_theme_modal.draft.custom_image_crop_offset_x = 0.0;
                        self.bg_theme_modal.draft.custom_image_crop_offset_y = 0.0;
                        self.bg_theme_modal.has_unsaved_preview_tex = false;
                        self.bg_theme_modal.focus_col = 0;
                        self.textures.clear_custom_bg_preview();
                    }
                    _ => {}
                },
                3 => {
                    self.bg_theme_modal.draft.normal_waves_enabled = !self.bg_theme_modal.draft.normal_waves_enabled;
                    self.bg_theme_modal.preview_discovery = false;
                    self.audio.play_confirm();
                }
                4 => {
                    self.bg_theme_modal.draft.normal_ps_symbols_enabled = !self.bg_theme_modal.draft.normal_ps_symbols_enabled;
                    self.bg_theme_modal.preview_discovery = false;
                    self.audio.play_confirm();
                }
                5 => {
                    self.bg_theme_modal.draft.apply_image_to_discovery = !self.bg_theme_modal.draft.apply_image_to_discovery;
                    self.bg_theme_modal.preview_discovery = true;
                    self.audio.play_confirm();
                }
                6 => {
                    self.bg_theme_modal.draft.discovery_waves_enabled = !self.bg_theme_modal.draft.discovery_waves_enabled;
                    self.bg_theme_modal.preview_discovery = true;
                    self.audio.play_confirm();
                }
                7 => {
                    self.bg_theme_modal.draft.discovery_ps_symbols_enabled = !self.bg_theme_modal.draft.discovery_ps_symbols_enabled;
                    self.bg_theme_modal.preview_discovery = true;
                    self.audio.play_confirm();
                }
                8 => match col {
                    0 => {
                        self.audio.play_confirm();
                        self.apply_and_save_bg_theme_modal(ctx);
                    }
                    1 => {
                        self.audio.play_back();
                        self.bg_theme_modal.draft = crate::config::BackgroundThemeConfig::default();
                        self.bg_theme_modal.has_unsaved_preview_tex = false;
                        self.textures.clear_custom_bg_preview();
                    }
                    _ => {
                        self.audio.play_back();
                        self.cancel_bg_theme_modal();
                    }
                },
                _ => {}
            }
        }
    }

    pub fn activate_library_game_card(&mut self, idx: usize) {
        let filtered = self.library_filtered_games();
        if idx >= filtered.len() {
            return;
        }
        self.library_selected_item = idx;
        self.sync_library_bg_target();
        let game = filtered[idx].clone();
        let cfg = self.config.games.get(game.id).cloned().unwrap_or_default();
        let link_ok = game.link_status(&cfg, &self.base_dir) == crate::scanner::GameLinkStatus::Ready;
        let emu_res = self.check_game_emulator_ready(&game);

        if link_ok {
            if let Ok(tool_label) = emu_res {
                self.audio.play_confirm();
                let mut popup = crate::ps4_ui::PopupModal::success(
                    "Oyun Zaten Yüklü",
                    format!(
                        "{} ({} • {}) zaten sistemde yüklü ve Ana Menüde oynamaya hazır.\n\n📁 Oyun Konumu: {}\n⚙ Çalıştırıcı: {}",
                        game.title,
                        game.platform.badge_text(),
                        game.release_year,
                        cfg.game_path,
                        tool_label
                    ),
                );
                popup.show_return_to_home = true;
                popup.return_to_home_game_id = Some(game.id.to_string());
                popup.manage_library_game_id = Some(game.id.to_string());
                popup.focus_col = 0; // 0: Tamam, 1: Dosyayı Değiştir, 2: Ana Menüye Dön
                self.show_popup(popup);
                return;
            }
        }

        // Open dedicated Game Setup Pop-up (metadata top, file picker middle, emulator check bottom)
        self.audio.play_confirm();
        self.library_setup_game_id = Some(game.id.to_string());
        self.library_modal_focus_row = if emu_res.is_err() && link_ok { 1 } else { 0 };
        self.library_modal_focus_col = 0;
    }

    pub fn handle_library_hub_nav(&mut self, nav: i32, horiz: i32, confirm: bool, cancel: bool) {
        let filtered = self.library_filtered_games();
        let total = filtered.len();
        if total > 0 && self.library_selected_item >= total {
            self.library_selected_item = 0;
        }

        // 1. Inside per-game Library Setup Pop-up
        if let Some(gid) = self.library_setup_game_id.clone() {
            if cancel {
                self.library_setup_game_id = None;
                self.audio.play_back();
                return;
            }
            let Some(game) = self.all_games.iter().find(|g| g.id == gid).cloned() else {
                self.library_setup_game_id = None;
                return;
            };
            let cfg = self.config.games.get(game.id).cloned().unwrap_or_default();
            let has_path = !cfg.game_path.trim().is_empty();

            let row0_cols: usize = {
                let mut c: usize = 1;
                if game.id == "gow3" {
                    c += 1;
                }
                if has_path {
                    c += 1;
                }
                c
            };
            let max_cols = |row: usize| -> usize { if row == 0 { row0_cols } else { 2 } };

            if nav < 0 && self.library_modal_focus_row > 0 {
                self.library_modal_focus_row -= 1;
                self.library_modal_focus_col = self
                    .library_modal_focus_col
                    .min(max_cols(self.library_modal_focus_row).saturating_sub(1));
                self.audio.play_nav();
            } else if nav > 0 && self.library_modal_focus_row < 1 {
                self.library_modal_focus_row += 1;
                self.library_modal_focus_col = self
                    .library_modal_focus_col
                    .min(max_cols(self.library_modal_focus_row).saturating_sub(1));
                self.audio.play_nav();
            } else if horiz < 0 && self.library_modal_focus_col > 0 {
                self.library_modal_focus_col -= 1;
                self.audio.play_nav();
            } else if horiz > 0 {
                let mc = max_cols(self.library_modal_focus_row);
                if self.library_modal_focus_col + 1 < mc {
                    self.library_modal_focus_col += 1;
                    self.audio.play_nav();
                }
            } else if confirm {
                let act = if self.library_modal_focus_row == 0 {
                    match self.library_modal_focus_col {
                        0 => crate::ps4_ui::LibraryHubAction::BrowseGame(game.id.to_string()),
                        1 if game.id == "gow3" => crate::ps4_ui::LibraryHubAction::AutoScanGow3,
                        1 if has_path => crate::ps4_ui::LibraryHubAction::ResetGame(game.id.to_string()),
                        2 if game.id == "gow3" && has_path => crate::ps4_ui::LibraryHubAction::ResetGame(game.id.to_string()),
                        _ => crate::ps4_ui::LibraryHubAction::None,
                    }
                } else if self.library_modal_focus_col == 0 {
                    let req_idx = match self.check_game_emulator_ready(&game) {
                        Err((idx, _)) => idx,
                        Ok(_) => match game.platform {
                            crate::game::Platform::PS2 => 0,
                            crate::game::Platform::PSP => 1,
                            crate::game::Platform::PS4 => 2,
                            crate::game::Platform::PS3 => 6,
                        },
                    };
                    crate::ps4_ui::LibraryHubAction::OpenRequirements(req_idx)
                } else {
                    crate::ps4_ui::LibraryHubAction::CloseModal
                };
                self.execute_library_action(act);
            }
            return;
        }

        // 2. Inside 2x3 Grid or Header Action Buttons
        //    (0: Filtre, 1: Sırala, 2: Toplu Tara, 3: Ana Menüye Dön)
        if cancel {
            self.close_library_to_home();
            self.audio.play_back();
            return;
        }

        if let Some(hcol) = self.library_header_focus {
            if horiz < 0 && hcol > 0 {
                self.library_header_focus = Some(hcol - 1);
                self.audio.play_nav();
            } else if horiz > 0 && hcol < 3 {
                self.library_header_focus = Some(hcol + 1);
                self.audio.play_nav();
            } else if nav > 0 {
                self.library_header_focus = None;
                self.audio.play_nav();
            } else if confirm {
                match hcol {
                    0 => {
                        self.audio.play_confirm();
                        self.execute_library_action(crate::ps4_ui::LibraryHubAction::CycleFilter);
                    }
                    1 => {
                        self.audio.play_confirm();
                        self.execute_library_action(crate::ps4_ui::LibraryHubAction::CycleSort);
                    }
                    2 => {
                        self.library_header_focus = None;
                        self.audio.play_confirm();
                        self.execute_library_action(crate::ps4_ui::LibraryHubAction::BulkScanLibrary);
                    }
                    _ => {
                        self.library_header_focus = None;
                        self.audio.play_back();
                        self.execute_library_action(crate::ps4_ui::LibraryHubAction::CloseLibrary);
                    }
                }
            }
            return;
        }

        if total == 0 {
            if nav < 0 {
                self.library_header_focus = Some(0);
                self.audio.play_nav();
            } else if confirm {
                self.audio.play_confirm();
                self.execute_library_action(crate::ps4_ui::LibraryHubAction::ResetFilter);
            }
            return;
        }

        let cols = 3_usize;
        let idx = self.library_selected_item;
        let row = idx / cols;
        let col = idx % cols;

        if horiz < 0 && col > 0 {
            self.library_selected_item = idx - 1;
            self.sync_library_bg_target();
            self.audio.play_nav();
        } else if horiz > 0 && col + 1 < cols && idx + 1 < total {
            self.library_selected_item = idx + 1;
            self.sync_library_bg_target();
            self.audio.play_nav();
        } else if nav < 0 {
            if row > 0 {
                self.library_selected_item = idx - cols;
                self.sync_library_bg_target();
                self.audio.play_nav();
            } else {
                self.library_header_focus = Some(col.min(3));
                self.audio.play_nav();
            }
        } else if nav > 0 && idx + cols < total {
            self.library_selected_item = idx + cols;
            self.sync_library_bg_target();
            self.audio.play_nav();
        } else if confirm {
            self.start_library_game_modal_transition(self.library_selected_item);
        }
    }

    pub fn execute_library_action(&mut self, action: crate::ps4_ui::LibraryHubAction) {
        match action {
            crate::ps4_ui::LibraryHubAction::None => {}
            crate::ps4_ui::LibraryHubAction::SelectGameCard(idx) => {
                self.start_library_game_modal_transition(idx);
            }
            crate::ps4_ui::LibraryHubAction::CycleFilter => {
                self.apply_library_filter_preserve_selection(self.library_filter.next());
            }
            crate::ps4_ui::LibraryHubAction::ResetFilter => {
                self.apply_library_filter_preserve_selection(crate::ps4_ui::LibraryFilterMode::All);
            }
            crate::ps4_ui::LibraryHubAction::CycleSort => {
                self.cycle_game_sort_mode();
            }
            crate::ps4_ui::LibraryHubAction::BulkScanLibrary => {
                self.status_msg = Some(("Oyun klasörü seçilip God of War oyunları toplu taranıyor...".into(), false));
                self.trigger_bulk_folder_scan();
            }
            crate::ps4_ui::LibraryHubAction::BrowseGame(gid) => {
                self.trigger_file_picker(&gid);
            }
            crate::ps4_ui::LibraryHubAction::AutoScanGow3 => {
                self.status_msg = Some(("God of War III için sistem ve diskler taranıyor...".into(), false));
                self.trigger_gow3_autoscan();
            }
            crate::ps4_ui::LibraryHubAction::ResetGame(gid) => {
                self.reset_game_path(&gid);
            }
            crate::ps4_ui::LibraryHubAction::OpenRequirements(req_idx) => {
                self.library_setup_game_id = None;
                self.library_hub_open = false;
                self.requirements_hub_open = true;
                self.requirements_selected_item = req_idx;
            }
            crate::ps4_ui::LibraryHubAction::CloseModal => {
                self.library_setup_game_id = None;
                self.library_card_anim.reset();
                self.library_entry_timer = 0.0;
            }
            crate::ps4_ui::LibraryHubAction::CloseLibrary => {
                self.close_library_to_home();
            }
        }
    }

    pub fn trigger_bulk_folder_scan(&self) {
        let tx = self.file_picker_tx.clone();
        std::thread::spawn(move || {
            if let Some(folder) = rfd::FileDialog::new()
                .set_title("God of War Oyunlarının Bulunduğu Klasörü Seçin")
                .pick_folder()
            {
                let matches = crate::scanner::scan_directory_for_all_games(&folder);
                let _ = tx.send(FilePickerResponse::BulkScanCompleted { root: folder, matches });
            } else {
                let _ = tx.send(FilePickerResponse::Cancelled);
            }
        });
    }

    pub fn apply_bulk_scan_matches(&mut self, root: PathBuf, matches: Vec<(String, PathBuf)>) {
        if matches.is_empty() {
            self.audio.play_back();
            self.set_status("Seçilen klasörde God of War oyunu bulunamadı.", true);
            self.show_popup(crate::ps4_ui::PopupModal::info(
                "Toplu Tarama Sonucu",
                format!(
                    "Seçilen klasörde ({}) eşleşen bir God of War oyun dosyası veya dizini bulunamadı.\n\nİpucu: PS2/PSP için .iso/.cso, PS3 için PS3_GAME klasörü veya ISO, PS4 için CUSA01715 / EBOOT.BIN içeren ana klasörü seçebilirsiniz.",
                    root.display()
                ),
            ));
            return;
        }

        let mut ready_titles: Vec<String> = Vec::new();
        let mut missing_emu_titles: Vec<String> = Vec::new();
        let mut first_ready_id: Option<String> = None;

        for (gid, path) in &matches {
            self.config.games.entry(gid.clone()).or_default().game_path =
                path.to_string_lossy().to_string();
            if gid == "gow_a" {
                self.reload_ascension_metadata();
            }
            self.game_music.invalidate_game(gid);
        }
        crate::scanner::invalidate_link_status_cache();
        let _ = self.config.save(&self.base_dir);
        self.refresh_visible_games();

        for (gid, _) in &matches {
            if let Some(game) = self.all_games.iter().find(|g| g.id == gid) {
                match self.check_game_emulator_ready(game) {
                    Ok(_) => {
                        if first_ready_id.is_none() {
                            first_ready_id = Some(gid.clone());
                        }
                        ready_titles.push(format!("✅ {} ({})", game.title, game.platform.badge_text()));
                    }
                    Err(_) => {
                        missing_emu_titles.push(format!("⚠️ {} ({}) — Çalıştırıcı eksik", game.title, game.platform.badge_text()));
                    }
                }
            }
        }

        let mut lines = Vec::new();
        lines.push(format!("📂 Taranan Klasör: {}\n", root.display()));
        if !ready_titles.is_empty() {
            lines.push("Ana Menüye Eklenenler:".to_string());
            lines.extend(ready_titles.iter().cloned());
        }
        if !missing_emu_titles.is_empty() {
            if !ready_titles.is_empty() {
                lines.push(String::new());
            }
            lines.push("Dosyası Bağlandı (Çalıştırıcı Bekliyor):".to_string());
            lines.extend(missing_emu_titles.iter().cloned());
        }

        self.audio.play_confirm();
        let mut popup = if !ready_titles.is_empty() {
            crate::ps4_ui::PopupModal::success("Toplu Tarama Tamamlandı", lines.join("\n"))
        } else {
            crate::ps4_ui::PopupModal::warning("Oyunlar Bulundu (Çalıştırıcı Eksik)", lines.join("\n"))
        };
        if let Some(fid) = first_ready_id {
            popup.show_return_to_home = true;
            popup.return_to_home_game_id = Some(fid);
            popup.focus_col = 1;
        }
        self.set_status(
            format!("Toplu taramada {} oyun bulundu ({} Ana Menüye eklendi).", matches.len(), ready_titles.len()),
            false,
        );
        self.show_popup(popup);
    }

    pub fn launch_selected(&mut self) {
        if self.game_transition.is_launching_or_running() || self.running_game.is_some() {
            return;
        }

        if self.selected_index == 0 {
            // Check for Updates action
            self.audio.play_confirm();
            let msg = "Tüm God of War oyunları ve launcher güncel! (Sürüm: v0.6 — God of War Collection)".to_string();
            self.set_status(&msg, false);
            self.show_popup(crate::ps4_ui::PopupModal::success("Güncelleme Kontrolü", msg));
            return;
        }

        if self.selected_index == 1 {
            // Open BIOS & Firmware Hub
            self.bios_hub_open = true;
            self.audio.play_confirm();
            return;
        }

        if self.selected_index == 2 {
            // Open Launcher Ayarları Drawer
            self.launcher_settings_open = true;
            self.sync_launcher_settings_col();
            self.audio.play_confirm();
            return;
        }

        if self.selected_index == 3 {
            // Open Requirements Hub
            self.requirements_hub_open = true;
            self.audio.play_confirm();
            return;
        }

        if self.is_library_card_selected() {
            self.start_library_open_transition();
            return;
        }

        let game_idx = self.selected_index - SYSTEM_CARD_COUNT;
        if let Some(game) = self.games.get(game_idx).cloned() {
            let status = {
                let cfg = self.config.games.entry(game.id.to_string()).or_default();
                game.link_status(cfg, &self.base_dir)
            };

            if status != crate::scanner::GameLinkStatus::Ready {
                self.audio.play_confirm();
                self.set_status(
                    format!("{} için dosya yolu tanımlanmamış. Lütfen geçerli oyun dosyasını veya klasörünü seçin.", game.title),
                    false,
                );
                self.trigger_file_picker(game.id);
                return;
            }

            // Pre-flight check: verify required emulator / GOW3 launcher exists before running launch animation
            if let Err((req_idx, msg)) = self.check_game_emulator_ready(&game) {
                self.audio.play_back();
                self.set_status("Gerekli emülatör / çalıştırıcı bulunamadı.", true);
                let mut popup = crate::ps4_ui::PopupModal::error("Emülatör / Launcher Bulunamadı", msg);
                popup.open_requirements_item = Some(req_idx);
                self.show_popup(popup);
                return;
            }

            // Close any open drawers/modals so the card launch animation plays cleanly on the carousel
            self.hub_open = false;
            self.top_hub_open = false;
            self.bios_hub_open = false;
            self.requirements_hub_open = false;
            self.library_hub_open = false;
            self.open_settings = false;
            self.open_story = false;
            self.open_trophies = false;
            self.open_bios_firmware_modal = false;

            self.audio.play_launch();
            self.game_transition.start_launch(game_idx);
        }
    }

    pub fn execute_game_launch(&mut self, game_idx: usize) {
        if let Some(game) = self.games.get(game_idx).cloned() {
            if game.id == "gow_a" {
                crate::rpcs3_config::Ps3UpdateEngine::ensure_rpcs3_memory_safety();
            }
            let cfg = self.config.games.entry(game.id.to_string()).or_default().clone();
            if !self.game_transition.is_launching() {
                self.audio.play_launch();
            }
            match game.launch(&cfg, &self.base_dir) {
                Ok(launched) => {
                    self.audio.pause_bgm();
                    self.pending_fullscreen_restore_until = None;
                    self.last_fullscreen_restore_attempt = None;
                    let gamemode_guard = crate::platform::LinuxGameModeGuard::acquire(cfg.gamemode_enabled);
                    let gamemode_active = if crate::platform::is_windows() {
                        cfg.gamemode_enabled
                    } else {
                        cfg.gamemode_enabled && (gamemode_guard.is_active() || crate::platform::is_gamemode_available())
                    };
                    let gm_note = if gamemode_active {
                        if crate::platform::is_windows() {
                            " (⚡ Windows Yüksek Performans Modu aktif)"
                        } else {
                            " (⚡ Feral GameMode ile maksimum performansta başlatıldı)"
                        }
                    } else {
                        ""
                    };
                    self.status_msg = Some((format!("{} başlatıldı!{}", game.title, gm_note), false));
                    let engine_name = match game.id {
                        "gow1" | "gow2" => "PCSX2 Emülatörü",
                        "gow_coo" | "gow_gos" => "PPSSPP Emülatörü",
                        "gow_a" => "RPCS3 Emülatörü",
                        "gow3" => "ScreamAngel Native Engine",
                        _ => "Oyun Motoru",
                    };
                    self.discord_rpc.set_in_game(game.id, game.title, game.platform.name(), engine_name);
                    self.running_game = Some(RunningProcessInfo {
                        child: launched.child,
                        game_title: game.title.to_string(),
                        game_id: game.id.to_string(),
                        start_time: Instant::now(),
                        gamemode_guard,
                        log_lines: launched.log_lines,
                        force_killed_by_user: false,
                    });
                    if self.game_transition.is_launching() {
                        self.game_transition.process_spawned = true;
                    } else {
                        self.game_transition.enter_running();
                    }
                }
                Err(e) => {
                    if self.game_transition.is_launching() {
                        self.game_transition.start_return();
                    }
                    self.audio.play_back();
                    let req_idx = match game.platform {
                        crate::game::Platform::PS2 => Some(0),
                        crate::game::Platform::PSP => Some(1),
                        crate::game::Platform::PS3 => Some(6),
                        crate::game::Platform::PS4 => Some(2),
                    };
                    self.set_status(&e, true);
                    let mut pop = crate::ps4_ui::PopupModal::error(format!("{} Başlatılamadı", game.title), e);
                    pop.open_requirements_item = req_idx;
                    self.show_popup(pop);
                }
            }
        }
    }

    /// Triggers native file or folder picker dialog with strict filters per game
    pub fn trigger_file_picker(&self, game_id: &str) {
        let tx = self.file_picker_tx.clone();
        let gid = game_id.to_string();
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new();
            let picked: Option<PathBuf> = match gid.as_str() {
                "gow1" => dialog
                    .set_title("God of War (PS2) Disk İmajı Seçin (.iso, .chd, .bin)")
                    .add_filter("PS2 Disk İmajı (*.iso, *.chd, *.bin)", &["iso", "chd", "bin", "ISO", "CHD", "BIN"])
                    .pick_file(),
                "gow2" => dialog
                    .set_title("God of War II (PS2) Disk İmajı Seçin (.iso, .chd, .bin)")
                    .add_filter("PS2 Disk İmajı (*.iso, *.chd, *.bin)", &["iso", "chd", "bin", "ISO", "CHD", "BIN"])
                    .pick_file(),
                "gow_coo" => dialog
                    .set_title("God of War: Chains of Olympus (PSP) Disk İmajı Seçin (.iso, .cso)")
                    .add_filter("PSP Disk İmajı (*.iso, *.cso)", &["iso", "cso", "ISO", "CSO"])
                    .pick_file(),
                "gow_gos" => dialog
                    .set_title("God of War: Ghost of Sparta (PSP) Disk İmajı Seçin (.iso, .cso)")
                    .add_filter("PSP Disk İmajı (*.iso, *.cso)", &["iso", "cso", "ISO", "CSO"])
                    .pick_file(),
                "gow3" => dialog
                    .set_title("God of War III PS4 - EBOOT.BIN Seçin")
                    .add_filter("PS4 EBOOT.BIN (*.bin)", &["bin", "BIN"])
                    .pick_file(),
                "gow_a" => dialog
                    .set_title("God of War: Ascension Oyun Klasörünü Seçin (PS3_GAME İçeren Dizin)")
                    .pick_folder(),
                _ => dialog.pick_file(),
            };

            if let Some(path) = picked {
                match crate::scanner::validate_game_path_for_id(&gid, &path) {
                    Ok(valid_path) => {
                        let _ = tx.send(FilePickerResponse::Selected {
                            game_id: gid,
                            path: valid_path,
                        });
                    }
                    Err(err) => {
                        let _ = tx.send(FilePickerResponse::Invalid {
                            game_id: gid,
                            error: err,
                        });
                    }
                }
            } else {
                let _ = tx.send(FilePickerResponse::Cancelled);
            }
        });
    }

    /// Triggers automatic drive and path scanning for God of War III
    pub fn trigger_gow3_autoscan(&self) {
        let tx = self.file_picker_tx.clone();
        let base_dir = self.base_dir.clone();
        std::thread::spawn(move || {
            if let Some(found_path) = crate::scanner::scan_for_gow3(&base_dir) {
                let _ = tx.send(FilePickerResponse::AutoScanSuccess {
                    game_id: "gow3".to_string(),
                    path: found_path,
                });
            } else {
                let _ = tx.send(FilePickerResponse::AutoScanNotFound {
                    game_id: "gow3".to_string(),
                });
            }
        });
    }

    /// Triggers file picker for custom God of War III launcher executable
    pub fn trigger_gow3_launcher_picker(&self) {
        let tx = self.file_picker_tx.clone();
        std::thread::spawn(move || {
            let dialog = rfd::FileDialog::new()
                .set_title("God of War III Launcher Çalıştırılabilir Dosyasını Seçin (gow3-launcher)");
            if let Some(path) = dialog.pick_file() {
                let _ = tx.send(FilePickerResponse::Gow3LauncherSelected { path });
            } else {
                let _ = tx.send(FilePickerResponse::Cancelled);
            }
        });
    }

    pub fn get_current_game_id(&self) -> &str {
        if self.selected_index >= SYSTEM_CARD_COUNT && self.selected_index - SYSTEM_CARD_COUNT < self.games.len() {
            self.games[self.selected_index - SYSTEM_CARD_COUNT].id
        } else {
            ""
        }
    }

    pub fn get_current_game_hub_tab_count(&self) -> usize {
        6
    }

    pub fn get_current_hub_tab_item_count(&self) -> usize {
        let game_id = self.get_current_game_id();
        match self.hub_tab {
            0 => {
                if game_id == "gow3" {
                    4
                } else {
                    3
                }
            }
            1 => {
                if game_id == "gow3" {
                    11
                } else if game_id == "gow1" || game_id == "gow2" {
                    12
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    10
                } else if game_id == "gow_a" {
                    5
                } else {
                    5
                }
            }
            2 => {
                if game_id == "gow_a" {
                    12
                } else if game_id == "gow1" || game_id == "gow2" {
                    3
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    8
                } else if game_id == "gow3" {
                    9
                } else {
                    3
                }
            }
            3 => {
                if game_id == "gow_a" {
                    self.ascension_patches.len().max(1)
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    13
                } else if game_id == "gow3" {
                    12
                } else {
                    1
                }
            }
            4 => {
                if game_id == "gow_a" {
                    if let Some(info) = &self.ascension_update_info {
                        1 + info.packages.len()
                    } else {
                        1
                    }
                } else {
                    1
                }
            }
            5 => {
                if game_id == "gow1" || game_id == "gow2" {
                    4
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    3
                } else if game_id == "gow3" {
                    1 + self.installed_mods.len()
                } else {
                    1
                }
            }
            _ => 1,
        }
    }

    pub fn get_current_hub_row_col_count(&self) -> usize {
        let game_id = self.get_current_game_id();
        match self.hub_tab {
            0 => {
                match self.hub_content_focus_idx {
                    0 => 1,
                    1 => {
                        let has_path = self.games.get(self.selected_index.saturating_sub(SYSTEM_CARD_COUNT)).map_or(false, |g| {
                            self.config.games.get(g.id).map_or(false, |c| !c.game_path.is_empty())
                        });
                        if game_id == "gow3" {
                            if has_path { 4 } else { 2 }
                        } else {
                            if has_path { 3 } else { 1 }
                        }
                    }
                    2 => {
                        if game_id == "gow3" {
                            let has_custom = self.config.games.get("gow3").map_or(false, |c| !c.emulator_bin.is_empty());
                            if has_custom { 2 } else { 1 }
                        } else {
                            1
                        }
                    }
                    3 => 1,
                    _ => 1,
                }
            }
            1 => {
                if game_id == "gow3" {
                    match self.hub_content_focus_idx {
                        0 => 6, // 480p, 720p, 800p, 1080p, 1440p, 4K
                        1 => 6, // 30, 60, 120, 144, 165, 240
                        2 => 4, // Low, Balanced, High, Ultra
                        3 => 1, // VSync
                        4 => 1, // FSR
                        5 => 1, // Fullscreen
                        6 => 1, // GameMode
                        7 => 2, // Import, Pick folder
                        8 => 1, // SFX enable
                        9 => 1, // SFX slider
                        10 => 1, // Music slider
                        _ => 1,
                    }
                } else if game_id == "gow1" || game_id == "gow2" {
                    match self.hub_content_focus_idx {
                        0 => 6, // Upscale: 1x, 2x, 3x, 4x, 6x, 8x
                        1 => 3, // 16:9, 4:3, Auto
                        2 => 6, // Vulkan, OpenGL, D3D11, D3D12, Software, Auto
                        3 => 1, // FXAA
                        4 => 1, // Widescreen Patches
                        5 => 1, // VSync
                        6 => 1, // RetroAchievements
                        7 => 1, // Fullscreen
                        8 => 1, // GameMode
                        9 => 1, // SFX enable
                        10 => 1, // SFX slider
                        11 => 1, // Music slider
                        _ => 1,
                    }
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    match self.hub_content_focus_idx {
                        0 => 8, // 1x..10x
                        1 => 2, // Backend
                        2 => 1, // VSync
                        3 => 1, // Low latency
                        4 => 1, // Crop 16:9
                        5 => 1, // Fullscreen
                        6 => 1, // GameMode
                        7 => 1, // SFX enable
                        8 => 1, // SFX slider
                        9 => 1, // Music slider
                        _ => 1,
                    }
                } else if game_id == "gow_a" {
                    match self.hub_content_focus_idx {
                        0 => 1, // Fullscreen
                        1 => 1, // GameMode
                        2 => 1, // SFX enable
                        3 => 1, // SFX slider
                        4 => 1, // Music slider
                        _ => 1,
                    }
                } else {
                    1
                }
            }
            2 => {
                if game_id == "gow_a" {
                    match self.hub_content_focus_idx {
                        0 => 2, // SPU Block Size (Mega, Safe)
                        1 => 7, // SPU Threads (Auto, 1..6)
                        2 => 1, // SPU Loop Detection
                        3 => 4, // Res Scale (100, 150, 200, 300)
                        4 => 3, // Res Threshold (16, 128, 512)
                        5 => 3, // VSync Mode (Adaptive, On, Off)
                        6 => 1, // Relaxed ZCULL Toggle
                        7 => 1, // Multithreaded RSX
                        8 => 1, // Write Color Buffers
                        9 => 3, // Wake-up Delay (100, 200, 400)
                        10 => 2, // VBlank (60, 120)
                        11 => 1, // Save Config
                        _ => 1,
                    }
                } else if game_id == "gow1" || game_id == "gow2" {
                    match self.hub_content_focus_idx {
                        0 => 5, // Anisotropic (0, 2, 4, 8, 16)
                        1 => 5, // Blending (0, 1, 2, 3, 4)
                        2 => 1, // RetroAchievements Toggle
                        _ => 1,
                    }
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    match self.hub_content_focus_idx {
                        0 => 5, // Anisotropic (0, 1, 2, 3, 4)
                        1 => 4, // Texture Filtering (1, 2, 3, 4)
                        2 => 5, // Texture Scaling Level (1, 2, 3, 4, 5)
                        3 => 4, // Texture Scaling Type (0, 1, 2, 3)
                        4 => 1, // Deposterize
                        5 => 1, // Shader Cache
                        6 => 1, // Auto Frame Skip
                        7 => 4, // Frame Skipping (0, 1, 2, 3)
                        _ => 1,
                    }
                } else if game_id == "gow3" {
                    match self.hub_content_focus_idx {
                        0 => 1, // Delta Time
                        1 => 1, // Vulkan Readback
                        2 => 1, // Async Readbacks
                        3 => 1, // DMEM (slider)
                        4 => 1, // VRAM GC Budget (slider)
                        5 => 1, // Python dependency
                        6 => 1, // Engine dependency
                        7 => 1, // Shaders dependency
                        8 => 2, // Import saves/shaders (col 0: Import, col 1: Pick)
                        _ => 1,
                    }
                } else {
                    1
                }
            }
            3 => {
                if game_id == "gow_coo" || game_id == "gow_gos" {
                    match self.hub_content_focus_idx {
                        0 => 4, // 4 preset buttons: Aksiyon, Standart, Gamepad, Sıfırla
                        _ => 1, // Rebind button
                    }
                } else if game_id == "gow3" {
                    match self.hub_content_focus_idx {
                        0 => 3, // 3 preset buttons: Önerilen, Fare+Klavye, Sıfırla
                        11 => 1, // Kaydet butonu
                        _ => 1, // Rebind button
                    }
                } else {
                    1
                }
            }
            4 => 1,
            5 => {
                if game_id == "gow1" || game_id == "gow2" {
                    match self.hub_content_focus_idx {
                        0 => 1, // Load replacements toggle
                        1 => 1, // Precache toggle
                        2 => 1, // Dump textures toggle
                        3 => 2, // Klasörü Aç / Yeniden Say
                        _ => 1,
                    }
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    match self.hub_content_focus_idx {
                        0 => 1, // Replace textures toggle
                        1 => 1, // Save new textures toggle
                        2 => 2, // Klasörü Aç / Yeniden Say
                        _ => 1,
                    }
                } else if game_id == "gow3" {
                    match self.hub_content_focus_idx {
                        0 => 2, // Modlar Klasörünü Aç / Yeniden Tara
                        _ => 1, // Individual mod toggle switch
                    }
                } else {
                    1
                }
            }
            _ => 1,
        }
    }

    pub fn is_current_row_slider(&self) -> bool {
        let game_id = self.get_current_game_id();
        if self.hub_tab == 1 {
            if game_id == "gow3" {
                return matches!(self.hub_content_focus_idx, 9 | 10);
            } else if game_id == "gow1" || game_id == "gow2" {
                return matches!(self.hub_content_focus_idx, 10 | 11);
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                return matches!(self.hub_content_focus_idx, 8 | 9);
            } else if game_id == "gow_a" {
                return matches!(self.hub_content_focus_idx, 3 | 4);
            }
        } else if self.hub_tab == 2 {
            if game_id == "gow3" {
                return matches!(self.hub_content_focus_idx, 3 | 4);
            } else if game_id == "gow_a" {
                return matches!(self.hub_content_focus_idx, 1 | 9);
            }
        }
        false
    }

    pub fn step_slider(&mut self, direction: i32) {
        let step = (direction as f32) * 0.05;
        let game_id = self.get_current_game_id();
        if self.hub_tab == 1 {
            let is_sfx = if game_id == "gow_coo" || game_id == "gow_gos" {
                self.hub_content_focus_idx == 8
            } else if game_id == "gow_a" {
                self.hub_content_focus_idx == 3
            } else if game_id == "gow1" || game_id == "gow2" {
                self.hub_content_focus_idx == 10
            } else {
                self.hub_content_focus_idx == 9
            };
            if is_sfx {
                self.config.sfx_volume = (self.config.sfx_volume + step).clamp(0.0, 1.0);
                self.audio.set_sfx_volume(self.config.sfx_volume);
            } else {
                self.config.music_volume = (self.config.music_volume + step).clamp(0.0, 1.0);
                self.audio.set_music_volume(self.config.music_volume);
            }
            let _ = self.config.save(&self.base_dir);
            self.audio.play_nav();
        } else if self.hub_tab == 2 {
            if game_id == "gow3" && self.hub_content_focus_idx == 3 {
                if let Some((dir, gow_c)) = &mut self.gow3_config {
                    let cur = gow_c.dmem_mb as i64;
                    let next = (cur + direction as i64 * 256).clamp(1024, 16384) as u64;
                    gow_c.dmem_mb = next;
                    let _ = gow_c.save_sync(dir);
                    self.audio.play_nav();
                    self.status_msg = Some((format!("GOW3 DMEM Havuzu: {} MB", next), false));
                }
            } else if game_id == "gow3" && self.hub_content_focus_idx == 4 {
                if let Some((dir, gow_c)) = &mut self.gow3_config {
                    let cur = gow_c.vram_gc_budget_mb as i64;
                    let next = (cur + direction as i64 * 256).clamp(512, 16384) as u64;
                    gow_c.vram_gc_budget_mb = next;
                    let _ = gow_c.save_sync(dir);
                    self.audio.play_nav();
                    self.status_msg = Some((format!("GOW3 VRAM Bütçesi: {} MB", next), false));
                }
            } else if game_id == "gow_a" {
                match self.hub_content_focus_idx {
                    1 => {
                        let cur = self.ascension_rpcs3_cfg.preferred_spu_threads as i32;
                        let next = (cur + direction).clamp(0, 6) as u32;
                        self.ascension_rpcs3_cfg.preferred_spu_threads = next;
                        self.audio.play_nav();
                    }
                    9 => {
                        let cur = self.ascension_rpcs3_cfg.driver_wake_delay as i32;
                        let next = (cur + direction * 50).clamp(100, 600) as u32;
                        self.ascension_rpcs3_cfg.driver_wake_delay = next;
                        self.audio.play_nav();
                    }
                    _ => {}
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn is_current_hub_item_horizontal_stepper(&self) -> bool {
        let game_id = self.get_current_game_id();
        if self.hub_tab == 1 {
            if game_id == "gow3" {
                return matches!(self.hub_content_focus_idx, 0 | 1 | 2 | 9 | 10);
            } else if game_id == "gow1" || game_id == "gow2" {
                return matches!(self.hub_content_focus_idx, 0 | 1 | 2 | 10 | 11);
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                return matches!(self.hub_content_focus_idx, 0 | 1 | 8 | 9);
            }
        } else if self.hub_tab == 2 {
            if game_id == "gow1" || game_id == "gow2" {
                return matches!(self.hub_content_focus_idx, 0 | 1);
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                return matches!(self.hub_content_focus_idx, 0 | 1 | 2 | 3 | 7);
            } else if game_id == "gow3" {
                return self.hub_content_focus_idx == 3;
            } else if game_id == "gow_a" {
                return matches!(self.hub_content_focus_idx, 0 | 1 | 2 | 3 | 4 | 5 | 8 | 10);
            }
        }
        false
    }

    #[allow(dead_code)]
    pub fn step_current_hub_item_horizontal(&mut self, direction: i32) {
        let game_id = self.get_current_game_id().to_string();
        if self.hub_tab == 1 {
            if game_id == "gow3" {
                match self.hub_content_focus_idx {
                    0 => {
                        let res_list = ["480p", "720p", "800p", "1080p", "1440p", "4K"];
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            let cur_res = gow_c.render_resolution.clone();
                            let cur_idx = res_list.iter().position(|r| *r == cur_res || (*r == "1080p" && cur_res == "native")).unwrap_or(3);
                            let new_idx = if direction > 0 {
                                (cur_idx + 1).min(res_list.len() - 1)
                            } else if cur_idx > 0 {
                                cur_idx - 1
                            } else {
                                0
                            };
                            let chosen = res_list[new_idx];
                            gow_c.render_resolution = chosen.to_string();
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("GOW3 Çözünürlüğü: {}", chosen), false));
                        }
                    }
                    1 => {
                        let fps_list = [30, 60, 120, 144, 165, 240];
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            let cur_idx = fps_list.iter().position(|f| *f == gow_c.target_fps).unwrap_or(1);
                            let new_idx = if direction > 0 {
                                (cur_idx + 1).min(fps_list.len() - 1)
                            } else if cur_idx > 0 {
                                cur_idx - 1
                            } else {
                                0
                            };
                            gow_c.target_fps = fps_list[new_idx];
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("GOW3 Hedef FPS: {}", fps_list[new_idx]), false));
                        }
                    }
                    2 => {
                        let presets = ["Low", "Balanced", "High", "Ultra"];
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            let cur_idx = presets.iter().position(|p| gow_c.graphic_preset.eq_ignore_ascii_case(p)).unwrap_or(1);
                            let new_idx = if direction > 0 {
                                (cur_idx + 1).min(presets.len() - 1)
                            } else if cur_idx > 0 {
                                cur_idx - 1
                            } else {
                                0
                            };
                            let chosen = presets[new_idx];
                            gow_c.apply_preset(chosen);
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("GOW3 Grafik Ön Ayarı: {}", chosen), false));
                        }
                    }
                    8 => {
                        let step = (direction as f32) * 0.05;
                        self.config.sfx_volume = (self.config.sfx_volume + step).clamp(0.0, 1.0);
                        self.audio.set_sfx_volume(self.config.sfx_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    9 => {
                        let step = (direction as f32) * 0.05;
                        self.config.music_volume = (self.config.music_volume + step).clamp(0.0, 1.0);
                        self.audio.set_music_volume(self.config.music_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    _ => {}
                }
            } else if game_id == "gow1" || game_id == "gow2" {
                let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let res_mults = [1, 2, 3, 4, 6, 8];
                        let cur_idx = res_mults.iter().position(|r| *r == pcsx2_c.upscale_multiplier).unwrap_or(2);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(res_mults.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        pcsx2_c.upscale_multiplier = res_mults[next_idx];
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("PCSX2 çözünürlüğü '{}x' yapıldı!", res_mults[next_idx]), false));
                    }
                    1 => {
                        let ratios = ["16:9", "4:3", "Auto 4:3/16:9"];
                        let cur_idx = ratios.iter().position(|r| *r == pcsx2_c.aspect_ratio).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(ratios.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        pcsx2_c.aspect_ratio = ratios[next_idx].to_string();
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("En-boy oranı '{}' yapıldı!", ratios[next_idx]), false));
                    }
                    2 => {
                        let rends = [14, 13, 11, 12, 15, -1];
                        let rend_names = ["Vulkan", "OpenGL", "Direct3D 11", "Direct3D 12", "Yazılımsal", "Otomatik"];
                        let cur_idx = rends.iter().position(|r| *r == pcsx2_c.renderer).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(rends.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        pcsx2_c.renderer = rends[next_idx];
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("PCSX2 grafik motoru '{}' yapıldı!", rend_names[next_idx]), false));
                    }
                    9 => {
                        let step = (direction as f32) * 0.05;
                        self.config.sfx_volume = (self.config.sfx_volume + step).clamp(0.0, 1.0);
                        self.audio.set_sfx_volume(self.config.sfx_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    10 => {
                        let step = (direction as f32) * 0.05;
                        self.config.music_volume = (self.config.music_volume + step).clamp(0.0, 1.0);
                        self.audio.set_music_volume(self.config.music_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    _ => {}
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let opts = [1, 2, 3, 4, 5, 6, 8, 10];
                        let cur_idx = opts.iter().position(|o| *o == p_cfg.internal_resolution).unwrap_or(2);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(opts.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.internal_resolution = opts[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    1 => {
                        p_cfg.graphics_backend = if p_cfg.graphics_backend == 3 { 0 } else { 3 };
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    7 => {
                        let step = (direction as f32) * 0.05;
                        self.config.sfx_volume = (self.config.sfx_volume + step).clamp(0.0, 1.0);
                        self.audio.set_sfx_volume(self.config.sfx_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    8 => {
                        let step = (direction as f32) * 0.05;
                        self.config.music_volume = (self.config.music_volume + step).clamp(0.0, 1.0);
                        self.audio.set_music_volume(self.config.music_volume);
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_nav();
                    }
                    _ => {}
                }
            }
        } else if self.hub_tab == 2 {
            if game_id == "gow1" || game_id == "gow2" {
                let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let aniso = [0, 2, 4, 8, 16];
                        let cur_idx = aniso.iter().position(|a| *a == pcsx2_c.max_anisotropy).unwrap_or(4);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(aniso.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        pcsx2_c.max_anisotropy = aniso[next_idx];
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Anizotropik filtreleme '{}x' yapıldı!", aniso[next_idx]), false));
                    }
                    1 => {
                        let blend = [0, 1, 2, 3, 4];
                        let blend_names = ["Minimum", "Temel", "Orta", "Yüksek", "Ultra"];
                        let cur_idx = blend.iter().position(|b| *b == pcsx2_c.accurate_blending_unit).unwrap_or(2);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(blend.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        pcsx2_c.accurate_blending_unit = blend[next_idx];
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Blending hassasiyeti '{}' yapıldı!", blend_names[next_idx]), false));
                    }
                    _ => {}
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let aniso = [0, 1, 2, 3, 4];
                        let aniso_names = ["Kapalı", "2x", "4x", "8x", "16x"];
                        let cur_idx = aniso.iter().position(|a| *a == p_cfg.anisotropy_level).unwrap_or(4);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(aniso.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.anisotropy_level = aniso[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Anizotropik filtreleme '{}' yapıldı!", aniso_names[next_idx]), false));
                    }
                    1 => {
                        let filter_options = [1, 2, 3, 4];
                        let names = ["Otomatik", "En Yakın", "Doğrusal", "FMV Doğrusal"];
                        let cur_idx = filter_options.iter().position(|f| *f == p_cfg.texture_filtering).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(filter_options.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.texture_filtering = filter_options[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Doku filtreleme '{}' yapıldı!", names[next_idx]), false));
                    }
                    2 => {
                        let lvls = [1, 2, 3, 4, 5];
                        let cur_idx = lvls.iter().position(|l| *l == p_cfg.tex_scaling_level).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(lvls.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.tex_scaling_level = lvls[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    3 => {
                        let typs = [0, 1, 2, 3];
                        let names = ["xBRZ", "Hibrit", "Bikübik", "Hibrit+Bikübik"];
                        let cur_idx = typs.iter().position(|t| *t == p_cfg.tex_scaling_type).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(typs.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.tex_scaling_type = typs[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Doku filtre tipi '{}' yapıldı!", names[next_idx]), false));
                    }
                    7 => {
                        let skips = [0, 1, 2, 3];
                        let cur_idx = skips.iter().position(|s| *s == p_cfg.frame_skip).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(skips.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        p_cfg.frame_skip = skips[next_idx];
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Kare Atlama: {} kare", skips[next_idx]), false));
                    }
                    _ => {}
                }
            } else if game_id == "gow_a" {
                match self.hub_content_focus_idx {
                    0 => {
                        self.ascension_rpcs3_cfg.ppu_decoder = if self.ascension_rpcs3_cfg.ppu_decoder == "Interpreter (fast)" { "LLVM".into() } else { "Interpreter (fast)".into() };
                        self.audio.play_confirm();
                    }
                    1 => {
                        self.ascension_rpcs3_cfg.spu_decoder = if self.ascension_rpcs3_cfg.spu_decoder == "ASMJIT" { "LLVM".into() } else { "ASMJIT".into() };
                        self.audio.play_confirm();
                    }
                    4 => {
                        self.ascension_rpcs3_cfg.renderer = if self.ascension_rpcs3_cfg.renderer == "OpenGL" { "Vulkan".into() } else { "OpenGL".into() };
                        self.audio.play_confirm();
                    }
                    5 => {
                        let scales = [100, 150, 200, 300];
                        let cur_idx = scales.iter().position(|s| *s == self.ascension_rpcs3_cfg.resolution_scale).unwrap_or(0);
                        let next_idx = if direction > 0 { (cur_idx + 1).min(scales.len() - 1) } else if cur_idx > 0 { cur_idx - 1 } else { 0 };
                        self.ascension_rpcs3_cfg.resolution_scale = scales[next_idx];
                        self.audio.play_confirm();
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn apply_auto_hardware_profile(&mut self, game_id: &str) {
        self.audio.play_confirm();
        if game_id == "gow1" || game_id == "gow2" {
            let pcsx2_c = self.pcsx2_configs.entry(game_id.to_string()).or_default();
            pcsx2_c.upscale_multiplier = if self.hardware.vram_mb >= 6000 { 6 } else { 3 };
            pcsx2_c.renderer = 14;
            pcsx2_c.aspect_ratio = "16:9".into();
            pcsx2_c.max_anisotropy = 16;
            pcsx2_c.fxaa = true;
            pcsx2_c.accurate_blending_unit = 2;
            pcsx2_c.widescreen_patches = true;
            let _ = pcsx2_c.save_sync(game_id);
            self.status_msg = Some(("⚡ PCSX2 için optimize edilmiş donanım profili başarıyla uygulandı!".to_string(), false));
        } else if game_id == "gow_coo" || game_id == "gow_gos" {
            let p = self.ppsspp_configs.entry(game_id.to_string()).or_default();
            p.internal_resolution = if self.hardware.vram_mb >= 4000 { 5 } else { 3 };
            p.graphics_backend = 3;
            p.vsync = true;
            p.anisotropy_level = 4;
            p.tex_scaling_level = 3;
            p.tex_scaling_type = 0;
            p.low_latency_present = true;
            let _ = p.save_sync(game_id);
            self.status_msg = Some(("⚡ PPSSPP için optimize edilmiş donanım profili uygulandı!".to_string(), false));
        } else if game_id == "gow3" {
            if let Some((dir, gow_c)) = &mut self.gow3_config {
                gow_c.graphic_preset = self.hardware.recommended_preset.to_string();
                gow_c.target_fps = self.hardware.recommended_fps;
                gow_c.render_resolution = self.hardware.recommended_resolution.to_string();
                let _ = gow_c.save_sync(dir);
                self.status_msg = Some((format!("⚡ GOW3 donanım profili ({} • {} FPS) uygulandı!", self.hardware.recommended_preset, self.hardware.recommended_fps), false));
            }
        }
    }

    pub fn activate_current_hub_item(&mut self) {
        let game_id = self.get_current_game_id().to_string();
        if self.hub_tab == 0 {
            match self.hub_content_focus_idx {
                0 => {
                    self.launch_selected();
                }
                1 => {
                    if game_id == "gow3" {
                        match self.hub_content_focus_col {
                            0 => self.trigger_file_picker("gow3"),
                            1 => {
                                self.audio.play_confirm();
                                self.status_msg = Some(("God of War III için sistem ve diskler taranıyor...".into(), false));
                                self.trigger_gow3_autoscan();
                            }
                            2 => self.reveal_game_location("gow3"),
                            3 => self.reset_game_path("gow3"),
                            _ => {}
                        }
                    } else {
                        match self.hub_content_focus_col {
                            0 => self.trigger_file_picker(&game_id),
                            1 => self.reveal_game_location(&game_id),
                            2 => self.reset_game_path(&game_id),
                            _ => {}
                        }
                    }
                }
                2 => {
                    if game_id == "gow3" {
                        match self.hub_content_focus_col {
                            0 => self.trigger_gow3_launcher_picker(),
                            1 => {
                                self.config.games.entry("gow3".to_string()).or_default().emulator_bin.clear();
                                let _ = self.config.save(&self.base_dir);
                                self.audio.play_confirm();
                                self.status_msg = Some(("GOW3 Launcher yolu sıfırlandı, sistem varsayılanı kullanılacak.".into(), false));
                            }
                            _ => {}
                        }
                    } else {
                        self.apply_auto_hardware_profile(&game_id);
                    }
                }
                3 => {
                    if game_id == "gow3" {
                        self.apply_auto_hardware_profile("gow3");
                    }
                }
                _ => {}
            }
        } else if self.hub_tab == 1 {
            if game_id == "gow3" {
                match self.hub_content_focus_idx {
                    0 => {
                        let res_list = ["480p", "720p", "800p", "1080p", "1440p", "4K"];
                        if self.hub_content_focus_col < res_list.len() {
                            let chosen = res_list[self.hub_content_focus_col];
                            if let Some((dir, gow_c)) = &mut self.gow3_config {
                                gow_c.render_resolution = chosen.to_string();
                                let _ = gow_c.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some((format!("GOW3 Çözünürlüğü: {}", chosen), false));
                            }
                        }
                    }
                    1 => {
                        let fps_list = [30, 60, 120, 144, 165, 240];
                        if self.hub_content_focus_col < fps_list.len() {
                            let chosen = fps_list[self.hub_content_focus_col];
                            if let Some((dir, gow_c)) = &mut self.gow3_config {
                                gow_c.target_fps = chosen;
                                let _ = gow_c.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some((format!("Hedef kare hızı {} FPS olarak ayarlandı!", chosen), false));
                            }
                        }
                    }
                    2 => {
                        let presets = ["Düşük (Low)", "Dengeli (Balanced)", "Yüksek (High)", "Ultra"];
                        if self.hub_content_focus_col < presets.len() {
                            let chosen = presets[self.hub_content_focus_col];
                            if let Some((dir, gow_c)) = &mut self.gow3_config {
                                gow_c.apply_preset(chosen);
                                let _ = gow_c.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some((format!("Ön ayar '{}' uygulandı!", chosen), false));
                            }
                        }
                    }
                    3 => {
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            gow_c.vsync = !gow_c.vsync;
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                        }
                    }
                    4 => {
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            gow_c.fsr_enabled = !gow_c.fsr_enabled;
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                        }
                    }
                    5 => {
                        let cur = self.config.games.entry("gow3".to_string()).or_default().fullscreen;
                        self.config.games.entry("gow3".to_string()).or_default().fullscreen = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    #[cfg(not(windows))]
                    6 => {
                        let cur = self.config.games.entry("gow3".to_string()).or_default().gamemode_enabled;
                        self.config.games.entry("gow3".to_string()).or_default().gamemode_enabled = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if !cur { "AÇIK" } else { "KAPALI" }, if !cur { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                    }
                    #[cfg(windows)]
                    6 => {}
                    7 => {
                        if self.hub_content_focus_col == 0 {
                            if let Some((gow3_dir, _)) = &self.gow3_config {
                                if !self.import_in_progress {
                                    if self.import_source_path.is_none() {
                                        if let Some(best) = crate::gow3_importer::Gow3Importer::get_best_source(gow3_dir) {
                                            self.import_source_path = Some(best.path);
                                        }
                                    }
                                    if let Some(src) = self.import_source_path.clone() {
                                        self.import_in_progress = true;
                                        let target = gow3_dir.clone();
                                        let (tx, rx) = std::sync::mpsc::channel();
                                        self.import_rx = Some(rx);
                                        self.status_msg = Some(("Save dosyaları ve shader'lar arka planda içe aktarılıyor...".into(), false));
                                        crate::gow3_importer::Gow3Importer::start_import_async(src, target, tx);
                                        self.audio.play_confirm();
                                    }
                                }
                            }
                        } else {
                            self.audio.play_confirm();
                            self.trigger_ui_dialog("gow3_import");
                        }
                    }
                    8 => {
                        self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                        self.audio.sfx_enabled = self.config.sound_effects_enabled;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    9 | 10 => {
                        self.step_slider(1);
                    }
                    _ => {}
                }
            } else if game_id == "gow1" || game_id == "gow2" {
                match self.hub_content_focus_idx {
                    0 => {
                        let res_mults = [1, 2, 3, 4, 6, 8];
                        if self.hub_content_focus_col < res_mults.len() {
                            let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                            pcsx2_c.upscale_multiplier = res_mults[self.hub_content_focus_col];
                            let _ = pcsx2_c.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("PCSX2 çözünürlüğü '{}x' yapıldı!", res_mults[self.hub_content_focus_col]), false));
                        }
                    }
                    1 => {
                        let ratios = ["16:9", "4:3", "Auto 4:3/16:9"];
                        if self.hub_content_focus_col < ratios.len() {
                            let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                            pcsx2_c.aspect_ratio = ratios[self.hub_content_focus_col].to_string();
                            let _ = pcsx2_c.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("En-boy oranı '{}' yapıldı!", ratios[self.hub_content_focus_col]), false));
                        }
                    }
                    2 => {
                        let rends = [14, 13, 11, 12, 15, -1];
                        let rend_names = ["Vulkan", "OpenGL", "Direct3D 11", "Direct3D 12", "Yazılımsal", "Otomatik"];
                        if self.hub_content_focus_col < rends.len() {
                            let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                            pcsx2_c.renderer = rends[self.hub_content_focus_col];
                            let _ = pcsx2_c.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("PCSX2 grafik motoru '{}' yapıldı!", rend_names[self.hub_content_focus_col]), false));
                        }
                    }
                    3 => {
                        let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                        pcsx2_c.fxaa = !pcsx2_c.fxaa;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    4 => {
                        let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                        pcsx2_c.widescreen_patches = !pcsx2_c.widescreen_patches;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    5 => {
                        let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                        pcsx2_c.vsync = !pcsx2_c.vsync;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    6 => {
                        let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                        pcsx2_c.achievements_enabled = !pcsx2_c.achievements_enabled;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("RetroAchievements Başarımları: {}", if pcsx2_c.achievements_enabled { "AÇIK" } else { "KAPALI" }), false));
                    }
                    7 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().fullscreen;
                        self.config.games.entry(game_id.clone()).or_default().fullscreen = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    8 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().gamemode_enabled;
                        self.config.games.entry(game_id.clone()).or_default().gamemode_enabled = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if !cur { "AÇIK" } else { "KAPALI" }, if !cur { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                    }
                    9 => {
                        self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                        self.audio.sfx_enabled = self.config.sound_effects_enabled;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    10 | 11 => {
                        self.step_slider(1);
                    }
                    _ => {}
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                match self.hub_content_focus_idx {
                    0 => {
                        let opts = [1, 2, 3, 4, 5, 6, 8, 10];
                        if self.hub_content_focus_col < opts.len() {
                            let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                            p_cfg.internal_resolution = opts[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                        }
                    }
                    1 => {
                        let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                        p_cfg.graphics_backend = if self.hub_content_focus_col == 0 { 3 } else { 0 };
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    2 => {
                        let p = self.ppsspp_configs.entry(game_id.clone()).or_default();
                        p.vsync = !p.vsync;
                        let _ = p.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    3 => {
                        let p = self.ppsspp_configs.entry(game_id.clone()).or_default();
                        p.low_latency_present = !p.low_latency_present;
                        let _ = p.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    4 => {
                        let p = self.ppsspp_configs.entry(game_id.clone()).or_default();
                        p.display_crop_16_9 = !p.display_crop_16_9;
                        let _ = p.save_sync(&game_id);
                        self.audio.play_confirm();
                    }
                    5 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().fullscreen;
                        self.config.games.entry(game_id.clone()).or_default().fullscreen = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    6 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().gamemode_enabled;
                        self.config.games.entry(game_id.clone()).or_default().gamemode_enabled = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if !cur { "AÇIK" } else { "KAPALI" }, if !cur { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                    }
                    7 => {
                        self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                        self.audio.sfx_enabled = self.config.sound_effects_enabled;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    8 | 9 => {
                        self.step_slider(1);
                    }
                    _ => {}
                }
            } else if game_id == "gow_a" {
                match self.hub_content_focus_idx {
                    0 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().fullscreen;
                        self.config.games.entry(game_id.clone()).or_default().fullscreen = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    1 => {
                        let cur = self.config.games.entry(game_id.clone()).or_default().gamemode_enabled;
                        self.config.games.entry(game_id.clone()).or_default().gamemode_enabled = !cur;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if !cur { "AÇIK" } else { "KAPALI" }, if !cur { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                    }
                    2 => {
                        self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                        self.audio.sfx_enabled = self.config.sound_effects_enabled;
                        let _ = self.config.save(&self.base_dir);
                        self.audio.play_confirm();
                    }
                    3 | 4 => {
                        self.step_slider(1);
                    }
                    _ => {}
                }
            }
        } else if self.hub_tab == 2 {
            if game_id == "gow_a" {
                match self.hub_content_focus_idx {
                    0 => {
                        self.ascension_rpcs3_cfg.spu_block_size = if self.hub_content_focus_col == 0 { "Mega".into() } else { "Safe".into() };
                        self.audio.play_confirm();
                    }
                    1 => {
                        let threads = [0, 1, 2, 3, 4, 5, 6];
                        if self.hub_content_focus_col < threads.len() {
                            self.ascension_rpcs3_cfg.preferred_spu_threads = threads[self.hub_content_focus_col];
                            self.audio.play_confirm();
                        }
                    }
                    2 => {
                        self.ascension_rpcs3_cfg.spu_loop_detection = !self.ascension_rpcs3_cfg.spu_loop_detection;
                        self.audio.play_confirm();
                    }
                    3 => {
                        let scales = [100, 150, 200, 300];
                        if self.hub_content_focus_col < scales.len() {
                            self.ascension_rpcs3_cfg.resolution_scale = scales[self.hub_content_focus_col];
                            self.audio.play_confirm();
                        }
                    }
                    4 => {
                        let ths = [16, 128, 512];
                        if self.hub_content_focus_col < ths.len() {
                            self.ascension_rpcs3_cfg.resolution_threshold = ths[self.hub_content_focus_col];
                            self.audio.play_confirm();
                        }
                    }
                    5 => {
                        let modes = ["Adaptive", "On", "Off"];
                        if self.hub_content_focus_col < modes.len() {
                            self.ascension_rpcs3_cfg.vsync_mode = modes[self.hub_content_focus_col].to_string();
                            self.audio.play_confirm();
                        }
                    }
                    6 => {
                        self.ascension_rpcs3_cfg.relaxed_zcull = !self.ascension_rpcs3_cfg.relaxed_zcull;
                        self.audio.play_confirm();
                    }
                    7 => {
                        self.ascension_rpcs3_cfg.multithreaded_rsx = !self.ascension_rpcs3_cfg.multithreaded_rsx;
                        self.audio.play_confirm();
                    }
                    8 => {
                        self.ascension_rpcs3_cfg.write_color_buffers = !self.ascension_rpcs3_cfg.write_color_buffers;
                        self.audio.play_confirm();
                    }
                    9 => {
                        let delays = [100, 200, 400];
                        if self.hub_content_focus_col < delays.len() {
                            self.ascension_rpcs3_cfg.driver_wake_delay = delays[self.hub_content_focus_col];
                            self.audio.play_confirm();
                        }
                    }
                    10 => {
                        let freqs = [60, 120];
                        if self.hub_content_focus_col < freqs.len() {
                            self.ascension_rpcs3_cfg.vblank_rate = freqs[self.hub_content_focus_col];
                            self.audio.play_confirm();
                        }
                    }
                    11 => {
                        self.save_ascension_rpcs3_config();
                        self.audio.play_confirm();
                    }
                    _ => {}
                }
            } else if game_id == "gow1" || game_id == "gow2" {
                let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let aniso = [0, 2, 4, 8, 16];
                        if self.hub_content_focus_col < aniso.len() {
                            pcsx2_c.max_anisotropy = aniso[self.hub_content_focus_col];
                            let _ = pcsx2_c.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Anizotropik filtreleme '{}x' yapıldı!", aniso[self.hub_content_focus_col]), false));
                        }
                    }
                    1 => {
                        let blend = [0, 1, 2, 3, 4];
                        let blend_names = ["Minimum", "Temel", "Orta", "Yüksek", "Ultra"];
                        if self.hub_content_focus_col < blend.len() {
                            pcsx2_c.accurate_blending_unit = blend[self.hub_content_focus_col];
                            let _ = pcsx2_c.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Blending hassasiyeti '{}' yapıldı!", blend_names[self.hub_content_focus_col]), false));
                        }
                    }
                    2 => {
                        pcsx2_c.achievements_enabled = !pcsx2_c.achievements_enabled;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("RetroAchievements Başarımları: {}", if pcsx2_c.achievements_enabled { "AÇIK" } else { "KAPALI" }), false));
                    }
                    _ => {}
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        let aniso = [0, 1, 2, 3, 4];
                        let aniso_names = ["Kapalı", "2x", "4x", "8x", "16x"];
                        if self.hub_content_focus_col < aniso.len() {
                            p_cfg.anisotropy_level = aniso[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Anizotropik filtreleme '{}' yapıldı!", aniso_names[self.hub_content_focus_col]), false));
                        }
                    }
                    1 => {
                        let filter_options = [1, 2, 3, 4];
                        let names = ["Otomatik", "En Yakın", "Doğrusal", "FMV Doğrusal"];
                        if self.hub_content_focus_col < filter_options.len() {
                            p_cfg.texture_filtering = filter_options[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Doku filtreleme '{}' yapıldı!", names[self.hub_content_focus_col]), false));
                        }
                    }
                    2 => {
                        let lvls = [1, 2, 3, 4, 5];
                        if self.hub_content_focus_col < lvls.len() {
                            p_cfg.tex_scaling_level = lvls[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                        }
                    }
                    3 => {
                        let typs = [0, 1, 2, 3];
                        let names = ["xBRZ", "Hibrit", "Bikübik", "Hibrit+Bikübik"];
                        if self.hub_content_focus_col < typs.len() {
                            p_cfg.tex_scaling_type = typs[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Doku filtre tipi '{}' yapıldı!", names[self.hub_content_focus_col]), false));
                        }
                    }
                    4 => {
                        p_cfg.tex_deposterize = !p_cfg.tex_deposterize;
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Posterizasyon Giderme: {}", if p_cfg.tex_deposterize { "AÇIK" } else { "KAPALI" }), false));
                    }
                    5 => {
                        p_cfg.shader_cache = !p_cfg.shader_cache;
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Shader Önbelleği: {}", if p_cfg.shader_cache { "AÇIK" } else { "KAPALI" }), false));
                    }
                    6 => {
                        p_cfg.auto_frame_skip = !p_cfg.auto_frame_skip;
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Otomatik Kare Atlama: {}", if p_cfg.auto_frame_skip { "AÇIK" } else { "KAPALI" }), false));
                    }
                    7 => {
                        let skips = [0, 1, 2, 3];
                        if self.hub_content_focus_col < skips.len() {
                            p_cfg.frame_skip = skips[self.hub_content_focus_col];
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Kare Atlama: {} kare", skips[self.hub_content_focus_col]), false));
                        }
                    }
                    _ => {}
                }
            } else if game_id == "gow3" {
                match self.hub_content_focus_idx {
                    0 => {
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            gow_c.patch_delta_time = !gow_c.patch_delta_time;
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Delta Time Düzeltmesi: {}", if gow_c.patch_delta_time { "AÇIK" } else { "KAPALI" }), false));
                        }
                    }
                    1 => {
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            gow_c.patch_readbacks = !gow_c.patch_readbacks;
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Vulkan Readback Düzeltmesi: {}", if gow_c.patch_readbacks { "AÇIK" } else { "KAPALI" }), false));
                        }
                    }
                    2 => {
                        if let Some((dir, gow_c)) = &mut self.gow3_config {
                            gow_c.async_readbacks = !gow_c.async_readbacks;
                            let _ = gow_c.save_sync(dir);
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("Eşzamansız Geri Okuma (Async Readbacks): {}", if gow_c.async_readbacks { "AÇIK" } else { "KAPALI" }), false));
                        }
                    }
                    3 | 4 => {
                        self.step_slider(1);
                    }
                    5 => {
                        let py_status = crate::dependency_manager::DependencyManager::check_python(&self.base_dir);
                        if !matches!(py_status, crate::dependency_manager::DependencyStatus::Ready(_))
                            && !self.dependency_task_active
                        {
                            self.audio.play_confirm();
                            self.dependency_task_active = true;
                            self.dependency_task_name = "Python 3.11".into();
                            crate::dependency_manager::DependencyManager::start_download_python(&self.base_dir, self.dependency_tx.clone());
                            self.status_msg = Some(("Python taşınabilir paketi arka planda indiriliyor...".into(), false));
                        }
                    }
                    6 => {
                        let eng_status = crate::dependency_manager::DependencyManager::check_engine(&self.base_dir);
                        if !matches!(eng_status, crate::dependency_manager::DependencyStatus::Ready(_))
                            && !self.dependency_task_active
                        {
                            self.audio.play_confirm();
                            self.dependency_task_active = true;
                            self.dependency_task_name = "GOW3 Motoru".into();
                            crate::dependency_manager::DependencyManager::start_download_engine(&self.base_dir, self.dependency_tx.clone());
                            self.status_msg = Some(("GOW3 oyun motoru indiriliyor...".into(), false));
                        }
                    }
                    7 => {
                        if !self.dependency_task_active {
                            self.audio.play_confirm();
                            self.dependency_task_active = true;
                            self.dependency_task_name = "Shader Paketi".into();
                            crate::dependency_manager::DependencyManager::start_download_shaders(&self.base_dir, self.dependency_tx.clone());
                            self.status_msg = Some(("Shader önbelleği açılıyor ve kuruluyor...".into(), false));
                        }
                    }
                    8 => {
                        if let Some((dir, _)) = &self.gow3_config {
                            if self.hub_content_focus_col == 0 {
                                if !self.import_in_progress {
                                    if self.import_source_path.is_none() {
                                        if let Some(best) = crate::gow3_importer::Gow3Importer::get_best_source(dir) {
                                            self.import_source_path = Some(best.path);
                                        }
                                    }
                                    if let Some(src) = self.import_source_path.clone() {
                                        self.import_in_progress = true;
                                        let target = dir.clone();
                                        let (tx, rx) = std::sync::mpsc::channel();
                                        self.import_rx = Some(rx);
                                        self.status_msg = Some(("Save dosyaları ve shader'lar içe aktarılıyor...".into(), false));
                                        crate::gow3_importer::Gow3Importer::start_import_async(src, target, tx);
                                        self.audio.play_confirm();
                                    }
                                }
                            } else {
                                self.audio.play_confirm();
                                self.trigger_ui_dialog("gow3_import");
                            }
                        }
                    }
                    _ => {}
                }
            }
        } else if self.hub_tab == 3 {
            if game_id == "gow_a" {
                if self.hub_content_focus_idx < self.ascension_patches.len() {
                    let key = self.ascension_patches[self.hub_content_focus_idx].key;
                    let en = !self.ascension_patches[self.hub_content_focus_idx].enabled;
                    self.toggle_ascension_patch(key, en);
                    self.audio.play_confirm();
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                if self.hub_content_focus_idx == 0 {
                    match self.hub_content_focus_col {
                        0 => {
                            p_cfg.controls = crate::ppsspp_config::PpssppControls::recommended_action();
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some(("Önerilen PPSSPP kontrolleri uygulandı!".into(), false));
                        }
                        1 => {
                            p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some(("Standart PPSSPP kontrolleri uygulandı!".into(), false));
                        }
                        2 => {
                            p_cfg.controls = crate::ppsspp_config::PpssppControls::gamepad_preset();
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some(("Gamepad önayarı uygulandı!".into(), false));
                        }
                        3 => {
                            p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                            let _ = p_cfg.save_sync(&game_id);
                            self.audio.play_confirm();
                            self.status_msg = Some(("PPSSPP tuşları sıfırlandı!".into(), false));
                        }
                        _ => {}
                    }
                } else {
                    let psp_targets = [
                        "triangle", "square", "circle", "cross", "l", "r", "select", "start",
                        "an_up", "an_down", "an_left", "an_right"
                    ];
                    let idx = self.hub_content_focus_idx - 1;
                    if idx < psp_targets.len() {
                        let target = format!("ppsspp:{}", psp_targets[idx]);
                        self.audio.play_confirm();
                        if self.listening_key_target.as_deref() == Some(&target) {
                            self.listening_key_target = None;
                        } else {
                            self.listening_key_target = Some(target);
                        }
                    }
                }
            } else if game_id == "gow3" {
                if let Some((dir, cfg)) = &mut self.gow3_config {
                    if self.hub_content_focus_idx == 0 {
                        match self.hub_content_focus_col {
                            0 => {
                                cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::recommended();
                                let _ = cfg.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some(("Önerilen klavye şablonu uygulandı!".into(), false));
                            }
                            1 => {
                                cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::mouse_keyboard();
                                let _ = cfg.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some(("Fare + Klavye kontrol şablonu uygulandı!".into(), false));
                            }
                            2 => {
                                cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::recommended();
                                let _ = cfg.save_sync(dir);
                                self.audio.play_confirm();
                                self.status_msg = Some(("Tuşlar varsayılana sıfırlandı!".into(), false));
                            }
                            _ => {}
                        }
                    } else if self.hub_content_focus_idx <= 10 {
                        let gow3_targets = ["triangle", "square", "circle", "cross", "l1", "r1", "l2", "r2", "l3", "r3"];
                        let idx = self.hub_content_focus_idx - 1;
                        if idx < gow3_targets.len() {
                            let target = gow3_targets[idx].to_string();
                            self.audio.play_confirm();
                            if self.listening_key_target.as_deref() == Some(&target) {
                                self.listening_key_target = None;
                            } else {
                                self.listening_key_target = Some(target);
                            }
                        }
                    } else if self.hub_content_focus_idx == 11 {
                        self.audio.play_confirm();
                        let _ = cfg.save_sync(dir);
                        self.status_msg = Some(("✓ Klavye ayarları başarıyla kaydedildi ve motora aktarıldı!".into(), false));
                    }
                }
            }
        } else if self.hub_tab == 4 && game_id == "gow_a" {
            if self.hub_content_focus_idx == 0 {
                self.check_ascension_updates_async();
                self.audio.play_confirm();
            } else if let Some(info) = &self.ascension_update_info {
                let pkg_idx = self.hub_content_focus_idx - 1;
                if pkg_idx < info.packages.len() {
                    let pkg = &info.packages[pkg_idx];
                    self.start_pkg_download_and_install(pkg.url.clone(), pkg.version.clone(), pkg.size_bytes);
                    self.audio.play_confirm();
                }
            }
        } else if self.hub_tab == 5 {
            if game_id == "gow1" || game_id == "gow2" {
                let pcsx2_c = self.pcsx2_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        pcsx2_c.load_texture_replacements = !pcsx2_c.load_texture_replacements;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("HD Doku Değiştirme: {}", if pcsx2_c.load_texture_replacements { "AÇIK" } else { "KAPALI" }), false));
                    }
                    1 => {
                        pcsx2_c.precache_texture_replacements = !pcsx2_c.precache_texture_replacements;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Dokuları RAM'e Ön Yükleme: {}", if pcsx2_c.precache_texture_replacements { "AÇIK" } else { "KAPALI" }), false));
                    }
                    2 => {
                        pcsx2_c.dump_replaceable_textures = !pcsx2_c.dump_replaceable_textures;
                        let _ = pcsx2_c.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Dokuları Diske Dök (Dump): {}", if pcsx2_c.dump_replaceable_textures { "AÇIK" } else { "KAPALI" }), false));
                    }
                    3 => {
                        if self.hub_content_focus_col == 0 {
                            self.audio.play_confirm();
                            pcsx2_c.open_replacements_dir(&game_id);
                        } else {
                            self.audio.play_confirm();
                            let cnt = pcsx2_c.count_replacement_textures(&game_id);
                            self.status_msg = Some((format!("Doku dosyaları güncellendi: {} dosya bulundu.", cnt), false));
                        }
                    }
                    _ => {}
                }
            } else if game_id == "gow_coo" || game_id == "gow_gos" {
                let p_cfg = self.ppsspp_configs.entry(game_id.clone()).or_default();
                match self.hub_content_focus_idx {
                    0 => {
                        p_cfg.replace_textures = !p_cfg.replace_textures;
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("HD Dokuları Değiştir: {}", if p_cfg.replace_textures { "AÇIK" } else { "KAPALI" }), false));
                    }
                    1 => {
                        p_cfg.save_new_textures = !p_cfg.save_new_textures;
                        let _ = p_cfg.save_sync(&game_id);
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Yeni Dokuları Diske Kaydet: {}", if p_cfg.save_new_textures { "AÇIK" } else { "KAPALI" }), false));
                    }
                    2 => {
                        if self.hub_content_focus_col == 0 {
                            self.audio.play_confirm();
                            let _ = crate::ppsspp_config::PpssppConfig::open_textures_dir(&game_id);
                        } else {
                            self.audio.play_confirm();
                            let cnt = crate::ppsspp_config::PpssppConfig::count_replacement_textures(&game_id);
                            self.status_msg = Some((format!("PPSSPP doku dosyaları güncellendi: {} dosya algılandı.", cnt), false));
                        }
                    }
                    _ => {}
                }
            } else if game_id == "gow3" {
                if self.hub_content_focus_idx == 0 {
                    if self.hub_content_focus_col == 0 {
                        self.audio.play_confirm();
                        crate::mod_manager::open_mods_folder(&self.base_dir);
                    } else {
                        self.audio.play_confirm();
                        self.installed_mods = crate::mod_manager::scan_installed_mods(&self.base_dir, &self.mods_config.disabled);
                        self.status_msg = Some(("Modlar başarıyla güncellendi!".into(), false));
                    }
                } else {
                    let mod_idx = self.hub_content_focus_idx - 1;
                    if mod_idx < self.installed_mods.len() {
                        let cur_en = self.installed_mods[mod_idx].is_enabled;
                        let new_en = !cur_en;
                        self.installed_mods[mod_idx].is_enabled = new_en;
                        let folder_name = self.installed_mods[mod_idx].folder_name.clone();
                        let title = self.installed_mods[mod_idx].title.clone();
                        if new_en {
                            self.mods_config.disabled.retain(|x| x != &folder_name);
                        } else {
                            if !self.mods_config.disabled.contains(&folder_name) {
                                self.mods_config.disabled.push(folder_name);
                            }
                        }
                        let _ = self.mods_config.save(&self.base_dir);
                        if let Some((dir, cfg)) = &mut self.gow3_config {
                            cfg.disabled_mods = self.mods_config.disabled.clone();
                            let _ = cfg.save_sync(dir);
                        }
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("Mod '{}' durumu güncellendi: {}", title, if new_en { "AÇIK" } else { "KAPALI" }), false));
                    }
                }
            }
        }
    }

    pub fn activate_current_bios_hub_item(&mut self) {
        if self.bios_firmware_tab == 0 {
            if self.bios_content_focus_idx == 0 {
                match self.bios_content_focus_col {
                    0 => {
                        self.audio.play_nav();
                        self.trigger_ui_dialog("bios_dir");
                    }
                    1 => {
                        self.audio.play_nav();
                        self.trigger_ui_dialog("bios_import");
                    }
                    2 => {
                        if let Some(def) = crate::bios_firmware_manager::BiosFirmwareManager::find_default_pcsx2_bios_dir() {
                            let _ = crate::bios_firmware_manager::BiosFirmwareManager::set_pcsx2_bios_dir(&def);
                            self.pcsx2_bios_dir = def.clone();
                            self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&def);
                            self.audio.play_confirm();
                            self.status_msg = Some(("PCSX2 BIOS klasörü varsayılana sıfırlandı.".into(), false));
                        }
                    }
                    _ => {}
                }
            } else if self.bios_content_focus_idx <= self.pcsx2_bios_list.len() {
                if !self.is_pcsx2_installed() {
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "BIOS dosyaları klasörden listelendi; ancak aktif BIOS seçimi yapabilmek için sistemde PCSX2 kurulu olmalı veya Gereksinimler Merkezinden .exe / çalıştırıcı dosyası seçilmiş olmalıdır.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                    return;
                }
                let item_idx = self.bios_content_focus_idx - 1;
                if let Some(item) = self.pcsx2_bios_list.get(item_idx) {
                    let fn_name = item.filename.clone();
                    let _ = crate::bios_firmware_manager::BiosFirmwareManager::set_active_bios(&fn_name);
                    self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
                    self.audio.play_confirm();
                    self.set_status(format!("✓ Aktif PCSX2 BIOS: {}", fn_name), false);
                }
            } else if self.bios_content_focus_idx == self.pcsx2_bios_list.len() + 1 {
                if !self.is_pcsx2_installed() {
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "Fast Boot ayarını uygulayabilmek için önce PCSX2 emülatörünü kurmalı veya Gereksinimler Merkezinden göstermelisiniz.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                    return;
                }
                self.pcsx2_fast_boot = !self.pcsx2_fast_boot;
                let _ = crate::bios_firmware_manager::BiosFirmwareManager::set_fast_boot(self.pcsx2_fast_boot);
                self.audio.play_confirm();
                self.set_status(format!("PCSX2 Fast Boot: {}", if self.pcsx2_fast_boot { "AÇIK" } else { "KAPALI" }), false);
            } else {
                if !self.is_pcsx2_installed() {
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "Hızlandırma profili uygulayabilmek için önce PCSX2 emülatörünü kurmalı veya Gereksinimler Merkezinden seçmelisiniz.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                    return;
                }
                let profile = match self.bios_content_focus_col {
                    0 => crate::bios_firmware_manager::Pcsx2SpeedProfile::SafeDefault,
                    1 => crate::bios_firmware_manager::Pcsx2SpeedProfile::BalancedMtvu,
                    _ => crate::bios_firmware_manager::Pcsx2SpeedProfile::MaxPerformance,
                };
                self.audio.play_confirm();
                self.apply_pcsx2_speed_profile(profile);
            }
        } else {
            let has_pup = self.selected_ps3_pup_path.is_some();
            if self.bios_content_focus_idx == 0 {
                if self.bios_content_focus_col == 0 {
                    self.audio.play_confirm();
                    self.trigger_ui_dialog("ps3_pup");
                } else if has_pup {
                    self.selected_ps3_pup_path = None;
                    self.audio.play_back();
                    self.set_status("Seçili .PUP dosyası temizlendi.", false);
                }
            } else if has_pup && self.bios_content_focus_idx == 1 {
                if let Some(file) = self.selected_ps3_pup_path.clone() {
                    self.audio.play_confirm();
                    self.install_local_pup_file(file);
                }
            } else {
                self.audio.play_confirm();
                let rpcs3_bin = self
                    .config
                    .games
                    .get("gow_a")
                    .map(|g| g.emulator_bin.as_str())
                    .filter(|s| !s.trim().is_empty());
                match crate::bios_firmware_manager::BiosFirmwareManager::launch_virtual_ps3_vsh_with_bin(rpcs3_bin) {
                    Ok(child) => {
                        self.audio.pause_bgm();
                        self.set_status("🎮 Sanal PlayStation 3 (XMB/VSH) başarıyla başlatıldı!", false);
                        self.running_game = Some(RunningProcessInfo {
                            child,
                            game_title: "PlayStation 3 XMB / VSH".into(),
                            game_id: "ps3_vsh".into(),
                            start_time: Instant::now(),
                            gamemode_guard: crate::platform::LinuxGameModeGuard::acquire(false),
                            log_lines: Default::default(),
                            force_killed_by_user: false,
                        });
                        self.game_transition.enter_running();
                    }
                    Err(e) => {
                        self.audio.play_back();
                        self.set_status(format!("Sanal PS3 başlatılamadı: {}", e), true);
                        self.show_popup(crate::ps4_ui::PopupModal::error("Sanal PS3 Başlatılamadı", e));
                    }
                }
            }
        }
    }

    pub fn activate_current_top_hub_item(&mut self, ctx: Option<&egui::Context>) {
        self.audio.play_confirm();
        match self.top_hub_focus_idx {
            0 => {
                if self.top_hub_focus_col == 0 {
                    self.trigger_ui_dialog("avatar");
                } else {
                    self.config.user_avatar_path.clear();
                    let _ = self.config.save(&self.base_dir);
                    let default_avatar = self.base_dir.join("assets/ui/kratos_avatar.png");
                    if let Some(c) = ctx {
                        let _ = self.textures.reload_avatar(c, &default_avatar);
                    }
                    self.status_msg = Some(("Profil resmi varsayılana sıfırlandı.".to_string(), false));
                }
            }
            1 => {}
            2 => {
                self.open_trophies = true;
            }
            3 => {
                self.top_hub_open = false;
                if self.top_hub_focus_col == 0 {
                    self.launcher_settings_open = true;
                    self.sync_launcher_settings_col();
                } else {
                    self.bios_hub_open = true;
                }
            }
            4 => {
                self.request_exit_flow();
            }
            _ => {}
        }
    }

    pub fn sync_launcher_settings_col(&mut self) {
        self.launcher_settings_focus_col = match self.launcher_settings_focus_idx {
            0 => if self.config.display_mode == "Tam Ekran" { 1 } else { 0 },
            1 => {
                let eff = self.config.effective_refresh_hz(self.hardware.refresh_rate_hz);
                LauncherConfig::REFRESH_RATE_OPTIONS
                    .iter()
                    .position(|&hz| hz == eff)
                    .unwrap_or(0)
            }
            9 => match self.config.controller_prompt_mode {
                crate::gamepad::ControllerPromptMode::PlayStation => 1,
                crate::gamepad::ControllerPromptMode::Xbox => 2,
                crate::gamepad::ControllerPromptMode::Keyboard => 3,
                crate::gamepad::ControllerPromptMode::Auto => 0,
            },
            10 => {
                if self.config.background_theme.color_preset == "custom_rgb" {
                    crate::config::BackgroundThemeConfig::PRESETS.len()
                } else {
                    crate::config::BackgroundThemeConfig::PRESETS
                        .iter()
                        .position(|&(id, _, _, _)| id == self.config.background_theme.color_preset)
                        .unwrap_or(0)
                }
            }
            _ => 0,
        };
    }

    pub fn step_launcher_settings_horizontal(&mut self, dir: i32) {
        match self.launcher_settings_focus_idx {
            0 => {
                self.launcher_settings_focus_col = if dir > 0 { 1 } else { 0 };
                self.audio.play_nav();
            }
            1 => {
                let opts = LauncherConfig::available_refresh_options(self.hardware.refresh_rate_hz);
                if dir > 0 && self.launcher_settings_focus_col + 1 < opts.len() {
                    self.launcher_settings_focus_col += 1;
                    self.audio.play_nav();
                } else if dir < 0 && self.launcher_settings_focus_col > 0 {
                    self.launcher_settings_focus_col -= 1;
                    self.audio.play_nav();
                }
            }
            6 => {
                let delta = (dir as f32) * 0.05;
                self.config.sfx_volume = (self.config.sfx_volume + delta).clamp(0.0, 1.0);
                self.audio.set_sfx_volume(self.config.sfx_volume);
                let _ = self.config.save(&self.base_dir);
                self.audio.play_nav();
            }
            8 => {
                let delta = (dir as f32) * 0.05;
                self.config.music_volume = (self.config.music_volume + delta).clamp(0.0, 1.0);
                self.audio.set_music_volume(self.config.music_volume);
                let _ = self.config.save(&self.base_dir);
                self.audio.play_nav();
            }
            9 => {
                if dir > 0 && self.launcher_settings_focus_col < 3 {
                    self.launcher_settings_focus_col += 1;
                    self.audio.play_nav();
                } else if dir < 0 && self.launcher_settings_focus_col > 0 {
                    self.launcher_settings_focus_col -= 1;
                    self.audio.play_nav();
                }
            }
            10 => {
                let max_c = crate::config::BackgroundThemeConfig::PRESETS.len();
                if dir > 0 && self.launcher_settings_focus_col < max_c {
                    self.launcher_settings_focus_col += 1;
                    self.audio.play_nav();
                } else if dir < 0 && self.launcher_settings_focus_col > 0 {
                    self.launcher_settings_focus_col -= 1;
                    self.audio.play_nav();
                }
            }
            13 => {
                let max_c = if !self.config.background_theme.custom_image_path.trim().is_empty() { 2 } else { 1 };
                if dir > 0 && self.launcher_settings_focus_col < max_c {
                    self.launcher_settings_focus_col += 1;
                    self.audio.play_nav();
                } else if dir < 0 && self.launcher_settings_focus_col > 0 {
                    self.launcher_settings_focus_col -= 1;
                    self.audio.play_nav();
                }
            }
            14 => {
                self.launcher_settings_focus_col = if dir > 0 { 1 } else { 0 };
                self.audio.play_nav();
            }
            _ => {}
        }
    }

    pub fn activate_current_launcher_settings_item(&mut self, ctx: Option<&egui::Context>) {
        match self.launcher_settings_focus_idx {
            0 => {
                self.audio.play_confirm();
                let mode = if self.launcher_settings_focus_col == 1 { "Tam Ekran" } else { "Pencereli" };
                self.set_display_mode(mode, ctx);
                self.set_status(format!("Görüntüleme modu '{}' olarak ayarlandı.", self.config.display_mode), false);
            }
            1 => {
                let detected_hz = self.hardware.refresh_rate_hz.max(60);
                let opts = LauncherConfig::available_refresh_options(detected_hz);
                if let Some(&(hz, unlocked)) = opts.get(self.launcher_settings_focus_col) {
                    if unlocked {
                        self.audio.play_confirm();
                        self.config.target_refresh_hz = hz;
                        let _ = self.config.save(&self.base_dir);
                        self.set_status(format!("Arayüz yenileme hızı {} Hz olarak ayarlandı.", hz), false);
                    } else {
                        self.audio.play_back();
                        self.set_status(
                            format!("{} Hz kilitli: Algılanan ekranınız en fazla {} Hz destekliyor.", hz, detected_hz),
                            true,
                        );
                    }
                }
            }
            2 => {
                self.audio.play_confirm();
                self.config.startup_intro_enabled = !self.config.startup_intro_enabled;
                let _ = self.config.save(&self.base_dir);
                self.set_status(
                    format!(
                        "Açılış animasyonu {}.",
                        if self.config.startup_intro_enabled { "AÇIK" } else { "KAPALI (Doğrudan Ana Ekran)" }
                    ),
                    false,
                );
            }
            3 => {
                self.audio.play_confirm();
                self.config.direct_exit_enabled = !self.config.direct_exit_enabled;
                let _ = self.config.save(&self.base_dir);
                self.set_status(
                    format!(
                        "Doğrudan çıkış {}.",
                        if self.config.direct_exit_enabled { "AÇIK" } else { "KAPALI (Onay Sorulacak)" }
                    ),
                    false,
                );
            }
            4 => {
                self.audio.play_confirm();
                self.cycle_game_sort_mode();
            }
            5 => {
                self.audio.play_confirm();
                self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                self.audio.sfx_enabled = self.config.sound_effects_enabled;
                let _ = self.config.save(&self.base_dir);
            }
            6 => self.step_launcher_settings_horizontal(1),
            7 => {
                self.audio.play_confirm();
                self.config.music_enabled = !self.config.music_enabled;
                self.audio.set_music_enabled(self.config.music_enabled);
                if self.config.music_enabled {
                    self.sync_selected_game_music();
                }
                let _ = self.config.save(&self.base_dir);
            }
            8 => self.step_launcher_settings_horizontal(1),
            9 => {
                self.audio.play_confirm();
                let modes = [
                    (crate::gamepad::ControllerPromptMode::Auto, "Otomatik"),
                    (crate::gamepad::ControllerPromptMode::PlayStation, "PlayStation"),
                    (crate::gamepad::ControllerPromptMode::Xbox, "Xbox"),
                    (crate::gamepad::ControllerPromptMode::Keyboard, "Klavye"),
                ];
                if let Some(&(m, label)) = modes.get(self.launcher_settings_focus_col) {
                    self.config.controller_prompt_mode = m;
                    self.gamepad.prompt_mode = m;
                    let _ = self.config.save(&self.base_dir);
                    self.set_status(format!("Kontrolcü ikonları '{}' olarak ayarlandı.", label), false);
                }
            }
            10 => {
                self.audio.play_confirm();
                if let Some(&(id, label, _, _)) = crate::config::BackgroundThemeConfig::PRESETS.get(self.launcher_settings_focus_col) {
                    self.config.background_theme.color_preset = id.to_string();
                    let _ = self.config.save(&self.base_dir);
                    self.set_status(format!("Arka plan teması '{}' olarak ayarlandı.", label), false);
                } else {
                    self.config.background_theme.color_preset = "custom_rgb".to_string();
                    let _ = self.config.save(&self.base_dir);
                    self.set_status("Özel RGB tema modu seçildi.", false);
                }
            }
            11 => {
                self.audio.play_confirm();
                self.config.background_theme.normal_waves_enabled = !self.config.background_theme.normal_waves_enabled;
                let _ = self.config.save(&self.base_dir);
            }
            12 => {
                self.audio.play_confirm();
                self.config.background_theme.normal_ps_symbols_enabled = !self.config.background_theme.normal_ps_symbols_enabled;
                let _ = self.config.save(&self.base_dir);
            }
            13 => {
                if self.launcher_settings_focus_col == 0 {
                    self.audio.play_confirm();
                    self.trigger_ui_dialog("custom_bg");
                } else if self.launcher_settings_focus_col == 1 {
                    self.audio.play_confirm();
                    self.bg_theme_modal.draft = self.config.background_theme.clone();
                    self.bg_theme_modal.has_unsaved_preview_tex = false;
                    self.bg_theme_modal.preview_discovery = false;
                    self.bg_theme_modal.focus_idx = 0;
                    self.bg_theme_modal.focus_col = 0;
                    self.bg_theme_modal.open = true;
                } else {
                    self.audio.play_back();
                    self.config.background_theme.custom_image_path.clear();
                    self.textures.clear_custom_bg();
                    self.textures.clear_custom_bg_preview();
                    let _ = self.config.save(&self.base_dir);
                    self.set_status("Özel arka plan görseli kaldırıldı.", false);
                }
            }
            14 => {
                self.audio.play_confirm();
                if self.launcher_settings_focus_col == 0 {
                    self.trigger_ui_dialog("backup_export");
                } else {
                    self.trigger_ui_dialog("backup_import");
                }
            }
            15 => {
                self.audio.play_back();
                self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::Step1Checklist { focus_col: 1 };
            }
            _ => {}
        }
    }

    pub fn request_factory_reset_modal(&mut self) {
        self.factory_reset_confirm = crate::ps4_ui::FactoryResetModalStep::Step1Checklist { focus_col: 1 };
    }

    /// Performs complete in-process Factory Reset cleanup (wipes local config, trophy state, logs, custom media)
    /// and starts the PS-style Reset -> Reboot -> Tapered Light-Bar -> Boot Intro -> First-Time Setup sequence.
    pub fn execute_factory_reset(&mut self, ctx: Option<&egui::Context>) {
        crate::log_info!("Fabrika ayarlarına sıfırlama başlatıldı: yerel önbellek ve veriler temizleniyor...");

        // Remove all user-created launcher state / cache files from base_dir (never deletes user ROMs/ISOs)
        for rel in ["gow_hub_config.json", "gow_hub_config.json.tmp", "gow_hub.log", "trophies.json", "trophies_state.json"] {
            let _ = std::fs::remove_file(self.base_dir.join(rel));
        }
        let _ = std::fs::remove_dir_all(self.base_dir.join(".runtime"));
        if let Ok(rd) = std::fs::read_dir(&self.base_dir) {
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("custom_avatar")
                    || name.starts_with("custom_bg")
                    || name.starts_with("gow_hub_config.corrupt.")
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }

        // Reset in-memory configuration & visual/audio/trophy state cleanly
        self.config = LauncherConfig::default_for_os(crate::platform::is_windows());
        self.config.first_run_completed = false;
        let _ = self.config.save(&self.base_dir);

        crate::scanner::invalidate_link_status_cache();
        self.game_music = crate::game_music::GameMusicLoader::new();
        self.last_music_source_key.clear();
        self.music_debounce_until = None;
        self.audio.pause_bgm();
        self.audio.sfx_enabled = self.config.sound_effects_enabled;
        self.audio.set_sfx_volume(self.config.sfx_volume);
        self.audio.set_music_volume(self.config.music_volume);

        if let Ok(mut mgr) = self.trophy_manager.lock() {
            *mgr = crate::trophy::TrophyManager::new(&self.base_dir);
        }

        self.textures.clear_custom_bg();
        self.textures.clear_custom_bg_preview();
        self.textures.clear_avatar_preview();
        if let Some(c) = ctx {
            let default_avatar = self.base_dir.join("assets/ui/kratos_avatar.png");
            if default_avatar.is_file() {
                let _ = self.textures.reload_avatar(c, &default_avatar);
            }
        }

        // Close all drawers/modals and zero their slide animations immediately so nothing flashes on boot!
        self.launcher_settings_open = false;
        self.anim_launcher_settings_progress = 0.0;
        self.top_hub_open = false;
        self.anim_top_hub_progress = 0.0;
        self.hub_open = false;
        self.anim_hub_progress = 0.0;
        self.bios_hub_open = false;
        self.anim_bios_hub_progress = 0.0;
        self.requirements_hub_open = false;
        self.anim_requirements_hub_progress = 0.0;
        self.requirements_content_focus_col = 0;
        self.library_hub_open = false;
        self.anim_library_hub_progress = 0.0;
        self.library_entry_timer = 0.0;
        self.library_card_anim.reset();
        self.library_filter = crate::ps4_ui::LibraryFilterMode::All;
        self.library_header_focus = None;
        self.library_setup_game_id = None;
        self.open_settings = false;
        self.open_story = false;
        self.open_trophies = false;
        self.open_exit_confirm = false;
        self.popup_modal = None;
        self.status_msg = None;
        self.avatar_crop_modal.open = false;
        self.image_crop_modal.open = false;
        self.bg_theme_modal.open = false;
        self.game_transition = crate::ps4_ui::GameTransitionAnim::new();
        self.shader_splash = ShaderSplashState::new();
        self.pending_launch_game = None;
        self.running_game = None;
        self.home_tour = crate::ps4_ui::HomeTourState::default();
        self.initial_setup = crate::ps4_ui::InitialSetupWizardState::default();

        self.refresh_visible_games();
        self.selected_index = SYSTEM_CARD_COUNT; // Kütüphane card on clean 0-game Home
        self.bg_fade = BgFadeManager::new(0);
        self.library_bg_fade = BgFadeManager::new(SYSTEM_CARD_COUNT);

        self.factory_reset_anim.start();
    }

    pub fn complete_initial_setup(&mut self) {
        if self.config.user_profile_name.trim().is_empty() {
            self.config.user_profile_name = "ScreamAngel".to_string();
        }
        self.config.first_run_completed = true;
        let _ = self.config.save(&self.base_dir);
        self.initial_setup.active = false;
        self.refresh_visible_games();
        self.selected_index = self.library_card_index();
        self.bg_fade.set_target(self.selected_index);
        self.startup_intro = crate::ps4_ui::StartupIntroAnim::new(false); // Fast CardIntro onto Home
        self.home_tour = crate::ps4_ui::HomeTourState {
            active: true,
            step: 0,
            focus_col: 2,
        };
        if self.audio.music_enabled {
            self.audio.play_calm_menu();
        }
        self.audio.play_confirm();
    }

    pub fn handle_initial_setup_nav(
        &mut self,
        ctx: Option<&egui::Context>,
        nav: i32,
        horiz: i32,
        confirm: bool,
        cancel: bool,
    ) {
        if !self.initial_setup.active {
            return;
        }
        let step = self.initial_setup.step.min(3);
        let nav_row = match step {
            0 => 1,
            1 => 3,
            2 => 2,
            _ => 4,
        };
        let detected_hz = self.hardware.refresh_rate_hz.max(60);
        let hz_opts_len = LauncherConfig::available_refresh_options(detected_hz).len();
        let max_cols_for_row = |s: usize, r: usize| -> usize {
            match s {
                0 => match r {
                    0 => if self.config.user_avatar_path.trim().is_empty() { 1 } else { 2 },
                    _ => 1,
                },
                1 => match r {
                    0 => crate::config::BackgroundThemeConfig::PRESETS.len(),
                    3 => 2,
                    _ => 1,
                },
                2 => match r {
                    0 => 2,
                    1 => hz_opts_len,
                    _ => 2,
                },
                _ => match r {
                    4 => 2,
                    _ => 1,
                },
            }
        };

        if cancel && step > 0 {
            self.initial_setup.step -= 1;
            self.initial_setup.focus_idx = 0;
            self.initial_setup.focus_col = 0;
            self.audio.play_back();
            return;
        }

        if nav < 0 && self.initial_setup.focus_idx > 0 {
            self.initial_setup.focus_idx -= 1;
            let mc = max_cols_for_row(step, self.initial_setup.focus_idx);
            self.initial_setup.focus_col = self.initial_setup.focus_col.min(mc.saturating_sub(1));
            self.audio.play_nav();
            return;
        }
        if nav > 0 && self.initial_setup.focus_idx < nav_row {
            self.initial_setup.focus_idx += 1;
            let mc = max_cols_for_row(step, self.initial_setup.focus_idx);
            self.initial_setup.focus_col = self.initial_setup.focus_col.min(mc.saturating_sub(1));
            self.audio.play_nav();
            return;
        }

        let mc = max_cols_for_row(step, self.initial_setup.focus_idx);
        if horiz < 0 && self.initial_setup.focus_col > 0 {
            self.initial_setup.focus_col -= 1;
            self.audio.play_nav();
            return;
        }
        if horiz > 0 && self.initial_setup.focus_col + 1 < mc {
            self.initial_setup.focus_col += 1;
            self.audio.play_nav();
            return;
        }

        if confirm {
            if self.initial_setup.focus_idx == nav_row {
                let is_back = step > 0 && self.initial_setup.focus_col == 0;
                if is_back {
                    self.initial_setup.step -= 1;
                    self.initial_setup.focus_idx = 0;
                    self.initial_setup.focus_col = 0;
                    self.audio.play_back();
                } else if step >= 3 {
                    self.complete_initial_setup();
                } else {
                    self.initial_setup.step += 1;
                    self.initial_setup.focus_idx = 0;
                    self.initial_setup.focus_col = 0;
                    self.audio.play_confirm();
                }
                return;
            }

            match step {
                0 => {
                    if self.initial_setup.focus_col == 0 {
                        self.audio.play_confirm();
                        self.trigger_ui_dialog("avatar");
                    } else {
                        self.config.user_avatar_path.clear();
                        if let Some(c) = ctx {
                            let _ = self.textures.reload_avatar(c, &self.base_dir.join("assets/ui/kratos_avatar.png"));
                        }
                        self.audio.play_back();
                    }
                }
                1 => match self.initial_setup.focus_idx {
                    0 => {
                        if let Some(&(id, _, _, _)) = crate::config::BackgroundThemeConfig::PRESETS.get(self.initial_setup.focus_col) {
                            self.config.background_theme.color_preset = id.to_string();
                            self.audio.play_confirm();
                        }
                    }
                    1 => {
                        self.config.background_theme.normal_waves_enabled = !self.config.background_theme.normal_waves_enabled;
                        self.audio.play_confirm();
                    }
                    2 => {
                        self.config.background_theme.normal_ps_symbols_enabled = !self.config.background_theme.normal_ps_symbols_enabled;
                        self.audio.play_confirm();
                    }
                    _ => {}
                },
                2 => match self.initial_setup.focus_idx {
                    0 => {
                        let mode = if self.initial_setup.focus_col == 1 { "Tam Ekran" } else { "Pencereli" };
                        self.set_display_mode(mode, ctx);
                        self.audio.play_confirm();
                    }
                    1 => {
                        let opts = LauncherConfig::available_refresh_options(detected_hz);
                        if let Some(&(hz, unlocked)) = opts.get(self.initial_setup.focus_col) {
                            if unlocked {
                                self.config.target_refresh_hz = hz;
                                self.audio.play_confirm();
                            } else {
                                self.audio.play_back();
                            }
                        }
                    }
                    _ => {}
                },
                _ => match self.initial_setup.focus_idx {
                    0 => {
                        self.config.sound_effects_enabled = !self.config.sound_effects_enabled;
                        self.audio.sfx_enabled = self.config.sound_effects_enabled;
                        self.audio.play_confirm();
                    }
                    1 => {
                        self.config.music_enabled = !self.config.music_enabled;
                        self.audio.set_music_enabled(self.config.music_enabled);
                        self.audio.play_confirm();
                    }
                    2 => {
                        self.config.direct_exit_enabled = !self.config.direct_exit_enabled;
                        self.audio.play_confirm();
                    }
                    3 => {
                        self.config.game_sort_mode = self.config.game_sort_mode.next();
                        self.audio.play_nav();
                    }
                    _ => {}
                },
            }
        }
    }

    pub fn sync_home_tour_highlight(&mut self) {
        if !self.home_tour.active {
            return;
        }
        let target = match self.home_tour.step {
            0 => self.library_card_index(),
            1 => 3, // Gereksinimler
            2 => 2, // Launcher Ayarları
            _ => self.library_card_index(),
        };
        if self.selected_index != target {
            self.selected_index = target;
            self.bg_fade.set_target(target);
        }
    }

    pub fn handle_home_tour_nav(&mut self, horiz: i32, confirm: bool, cancel: bool) {
        if !self.home_tour.active {
            return;
        }
        if cancel {
            self.home_tour.active = false;
            self.audio.play_back();
            return;
        }
        let min_col = if self.home_tour.step > 0 { 0 } else { 1 };
        if horiz < 0 && self.home_tour.focus_col > min_col {
            self.home_tour.focus_col -= 1;
            self.audio.play_nav();
            return;
        }
        if horiz > 0 && self.home_tour.focus_col < 2 {
            self.home_tour.focus_col += 1;
            self.audio.play_nav();
            return;
        }
        if confirm {
            match self.home_tour.focus_col {
                0 if self.home_tour.step > 0 => {
                    self.home_tour.step -= 1;
                    if self.home_tour.step == 0 && self.home_tour.focus_col == 0 {
                        self.home_tour.focus_col = 2;
                    }
                    self.sync_home_tour_highlight();
                    self.audio.play_nav();
                }
                1 => {
                    self.home_tour.active = false;
                    self.audio.play_back();
                }
                _ => {
                    if self.home_tour.step + 1 < 4 {
                        self.home_tour.step += 1;
                        self.sync_home_tour_highlight();
                        self.audio.play_confirm();
                    } else {
                        self.home_tour.active = false;
                        self.audio.play_confirm();
                    }
                }
            }
        }
    }

    /// Handles drag & drop files and folders dropped directly onto the window
    pub fn handle_dropped_path(&mut self, path: PathBuf) {
        let target_game_id: Option<String> = if let Some(gid) = self.library_setup_game_id.clone() {
            if crate::scanner::validate_game_path_for_id(&gid, &path).is_ok() {
                Some(gid)
            } else {
                self.identify_game_for_path(&path).or(Some(gid))
            }
        } else if self.selected_index >= SYSTEM_CARD_COUNT && !self.is_library_card_selected() {
            let cur_id = self.games[self.selected_index - SYSTEM_CARD_COUNT].id;
            if crate::scanner::validate_game_path_for_id(cur_id, &path).is_ok() {
                Some(cur_id.to_string())
            } else {
                self.identify_game_for_path(&path).or_else(|| Some(cur_id.to_string()))
            }
        } else {
            self.identify_game_for_path(&path)
        };

        if let Some(game_id) = target_game_id {
            match crate::scanner::validate_game_path_for_id(&game_id, &path) {
                Ok(valid_path) => {
                    self.finalize_game_path_assignment(&game_id, valid_path);
                }
                Err(err) => {
                    self.audio.play_back();
                    self.set_status(&err, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Uyumsuz Oyun Dosyası", err));
                }
            }
        } else {
            self.audio.play_back();
            self.status_msg = Some((
                "Sürüklenen dosya veya klasör herhangi bir God of War oyunu ile eşleştirilemedi.".into(),
                true,
            ));
        }
    }

    fn identify_game_for_path(&self, path: &Path) -> Option<String> {
        let name_lower = path.file_name().and_then(|n| n.to_str()).map(|n| n.to_lowercase()).unwrap_or_default();
        let path_str_lower = path.to_string_lossy().to_lowercase();

        // 1. Ascension check
        if path_str_lower.contains("ascension")
            || path.join("PS3_GAME").is_dir()
            || path.join("ps3_game").is_dir()
            || path.join("PS3_DISC.SFB").is_file()
        {
            return Some("gow_a".to_string());
        }

        // 2. GOW3 check
        if name_lower == "eboot.bin"
            || path_str_lower.contains("cusa01715")
            || crate::scanner::is_valid_gow3_dir(path)
        {
            return Some("gow3".to_string());
        }

        // 3. PSP Ghost of Sparta
        if (name_lower.ends_with(".iso") || name_lower.ends_with(".cso"))
            && (name_lower.contains("ghost") || name_lower.contains("sparta") || name_lower.contains("gos"))
        {
            return Some("gow_gos".to_string());
        }

        // 4. PSP Chains of Olympus
        if (name_lower.ends_with(".iso") || name_lower.ends_with(".cso"))
            && (name_lower.contains("chains") || name_lower.contains("olympus") || name_lower.contains("coo"))
        {
            return Some("gow_coo".to_string());
        }

        // 5. PS2 God of War 2
        if (name_lower.ends_with(".iso") || name_lower.ends_with(".chd") || name_lower.ends_with(".bin"))
            && (name_lower.contains(" ii")
                || name_lower.contains(" 2")
                || name_lower.contains("gow2")
                || name_lower.contains("gow 2"))
        {
            return Some("gow2".to_string());
        }

        // 6. PS2 God of War 1
        if (name_lower.ends_with(".iso") || name_lower.ends_with(".chd") || name_lower.ends_with(".bin"))
            && (name_lower.contains("god of war")
                || name_lower.contains("gow1")
                || name_lower.contains("gow 1"))
        {
            return Some("gow1".to_string());
        }

        None
    }

    /// Reveals the game's file or directory in native system file manager
    pub fn reveal_game_location(&self, game_id: &str) {
        if let Some(cfg) = self.config.games.get(game_id) {
            if !cfg.game_path.is_empty() {
                let p = Path::new(&cfg.game_path);
                let dir = if p.is_dir() {
                    p
                } else if let Some(parent) = p.parent() {
                    parent
                } else {
                    p
                };
                let _ = crate::platform::open_path_in_file_manager(dir);
            }
        }
    }

    /// Resets the game path link for a game
    pub fn reset_game_path(&mut self, game_id: &str) {
        if let Some(cfg) = self.config.games.get_mut(game_id) {
            cfg.game_path.clear();
            crate::scanner::invalidate_link_status_cache();
            let _ = self.config.save(&self.base_dir);
            self.refresh_visible_games();
            self.audio.play_confirm();
            self.status_msg = Some(("Oyun dosya yolu bağlantısı sıfırlandı ve Ana Menüden gizlendi.".into(), false));
        }
    }

    pub fn load_ascension_data(path_str: &str) -> (
        Option<crate::param_sfo::ParamSfo>,
        crate::rpcs3_config::Rpcs3GameConfig,
        Vec<crate::rpcs3_config::Rpcs3PatchItem>,
    ) {
        let p = Path::new(path_str);
        let sfo_candidates = [
            p.join("PS3_GAME/PARAM.SFO"),
            p.join("PARAM.SFO"),
        ];

        let mut disc_sfo_opt = None;
        for c in &sfo_candidates {
            if c.is_file() {
                if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_file(c) {
                    disc_sfo_opt = Some(sfo);
                    break;
                }
            }
        }

        let title_id = disc_sfo_opt
            .as_ref()
            .map(|s| s.title_id.clone())
            .unwrap_or_else(|| "BCES01741".into());

        // Check RPCS3 dev_hdd0 game update folder (cross-platform Linux & Windows)
        let rpcs3_root = crate::platform::locate_rpcs3_config_dir();
        let mut hdd_candidates = vec![
            rpcs3_root.join(format!("dev_hdd0/game/{}/PARAM.SFO", title_id)),
        ];
        if let Some(home) = crate::platform::user_home_dir() {
            hdd_candidates.push(home.join(format!(".config/rpcs3/dev_hdd0/game/{}/PARAM.SFO", title_id)));
            hdd_candidates.push(home.join(format!(".var/app/net.rpcs3.RPCS3/config/rpcs3/dev_hdd0/game/{}/PARAM.SFO", title_id)));
            hdd_candidates.push(home.join(format!("Games/PS3/PS3/dev_hdd0/game/{}/PARAM.SFO", title_id)));
        }

        let mut hdd_sfo_opt = None;
        let mut hdd_path_opt = None;
        for h in &hdd_candidates {
            if h.is_file() {
                if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_file(h) {
                    hdd_sfo_opt = Some(sfo);
                    hdd_path_opt = Some(h.clone());
                    break;
                }
            }
        }

        let final_sfo = if let Some(mut disc) = disc_sfo_opt {
            disc.disc_version = if !disc.app_ver.is_empty() {
                disc.app_ver.clone()
            } else {
                disc.version.clone()
            };
            if let Some(hdd) = hdd_sfo_opt {
                disc.is_rpcs3_patch_active = true;
                disc.active_version = if !hdd.app_ver.is_empty() {
                    hdd.app_ver
                } else {
                    hdd.version
                };
                disc.rpcs3_patch_path = hdd_path_opt;
            } else {
                disc.is_rpcs3_patch_active = false;
                disc.active_version = disc.disc_version.clone();
            }
            Some(disc)
        } else if let Some(mut hdd) = hdd_sfo_opt {
            hdd.is_rpcs3_patch_active = true;
            hdd.disc_version = "01.00".into();
            hdd.active_version = if !hdd.app_ver.is_empty() {
                hdd.app_ver.clone()
            } else {
                hdd.version.clone()
            };
            hdd.rpcs3_patch_path = hdd_path_opt;
            Some(hdd)
        } else {
            None
        };

        let active_ver = final_sfo
            .as_ref()
            .map(|s| s.effective_version().to_string())
            .unwrap_or_else(|| "01.00".into());

        let rpcs3_cfg = crate::rpcs3_config::Rpcs3GameConfig::load(&title_id);
        let patches = crate::rpcs3_config::Rpcs3PatchEngine::get_available_patches(&title_id, &active_ver);

        (final_sfo, rpcs3_cfg, patches)
    }

    pub fn reload_ascension_metadata(&mut self) {
        let gow_a_path = self.config.games.get("gow_a").map(|g| g.game_path.as_str()).unwrap_or("");
        let (sfo, cfg, patches) = Self::load_ascension_data(gow_a_path);
        self.ascension_sfo = sfo;
        self.ascension_rpcs3_cfg = cfg;
        self.ascension_patches = patches;
    }

    pub fn select_pcsx2_bios(&mut self, filename: &str) {
        if let Err(e) = crate::bios_firmware_manager::BiosFirmwareManager::set_active_bios(filename) {
            self.status_msg = Some((format!("BIOS seçimi başarısız: {}", e), true));
        } else {
            self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
            self.last_bios_scan_time = Instant::now();
            self.status_msg = Some((format!("⚡ PCSX2 aktif BIOS olarak '{}' seçildi!", filename), false));
        }
    }

    pub fn toggle_pcsx2_fast_boot(&mut self, enabled: bool) {
        if let Err(e) = crate::bios_firmware_manager::BiosFirmwareManager::set_fast_boot(enabled) {
            self.status_msg = Some((format!("Fast Boot kaydedilemedi: {}", e), true));
        } else {
            self.pcsx2_fast_boot = enabled;
            let status = if enabled { "Etkinleştirildi (Açılış logosu atlanacak)" } else { "Devre Dışı" };
            self.status_msg = Some((format!("⚡ PCSX2 Hızlı Başlatma (Fast Boot): {}", status), false));
        }
    }

    pub fn apply_pcsx2_speed_profile(&mut self, profile: crate::bios_firmware_manager::Pcsx2SpeedProfile) {
        if let Err(e) = crate::bios_firmware_manager::BiosFirmwareManager::apply_speedhack_profile(profile) {
            self.status_msg = Some((format!("Hızlandırma profili uygulanamadı: {}", e), true));
        } else {
            let name = match profile {
                crate::bios_firmware_manager::Pcsx2SpeedProfile::SafeDefault => "Varsayılan / Güvenli",
                crate::bios_firmware_manager::Pcsx2SpeedProfile::BalancedMtvu => "Dengeli Hızlandırma (MTVU Açık)",
                crate::bios_firmware_manager::Pcsx2SpeedProfile::MaxPerformance => "Maksimum Performans (Extreme)",
            };
            self.status_msg = Some((format!("⚡ PCSX2 motor profili '{}' başarıyla uygulandı!", name), false));
        }
    }

    pub fn start_pup_download_and_install(&mut self) {
        if self.fw_task_active {
            return;
        }

        self.fw_task_active = true;
        self.fw_task_name = "Sony PS3 Resmi Firmware 4.91 İndiriliyor & Kuruluyor".to_string();
        self.fw_progress_pct = 0.0;
        self.fw_task_msg = "Sony CDN sunucusuna bağlanılıyor...".to_string();

        let tx = self.fw_task_tx.clone();
        let rpcs3_bin_override = self
            .config
            .games
            .get("gow_a")
            .map(|g| g.emulator_bin.clone())
            .filter(|s| !s.trim().is_empty());

        std::thread::spawn(move || {
            let cache_dir = crate::platform::locate_rpcs3_cache_dir();
            let _ = std::fs::create_dir_all(&cache_dir);
            let dest_file = cache_dir.join("PS3UPDAT.PUP");
            let part_file = cache_dir.join("PS3UPDAT.PUP.part");

            let url = crate::bios_firmware_manager::BiosFirmwareManager::get_official_firmware_url();
            let total_bytes: u64 = 206_197_916; // ~196.6 MB

            // Reuse existing valid PS3UPDAT.PUP if already downloaded cleanly
            let has_valid_cached = dest_file.is_file()
                && std::fs::metadata(&dest_file).map(|m| m.len() > 150_000_000).unwrap_or(false)
                && std::fs::File::open(&dest_file)
                    .ok()
                    .and_then(|mut f| {
                        use std::io::Read;
                        let mut magic = [0u8; 5];
                        f.read_exact(&mut magic).ok().map(|_| &magic == b"SCEUF")
                    })
                    .unwrap_or(false);

            if !has_valid_cached {
                let _ = std::fs::remove_file(&part_file);
                crate::log_info!("PS3 Firmware indiriliyor: {} -> {}", url, part_file.display());

                let mut curl_cmd = std::process::Command::new("curl");
                crate::platform::hide_console_window(&mut curl_cmd);
                let mut child = match curl_cmd
                    .args(["-L", "-f", "-s", "-o", part_file.to_str().unwrap_or(""), url])
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(HubTaskProgress::Error(format!("curl başlatılamadı: {}", e)));
                        return;
                    }
                };

                loop {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let cur_size = std::fs::metadata(&part_file).map(|m| m.len()).unwrap_or(0);
                    let pct = (cur_size as f32 / total_bytes as f32 * 100.0).clamp(0.0, 99.0);
                    let cur_mb = cur_size as f32 / (1024.0 * 1024.0);
                    let total_mb = total_bytes as f32 / (1024.0 * 1024.0);

                    let _ = tx.send(HubTaskProgress::Progress {
                        percent: pct,
                        msg: format!("{:.1} MB / {:.1} MB (%{:.0})", cur_mb, total_mb, pct),
                    });

                    if let Ok(Some(status)) = child.try_wait() {
                        if status.success() && part_file.is_file() {
                            if let Err(e) = std::fs::rename(&part_file, &dest_file) {
                                let _ = std::fs::copy(&part_file, &dest_file);
                                let _ = std::fs::remove_file(&part_file);
                                crate::log_info!("PUP rename fallback ({}): {}", dest_file.display(), e);
                            }
                            break;
                        } else {
                            let _ = std::fs::remove_file(&part_file);
                            let _ = tx.send(HubTaskProgress::Error("Firmware indirme işlemi başarısız oldu.".into()));
                            return;
                        }
                    }
                }
            } else {
                crate::log_info!("Önbellekteki geçerli PS3UPDAT.PUP yeniden kullanılıyor: {}", dest_file.display());
            }

            let _ = tx.send(HubTaskProgress::Progress {
                percent: 100.0,
                msg: "İndirme tamamlandı! RPCS3'e kuruluyor (rpcs3 --installfw)...".into(),
            });

            match crate::bios_firmware_manager::BiosFirmwareManager::install_firmware_pup_with_bin(
                &dest_file,
                rpcs3_bin_override.as_deref(),
            ) {
                Ok(_) => {
                    let fw_info = crate::bios_firmware_manager::BiosFirmwareManager::detect_ps3_firmware();
                    let ver_label = if fw_info.is_installed {
                        fw_info.version_str
                    } else {
                        "resmi sürüm".to_string()
                    };
                    let _ = tx.send(HubTaskProgress::Complete(format!(
                        "PlayStation 3 Firmware ({}) başarıyla kuruldu ve RPCS3'e entegre edildi!",
                        ver_label
                    )));
                }
                Err(e) => {
                    let _ = tx.send(HubTaskProgress::Error(format!("Firmware RPCS3'e kurulamadı: {}", e)));
                }
            }
        });
    }

    pub fn install_local_pup_file(&mut self, pup_path: PathBuf) {
        if self.fw_task_active {
            return;
        }

        self.fw_task_active = true;
        self.fw_task_name = "Yerel PS3UPDAT.PUP Kuruluyor".to_string();
        self.fw_progress_pct = 50.0;
        self.fw_task_msg = format!("RPCS3'e enjekte ediliyor: {}", pup_path.file_name().unwrap_or_default().to_string_lossy());

        let tx = self.fw_task_tx.clone();
        let rpcs3_bin_override = self
            .config
            .games
            .get("gow_a")
            .map(|g| g.emulator_bin.clone())
            .filter(|s| !s.trim().is_empty());

        std::thread::spawn(move || {
            match crate::bios_firmware_manager::BiosFirmwareManager::install_firmware_pup_with_bin(
                &pup_path,
                rpcs3_bin_override.as_deref(),
            ) {
                Ok(_) => {
                    let _ = tx.send(HubTaskProgress::Complete("Yerel PlayStation 3 Firmware başarıyla kuruldu!".into()));
                }
                Err(e) => {
                    let _ = tx.send(HubTaskProgress::Error(format!("PUP kurulum hatası: {}", e)));
                }
            }
        });
    }

    pub fn check_ascension_updates_async(&mut self) {
        if self.ascension_checking_update {
            return;
        }

        self.ascension_checking_update = true;
        self.ascension_update_status = Some("PlayStation Update XML API sorgulanıyor...".into());

        let title_id = self.ascension_sfo.as_ref().map(|s| s.title_id.clone()).unwrap_or_else(|| "BCES01741".into());
        let app_ver = self.ascension_sfo.as_ref().map(|s| s.effective_version().to_string()).unwrap_or_else(|| "01.00".into());

        let (tx, rx) = std::sync::mpsc::channel();
        self.ascension_update_rx = Some(rx);

        std::thread::spawn(move || {
            let res = crate::rpcs3_config::Ps3UpdateEngine::check_updates(&title_id, &app_ver);
            let _ = tx.send(res);
        });
    }

    pub fn start_pkg_download_and_install(&mut self, pkg_url: String, pkg_ver: String, total_bytes: u64) {
        if self.pkg_download_active {
            return;
        }

        self.pkg_download_active = true;
        self.pkg_task_msg = format!("God of War: Ascension v{} güncellemesi indiriliyor...", pkg_ver);
        self.pkg_progress_pct = 0.0;

        let tx = self.pkg_task_tx.clone();
        let title_id = self.ascension_sfo.as_ref().map(|s| s.title_id.clone()).unwrap_or_else(|| "BCES01741".into());
        let rpcs3_bin_override = self
            .config
            .games
            .get("gow_a")
            .map(|g| g.emulator_bin.clone())
            .filter(|s| !s.trim().is_empty());

        std::thread::spawn(move || {
            let cache_dir = crate::platform::locate_rpcs3_cache_dir().join("updates");
            let _ = std::fs::create_dir_all(&cache_dir);
            let dest_file = cache_dir.join(format!("{}_{}.pkg", title_id, pkg_ver));
            let part_file = cache_dir.join(format!("{}_{}.pkg.part", title_id, pkg_ver));

            let total_size = if total_bytes > 0 { total_bytes } else { 50_000_000 };

            // Check if exact, valid PKG is already cached on disk (avoids re-downloading 655-950 MB!)
            let is_cached_valid = dest_file.is_file()
                && (total_bytes == 0 || std::fs::metadata(&dest_file).map(|m| m.len() == total_bytes).unwrap_or(false))
                && std::fs::File::open(&dest_file)
                    .ok()
                    .and_then(|mut f| {
                        use std::io::Read;
                        let mut magic = [0u8; 4];
                        f.read_exact(&mut magic).ok().map(|_| &magic == b"\x7fPKG")
                    })
                    .unwrap_or(false);

            if !is_cached_valid {
                let _ = std::fs::remove_file(&part_file);
                crate::log_info!("PKG güncellemesi indiriliyor: {} -> {}", pkg_url, part_file.display());

                let mut curl_cmd = std::process::Command::new("curl");
                crate::platform::hide_console_window(&mut curl_cmd);
                let mut child = match curl_cmd
                    .args(["-L", "-k", "-f", "-s", "-o", part_file.to_str().unwrap_or(""), &pkg_url])
                    .spawn()
                {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(HubTaskProgress::Error(format!("curl başlatılamadı: {}", e)));
                        return;
                    }
                };

                loop {
                    std::thread::sleep(std::time::Duration::from_millis(250));
                    let cur_size = std::fs::metadata(&part_file).map(|m| m.len()).unwrap_or(0);
                    let pct = (cur_size as f32 / total_size as f32 * 100.0).clamp(0.0, 99.0);
                    let cur_mb = cur_size as f32 / (1024.0 * 1024.0);
                    let total_mb = total_size as f32 / (1024.0 * 1024.0);

                    let _ = tx.send(HubTaskProgress::Progress {
                        percent: pct,
                        msg: format!("{:.1} MB / {:.1} MB (%{:.0})", cur_mb, total_mb, pct),
                    });

                    if let Ok(Some(status)) = child.try_wait() {
                        let final_size = std::fs::metadata(&part_file).map(|m| m.len()).unwrap_or(0);
                        let size_ok = total_bytes == 0 || final_size == total_bytes;
                        if status.success() && part_file.is_file() && final_size > 1024 && size_ok {
                            if let Err(e) = std::fs::rename(&part_file, &dest_file) {
                                let _ = std::fs::copy(&part_file, &dest_file);
                                let _ = std::fs::remove_file(&part_file);
                                crate::log_info!("PKG rename fallback ({}): {}", dest_file.display(), e);
                            }
                            break;
                        } else {
                            let _ = std::fs::remove_file(&part_file);
                            let msg = if !size_ok {
                                format!(
                                    "PKG eksik indirildi ({} / {} bayt). Lütfen tekrar deneyin.",
                                    final_size, total_bytes
                                )
                            } else {
                                format!("PKG indirme işlemi başarısız oldu (curl çıkış kodu: {}).", status)
                            };
                            let _ = tx.send(HubTaskProgress::Error(msg));
                            return;
                        }
                    }
                }
            } else {
                crate::log_info!(
                    "Önbellekteki doğrulanmış PKG yeniden kullanılıyor: {} ({} bayt)",
                    dest_file.display(),
                    total_bytes
                );
            }

            let _ = tx.send(HubTaskProgress::Progress {
                percent: 100.0,
                msg: format!(
                    "PKG v{} hazır! RPCS3'e kuruluyor (büyük paketlerde 1-3 dk sürebilir)...",
                    pkg_ver
                ),
            });

            match crate::rpcs3_config::Ps3UpdateEngine::install_pkg_with_options(
                &dest_file,
                rpcs3_bin_override.as_deref(),
                Some(&pkg_ver),
            ) {
                Ok(_) => {
                    let _ = tx.send(HubTaskProgress::Complete(format!(
                        "God of War: Ascension v{} güncellemesi başarıyla kuruldu!",
                        pkg_ver
                    )));
                }
                Err(e) => {
                    let _ = tx.send(HubTaskProgress::Error(format!("PKG RPCS3'e kurulamadı: {}", e)));
                }
            }
        });
    }

    pub fn toggle_ascension_patch(&mut self, key: &'static str, enabled: bool) {
        let title_id = self.ascension_sfo.as_ref().map(|s| s.title_id.as_str()).unwrap_or("BCES01741");
        let version = self.ascension_sfo.as_ref().map(|s| s.effective_version()).unwrap_or("01.00");

        if let Err(e) = crate::rpcs3_config::Rpcs3PatchEngine::set_patch_state(title_id, version, key, enabled) {
            self.status_msg = Some((format!("Yama ayarlanamadı: {}", e), true));
        } else {
            for patch in &mut self.ascension_patches {
                if patch.key == key {
                    patch.enabled = enabled;
                    let st = if enabled { "Etkinleştirildi" } else { "Devre Dışı Bırakıldı" };
                    self.status_msg = Some((format!("🧩 Ascension Yaması '{}': {}", patch.title, st), false));
                    break;
                }
            }
        }
    }

    pub fn save_ascension_rpcs3_config(&mut self) {
        let title_id = self.ascension_sfo.as_ref().map(|s| s.title_id.as_str()).unwrap_or("BCES01741");
        if let Err(e) = self.ascension_rpcs3_cfg.save(title_id) {
            self.status_msg = Some((format!("RPCS3 yapılandırması kaydedilemedi: {}", e), true));
        } else {
            self.status_msg = Some((format!("💾 Ascension özel RPCS3 yapılandırması (config_{}.yml) kaydedildi!", title_id), false));
        }
    }
}

impl eframe::App for LauncherHubApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [4.0 / 255.0, 8.0 / 255.0, 18.0 / 255.0, 1.0]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let prev_hub_open = self.hub_open;
        let prev_hub_tab = self.hub_tab;
        let prev_req_open = self.requirements_hub_open;
        let prev_req_item = self.requirements_selected_item;
        let prev_top_open = self.top_hub_open;
        let prev_selected_index = self.selected_index;

        let ctx = ui.ctx().clone();

        if !self.initial_display_mode_applied {
            self.initial_display_mode_applied = true;
            self.apply_display_mode_viewport(&ctx);
            if self.config.display_mode == "Tam Ekran" {
                self.pending_fullscreen_restore_until = Some(Instant::now() + std::time::Duration::from_millis(800));
                self.last_fullscreen_restore_attempt = Some(Instant::now());
            }
        }

        if self.pending_display_mode_sync && self.running_game.is_none() {
            self.pending_display_mode_sync = false;
            self.apply_display_mode_viewport(&ctx);
        }

        if self.should_exit {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }

        // Check async import result
        if let Some(ref rx) = self.import_rx {
            if let Ok(res) = rx.try_recv() {
                self.import_in_progress = false;
                self.import_rx = None;
                match res {
                    Ok((saves, shaders)) => {
                        self.audio.play_confirm();
                        self.status_msg = Some((
                            format!("✓ İçe aktarma başarılı! {} adet save ve {} adet shader senkronize edildi.", saves, shaders),
                            false,
                        ));
                    }
                    Err(e) => {
                        self.audio.play_back();
                        self.status_msg = Some((format!("İçe aktarma hatası: {}", e), true));
                    }
                }
                ctx.request_repaint();
            }
        }

        // Auto-expire transient green/red status messages after 4.5 seconds
        if self.status_msg != self.last_seen_status_msg {
            self.last_seen_status_msg = self.status_msg.clone();
            self.status_msg_set_at = if self.status_msg.is_some() {
                Some(Instant::now())
            } else {
                None
            };
        }
        if let Some(set_at) = self.status_msg_set_at {
            if set_at.elapsed() >= std::time::Duration::from_secs(4) {
                self.status_msg = None;
                self.last_seen_status_msg = None;
                self.status_msg_set_at = None;
            }
        }

        // Poll Firmware Tasks
        while let Ok(msg) = self.fw_task_rx.try_recv() {
            match msg {
                HubTaskProgress::Progress { percent, msg } => {
                    self.fw_progress_pct = percent;
                    self.fw_task_msg = msg;
                    ctx.request_repaint();
                }
                HubTaskProgress::Complete(msg) => {
                    self.fw_task_active = false;
                    self.fw_progress_pct = 100.0;
                    self.ps3_firmware_info = crate::bios_firmware_manager::BiosFirmwareManager::detect_ps3_firmware();
                    self.set_status(&msg, false);
                    self.show_popup(crate::ps4_ui::PopupModal::success("PS3 Firmware Kurulumu Tamamlandı", msg));
                    self.audio.play_confirm();
                    ctx.request_repaint();
                }
                HubTaskProgress::Error(err) => {
                    self.fw_task_active = false;
                    self.set_status(&err, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Firmware Kurulum Hatası", err));
                    self.audio.play_back();
                    ctx.request_repaint();
                }
            }
        }

        // Poll PKG Update Tasks
        while let Ok(msg) = self.pkg_task_rx.try_recv() {
            match msg {
                HubTaskProgress::Progress { percent, msg } => {
                    self.pkg_progress_pct = percent;
                    self.pkg_task_msg = msg;
                    ctx.request_repaint();
                }
                HubTaskProgress::Complete(msg) => {
                    self.pkg_download_active = false;
                    self.pkg_progress_pct = 100.0;
                    self.reload_ascension_metadata();
                    self.check_ascension_updates_async();
                    self.set_status(&msg, false);
                    self.show_popup(crate::ps4_ui::PopupModal::success("Ascension Güncellemesi Tamamlandı", msg));
                    self.audio.play_confirm();
                    ctx.request_repaint();
                }
                HubTaskProgress::Error(err) => {
                    self.pkg_download_active = false;
                    self.set_status(&err, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Ascension Güncelleme Hatası", err));
                    self.audio.play_back();
                    ctx.request_repaint();
                }
            }
        }

        // Poll Ascension Update API check
        if let Some(ref rx) = self.ascension_update_rx {
            if let Ok(res) = rx.try_recv() {
                self.ascension_checking_update = false;
                match res {
                    Ok(info) => {
                        let count = info.packages.len();
                        self.ascension_update_status = Some(format!("{} resmi paket bulundu.", count));
                        self.ascension_update_info = Some(info);
                        self.status_msg = Some(("PlayStation Güncelleme kontrolü tamamlandı.".into(), false));
                    }
                    Err(e) => {
                        self.ascension_update_status = Some(format!("Hata: {}", e));
                        self.status_msg = Some((format!("Güncelleme kontrol hatası: {}", e), true));
                    }
                }
                ctx.request_repaint();
            }
        }

        // Check async file picker / auto-scan responses
        while let Ok(msg) = self.file_picker_rx.try_recv() {
            match msg {
                FilePickerResponse::Selected { game_id, path } => {
                    self.finalize_game_path_assignment(&game_id, path);
                    ctx.request_repaint();
                }
                FilePickerResponse::Invalid { game_id: _, error } => {
                    self.audio.play_back();
                    self.set_status(&error, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Geçersiz Oyun Dosyası", error));
                    ctx.request_repaint();
                }
                FilePickerResponse::AutoScanSuccess { game_id, path } => {
                    self.finalize_game_path_assignment(&game_id, path);
                    ctx.request_repaint();
                }
                FilePickerResponse::BulkScanCompleted { root, matches } => {
                    self.apply_bulk_scan_matches(root, matches);
                    ctx.request_repaint();
                }
                FilePickerResponse::AutoScanNotFound { .. } => {
                    self.audio.play_back();
                    self.status_msg = Some((
                        "Otomatik taramada God of War III oyun dizini bulunamadı. Lütfen manuel dosya seçimi yapın.".into(),
                        true,
                    ));
                    ctx.request_repaint();
                }
                FilePickerResponse::Gow3LauncherSelected { path } => {
                    self.config.games.entry("gow3".to_string()).or_default().emulator_bin = path.to_string_lossy().to_string();
                    let _ = self.config.save(&self.base_dir);
                    self.refresh_visible_games();
                    self.audio.play_confirm();
                    self.status_msg = Some((
                        format!("✓ God of War III Launcher belirlendi: {}", path.display()),
                        false,
                    ));
                    ctx.request_repaint();
                }
                FilePickerResponse::Cancelled => {}
            }
        }

        // Process Drag & Drop files and directories onto the window
        let dropped_files = ctx.input(|i| i.raw.dropped_files.clone());
        if !dropped_files.is_empty() {
            for d in dropped_files {
                let p = d.path();
                if p.as_os_str().len() > 0 {
                    self.handle_dropped_path(p.to_path_buf());
                }
            }
            ctx.request_repaint();
        }

        // ----------------------------------------------------
        // PROCESS LIFECYCLE & MINIMALIST RUNNING OVERLAY
        // ----------------------------------------------------
        let frame_now = Instant::now();
        let frame_dt = frame_now
            .duration_since(self.last_frame_instant)
            .as_secs_f32()
            .clamp(0.0005, 0.05);
        self.last_frame_instant = frame_now;

        while let Ok(dlg) = self.ui_dialog_rx.try_recv() {
            match dlg {
                UiDialogAction::AvatarImage(path) => {
                    if self.textures.reload_avatar_preview(ui.ctx(), &path) {
                        self.avatar_crop_modal.image_path = path;
                        self.avatar_crop_modal.crop_zoom = 1.0;
                        self.avatar_crop_modal.crop_offset_x = 0.0;
                        self.avatar_crop_modal.crop_offset_y = 0.0;
                        self.avatar_crop_modal.focus_idx = 3;
                        self.avatar_crop_modal.focus_col = 0;
                        self.avatar_crop_modal.open = true;
                        self.audio.play_confirm();
                        self.set_status("Profil fotoğrafı için kullanılacak kare/yuvarlak alanı seçin.", false);
                    } else {
                        self.audio.play_back();
                        self.set_status("Resim dosyası yüklenemedi. Lütfen geçerli bir resim seçin.", true);
                    }
                }
                UiDialogAction::CustomBgImage(path) => {
                    if self.textures.reload_custom_bg_preview(ui.ctx(), &path) {
                        let was_preview_open = self.bg_theme_modal.open;
                        if !was_preview_open {
                            self.bg_theme_modal.draft = self.config.background_theme.clone();
                        }
                        let path_str = path.to_string_lossy().to_string();
                        let same_existing = self.bg_theme_modal.draft.custom_image_path == path_str;
                        self.image_crop_modal.image_path = path;
                        self.image_crop_modal.crop_zoom = if same_existing {
                            self.bg_theme_modal.draft.custom_image_crop_zoom.clamp(1.0, 3.0)
                        } else {
                            1.0
                        };
                        self.image_crop_modal.crop_offset_x = if same_existing {
                            self.bg_theme_modal.draft.custom_image_crop_offset_x.clamp(-1.0, 1.0)
                        } else {
                            0.0
                        };
                        self.image_crop_modal.crop_offset_y = if same_existing {
                            self.bg_theme_modal.draft.custom_image_crop_offset_y.clamp(-1.0, 1.0)
                        } else {
                            0.0
                        };
                        self.image_crop_modal.focus_idx = 3;
                        self.image_crop_modal.focus_col = 0;
                        self.image_crop_modal.reopen_preview_on_cancel = was_preview_open;
                        self.bg_theme_modal.open = false;
                        self.image_crop_modal.open = true;
                        self.audio.play_confirm();
                    } else {
                        self.audio.play_back();
                        self.set_status("Arka plan görseli yüklenemedi. Lütfen geçerli bir resim seçin.", true);
                    }
                }
                UiDialogAction::Pcsx2BiosDir(folder) => {
                    if let Err(e) = crate::bios_firmware_manager::BiosFirmwareManager::set_pcsx2_bios_dir(&folder) {
                        self.audio.play_back();
                        self.status_msg = Some((format!("BIOS klasörü değiştirilemedi: {}", e), true));
                    } else {
                        self.pcsx2_bios_dir = folder;
                        self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
                        self.last_bios_scan_time = Instant::now();
                        self.audio.play_confirm();
                        if self.pcsx2_bios_list.is_empty() {
                            self.status_msg = Some(("⚠️ Seçilen klasörde herhangi bir PCSX2 BIOS dosyası bulunamadı!".into(), true));
                        } else {
                            self.status_msg = Some((format!("⚡ PCSX2 BIOS klasörü başarıyla güncellendi ({} BIOS bulundu)!", self.pcsx2_bios_list.len()), false));
                        }
                    }
                }
                UiDialogAction::Pcsx2BiosImport(file) => {
                    match crate::bios_firmware_manager::BiosFirmwareManager::import_pcsx2_bios_file(&file) {
                        Ok(filename) => {
                            self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
                            self.last_bios_scan_time = Instant::now();
                            self.audio.play_confirm();
                            self.status_msg = Some((format!("⚡ BIOS başarıyla içe aktarıldı ve aktif edildi: {}", filename), false));
                        }
                        Err(e) => {
                            self.audio.play_back();
                            self.status_msg = Some((format!("BIOS eklenemedi: {}", e), true));
                        }
                    }
                }
                UiDialogAction::Ps3PupFile(file) => {
                    self.selected_ps3_pup_path = Some(file);
                    self.status_msg = Some(("PS3 PUP dosyası seçildi. Kurulum için 'Kur' butonuna basınız.".into(), false));
                }
                UiDialogAction::Gow3ImportDir(folder) => {
                    self.import_source_path = Some(folder);
                }
                UiDialogAction::BackupExportZip(zip_path) => {
                    self.backup_task_active = true;
                    self.backup_task_name = "Save & Shader ZIP yedeği oluşturuluyor...".into();
                    crate::save_backup::start_export_backup(
                        zip_path,
                        self.base_dir.clone(),
                        self.config.clone(),
                        self.backup_tx.clone(),
                    );
                }
                UiDialogAction::BackupImportZip(zip_path) => {
                    self.backup_task_active = true;
                    self.backup_task_name = "Yedek arşivden dosyalar geri yükleniyor...".into();
                    crate::save_backup::start_import_backup(
                        zip_path,
                        self.base_dir.clone(),
                        self.config.clone(),
                        self.backup_tx.clone(),
                    );
                }
            }
            ctx.request_repaint();
        }

        // Poll Save & Shader ZIP backup/restore results
        while let Ok(res) = self.backup_rx.try_recv() {
            self.backup_task_active = false;
            self.backup_task_name.clear();
            match res {
                Ok(report) => {
                    if report.restored_trophies {
                        if let Ok(mut mgr) = self.trophy_manager.lock() {
                            *mgr = crate::trophy::TrophyManager::new(&self.base_dir);
                        }
                    }
                    self.audio.play_confirm();
                    let title = if report.is_import {
                        "Save & Shader Yedeği Geri Yüklendi"
                    } else {
                        "Save & Shader Yedeği Oluşturuldu"
                    };
                    let mb = report.total_bytes as f64 / (1024.0 * 1024.0);
                    let msg = format!(
                        "{} dosya ({:.2} MB) işlendi.\n📁 Arşiv: {}\n\nDahil Edilen Bölümler:\n• {}",
                        report.file_count,
                        mb,
                        report.zip_path.display(),
                        report.sections.join("\n• ")
                    );
                    self.set_status(format!("✓ {} ({} dosya)", title, report.file_count), false);
                    self.show_popup(crate::ps4_ui::PopupModal::success(title, msg));
                }
                Err(err) => {
                    self.audio.play_back();
                    self.set_status(&err, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Yedekleme İşlemi Başarısız", err));
                }
            }
            ctx.request_repaint();
        }

        let frame_elapsed_sec = self.start_time.elapsed().as_secs_f32();
        let mut transition_updated_this_frame = false;

        if let Some(ref mut proc) = self.running_game {
            match proc.child.try_wait() {
                Ok(Some(status)) => {
                    crate::log_info!("Oyun süreci kapandı (Oyun: {}, Çıkış Kodu: {:?})", proc.game_title, status);
                    let title = proc.game_title.clone();
                    let gid = proc.game_id.clone();
                    let elapsed = proc.start_time.elapsed().as_secs();
                    let force_killed = proc.force_killed_by_user;
                    let log_snapshot: Vec<String> = proc
                        .log_lines
                        .lock()
                        .map(|g| g.iter().cloned().collect())
                        .unwrap_or_default();
                    let now_ts = chrono::Utc::now().timestamp().max(0) as u64;
                    self.config.total_play_time_seconds = self.config.total_play_time_seconds.saturating_add(elapsed);
                    if gid != "ps3_vsh" {
                        self.config.last_played_game = title.clone();
                        let gstats = self.config.per_game_stats.entry(gid.clone()).or_default();
                        gstats.play_time_seconds = gstats.play_time_seconds.saturating_add(elapsed);
                        gstats.last_played_at = now_ts;
                    }
                    let _ = self.config.save(&self.base_dir);
                    self.running_game = None;
                    if gid != "ps3_vsh" && self.config.game_sort_mode == crate::config::GameSortMode::LastPlayed {
                        self.refresh_visible_games();
                    }
                    self.gamepad.flush_events();
                    self.audio.resume_bgm();
                    self.update_discord_rpc();
                    self.arm_fullscreen_restore_after_game(&ctx);
                    self.game_transition.start_return();

                    let exit_code = status.code();
                    #[cfg(unix)]
                    let signal = {
                        use std::os::unix::process::ExitStatusExt;
                        status.signal()
                    };
                    #[cfg(not(unix))]
                    let signal: Option<i32> = None;

                    if !force_killed {
                        if let Some(diag) = crate::game::analyze_game_crash(
                            &gid,
                            &title,
                            exit_code,
                            signal,
                            elapsed,
                            &log_snapshot,
                        ) {
                            crate::log_warn!("Çökme teşhisi [{}]: {} | {}", title, diag.title, diag.raw_excerpt);
                            let mut body = format!(
                                "{}\n\n💡 Önerilen Çözüm:\n{}",
                                diag.summary, diag.solution
                            );
                            if !diag.raw_excerpt.is_empty() {
                                body.push_str(&format!("\n\n📋 Logdan Yakalanan Hata:\n{}", diag.raw_excerpt));
                            }
                            let mut popup = crate::ps4_ui::PopupModal::error(diag.title, body);
                            popup.open_requirements_item = diag.open_requirements_item;
                            self.audio.play_back();
                            self.show_popup(popup);
                            self.set_status(format!("{} beklenmedik şekilde kapandı — çökme analizi açıldı.", title), true);
                        } else {
                            self.set_status(format!("{} süreci kapandı. Launcher aktifleşti.", title), false);
                        }
                    } else {
                        self.set_status(format!("{} süreci kapandı. Launcher aktifleşti.", title), false);
                    }
                    ui.ctx().request_repaint();
                }
                Err(e) => {
                    crate::log_warn!("Oyun süreci kontrol hatası: {}", e);
                    let elapsed = proc.start_time.elapsed().as_secs();
                    let gid = proc.game_id.clone();
                    let now_ts = chrono::Utc::now().timestamp().max(0) as u64;
                    self.config.total_play_time_seconds = self.config.total_play_time_seconds.saturating_add(elapsed);
                    if gid != "ps3_vsh" {
                        self.config.last_played_game = proc.game_title.clone();
                        let gstats = self.config.per_game_stats.entry(gid).or_default();
                        gstats.play_time_seconds = gstats.play_time_seconds.saturating_add(elapsed);
                        gstats.last_played_at = now_ts;
                    }
                    let _ = self.config.save(&self.base_dir);
                    self.running_game = None;
                    self.gamepad.flush_events();
                    self.audio.resume_bgm();
                    self.update_discord_rpc();
                    self.arm_fullscreen_restore_after_game(&ctx);
                    self.game_transition.start_return();
                    ui.ctx().request_repaint();
                }
                Ok(None) => {
                    self.game_transition.update(frame_dt);
                    transition_updated_this_frame = true;

                    if self.game_transition.phase == crate::ps4_ui::GameTransitionPhase::Running {
                        // Cards are completely invisible; show ONLY clean backdrop + animated "Zorla Kapat" button.
                        let screen_rect = ui.max_rect();
                        let bg_key = format!("{}_bg", proc.game_id);
                        let bg_tex = self.textures.get(&bg_key);

                        let (clicked_kill, hovered) = Ps4Dashboard::render_running_game_overlay(
                            ui,
                            screen_rect,
                            bg_tex,
                            frame_elapsed_sec,
                            &self.game_transition,
                        );

                        if clicked_kill {
                            proc.force_killed_by_user = true;
                            crate::platform::kill_process_tree(&mut proc.child);
                            crate::log_info!("Oyun kullanıcı komutuyla zorla kapatıldı.");
                        }

                        // Keep background window full-size borderless without stealing focus from the running game.
                        self.enforce_fullscreen_policy(&ctx, false);
                        self.was_window_focused = false;

                        // Render live in-game Trophy Toast overlay while the game runs!
                        let has_live_toast = self.render_active_trophy_toast(&ctx, None, true);

                        if self.game_transition.timer < crate::ps4_ui::GameTransitionAnim::BUTTON_ENTER_SEC + 0.12
                            || hovered
                            || clicked_kill
                            || has_live_toast
                        {
                            ui.ctx().request_repaint();
                        } else {
                            // Poll periodically so newly earned trophies appear promptly in-game
                            ui.ctx().request_repaint_after(std::time::Duration::from_millis(250));
                        }
                        return;
                    }
                }
            }
        }

        // Background dependency task receiver
        if let Ok(res) = self.dependency_rx.try_recv() {
            self.dependency_task_active = false;
            self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
            self.refresh_visible_games();
            match res {
                Ok(msg) => {
                    self.set_status(&msg, false);
                    // Avoid double-popup if Linux guide popup was just opened via pkg_guide_rx
                    if self.popup_modal.is_none() {
                        self.show_popup(crate::ps4_ui::PopupModal::success("İşlem Tamamlandı", msg));
                    }
                    self.audio.play_confirm();
                }
                Err(err) => {
                    self.set_status(&err, true);
                    self.show_popup(crate::ps4_ui::PopupModal::error("Kurulum / İndirme Hatası", err));
                    self.audio.play_back();
                }
            }
        }

        while let Ok(outcome) = self.pkg_guide_rx.try_recv() {
            self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
            self.refresh_visible_games();
            match outcome {
                crate::dependency_manager::PackageInstallOutcome::ReadyMsg(msg) => {
                    self.set_status(&msg, false);
                    self.show_popup(crate::ps4_ui::PopupModal::success("Emülatör Hazır", msg));
                    self.audio.play_confirm();
                }
                crate::dependency_manager::PackageInstallOutcome::CommandGuide { title, summary, commands, open_url } => {
                    let mut p = crate::ps4_ui::PopupModal::info(title, summary);
                    p.copy_command = Some(commands);
                    p.open_url = open_url;
                    self.show_popup(p);
                }
            }
        }

        while let Ok(msg) = self.custom_tool_rx.try_recv() {
            match msg {
                CustomToolPickerResponse::Selected { key, path } => {
                    self.apply_custom_tool_binary(&key, &path);
                }
                CustomToolPickerResponse::Cancelled => {}
            }
        }

        // Poll connected gamepad status
        self.gamepad.refresh_connected();

        // Check if any keyboard key was actually pressed (ignore Key Release events)
        let any_key = ctx.input(|i| {
            !i.events.is_empty()
                && i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        });
        if any_key {
            self.gamepad.on_keyboard_used();
        }

        let prev_focused = self.was_window_focused;
        // Enforce Fullscreen policy whenever "Tam Ekran" is configured (without stealing focus from foreground apps)
        self.enforce_fullscreen_policy(&ctx, true);
        let is_window_focused = ctx.input(|i| i.viewport().focused).unwrap_or(true);
        if !prev_focused && is_window_focused {
            self.gamepad.flush_events();
        }

        // ----------------------------------------------------
        // IN-PROCESS FACTORY RESET & TAPERED LIGHT-BAR REBOOT SEQUENCE
        // ----------------------------------------------------
        if self.factory_reset_anim.is_active() {
            let finished = self.factory_reset_anim.update(frame_dt);
            Ps4Dashboard::render_factory_reset_sequence(&ctx, &self.factory_reset_anim);
            if finished {
                self.startup_intro = crate::ps4_ui::StartupIntroAnim::new(true);
                self.initial_setup = crate::ps4_ui::InitialSetupWizardState {
                    active: true,
                    step: 0,
                    focus_idx: 0,
                    focus_col: 0,
                };
                self.home_tour = crate::ps4_ui::HomeTourState::default();
            }
            ctx.request_repaint();
            return;
        }

        // ----------------------------------------------------
        // OPTIONAL PS4-STYLE COLD-BOOT STARTUP INTRO (Stages 1–4)
        // ----------------------------------------------------
        if self.startup_intro.is_active() {
            self.startup_intro.update(frame_dt);

            // Allow advancing past BrandSplash / LegalNotice via Enter, Space, Mouse click, or Gamepad Confirm
            if matches!(
                self.startup_intro.phase,
                crate::ps4_ui::StartupIntroPhase::BrandSplash
                    | crate::ps4_ui::StartupIntroPhase::LegalNotice
            ) {
                let key_skip = ctx.input(|i| {
                    i.key_pressed(egui::Key::Enter)
                        || i.key_pressed(egui::Key::Space)
                        || i.pointer.any_click()
                });
                let pad_skip = self
                    .gamepad
                    .poll_actions()
                    .iter()
                    .any(|a| matches!(a, crate::gamepad::GamepadNavAction::Confirm));
                if key_skip || pad_skip {
                    self.startup_intro.skip_notice_stage();
                }
            }

            // Smoothly fade in calm menu BGM right when the PS4 blue screen awakens!
            if !self.startup_intro.bgm_released
                && !matches!(
                    self.startup_intro.phase,
                    crate::ps4_ui::StartupIntroPhase::BrandSplash
                        | crate::ps4_ui::StartupIntroPhase::LegalNotice
                )
            {
                self.startup_intro.bgm_released = true;
                if self.audio.music_enabled {
                    self.audio.play_calm_menu();
                }
            }

            // Trigger our royalty-free crystalline console boot chime right when cards enter after the waves!
            if !self.startup_intro.chime_played
                && self.startup_intro.phase == crate::ps4_ui::StartupIntroPhase::CardIntro
            {
                self.startup_intro.chime_played = true;
                self.audio.play_system_boot_chime();
            }

            if self.startup_intro.is_fullscreen_boot_stage() {
                self.audio.update(frame_dt);
                let screen_rect = ui.max_rect();
                Ps4Dashboard::render_startup_boot_stage(
                    ui,
                    screen_rect,
                    frame_elapsed_sec,
                    &self.startup_intro,
                    &self.config.background_theme,
                );
                ctx.request_repaint();
                return;
            }
        }

        // Poll gamepad & keyboard navigation (paused while startup intro, launch transition, or backgrounded window)
        if !self.game_transition.is_launching() && !self.startup_intro.is_active() {
            if is_window_focused {
                let pad_actions = self.gamepad.poll_actions();
                if pad_actions.is_empty() {
                    self.top_hub_down_arm_guard = false;
                } else {
                    self.handle_gamepad_inputs_with_ctx(&pad_actions, Some(&ctx));
                }
            } else {
                self.gamepad.flush_events();
                self.top_hub_down_arm_guard = false;
            }
            self.handle_keyboard_inputs(&ctx);
        } else if !self.startup_intro.is_active() {
            self.gamepad.flush_events();
        }

        let dt = frame_dt;
        let elapsed_sec = frame_elapsed_sec;

        if !transition_updated_this_frame {
            self.game_transition.update(dt);
        }
        if self.game_transition.should_spawn_now() {
            if let Some(g_idx) = self.game_transition.launched_game_idx {
                self.execute_game_launch(g_idx);
            }
        }
        if self.game_transition.should_open_library_now() {
            self.game_transition.reset_idle();
            self.open_library();
            self.anim_library_hub_progress = 1.0;
        }

        if self.library_hub_open {
            if self.library_card_anim.is_animating() {
                self.library_card_anim.update(dt);
                ctx.request_repaint();
                if self.library_card_anim.should_open_modal_now() {
                    let card_idx = self.library_card_anim.card_idx;
                    self.library_card_anim.mark_revealed();
                    self.activate_library_game_card(card_idx);
                }
            } else if self.library_card_anim.active
                && self.library_card_anim.revealed
                && self.library_setup_game_id.is_none()
                && self.popup_modal.is_none()
            {
                // Pop-up / Setup Modal just closed: re-enter the 2x3 Library Grid with card entrance animation
                self.library_card_anim.reset();
                self.library_entry_timer = 0.0;
                ctx.request_repaint();
            }
        }

        // Poll completed in-RAM game music extractions & handle debounced track switching
        if self.game_music.poll_ffmpeg_ready() {
            self.last_music_source_key.clear();
            self.sync_selected_game_music();
        }
        let decoded_tracks = self.game_music.poll_completed();
        if !decoded_tracks.is_empty() && self.selected_index >= SYSTEM_CARD_COUNT {
            if let Some(sel_game) = self.games.get(self.selected_index - SYSTEM_CARD_COUNT) {
                if decoded_tracks.iter().any(|r| r.game_id == sel_game.id) {
                    self.sync_selected_game_music();
                }
            }
        }
        if self.music_sync_needed {
            let ready = self
                .music_debounce_until
                .map(|t| Instant::now() >= t)
                .unwrap_or(true);
            if ready {
                self.music_sync_needed = false;
                self.music_debounce_until = None;
                self.sync_selected_game_music();
            }
        } else if self.selected_index >= SYSTEM_CARD_COUNT && self.running_game.is_none() {
            // Auto-detect if the user just linked/edited this game's ISO or folder path in Settings/Hub
            if let Some(sel_game) = self.games.get(self.selected_index - SYSTEM_CARD_COUNT) {
                let path_str = self
                    .config
                    .games
                    .get(sel_game.id)
                    .map(|c| c.game_path.as_str())
                    .unwrap_or("");
                let gow3_dir = self
                    .gow3_config
                    .as_ref()
                    .map(|(_, c)| c.game_dir.as_str())
                    .unwrap_or("");
                let cur_key = format!("{}|{}|{}", sel_game.id, path_str, gow3_dir);
                if cur_key != self.last_music_source_key {
                    self.last_music_source_key = cur_key;
                    self.sync_selected_game_music();
                }
            }
        }

        // Update smooth audio cross-fading every frame
        self.audio.update(dt);
        self.bg_fade.update(dt);
        self.library_bg_fade.update(dt);

        let screen_rect = ui.max_rect();
        if screen_rect.width() < 300.0 || screen_rect.height() < 200.0 {
            return;
        }

        // 1. Dynamic Responsive Hero Card Sizing (supports 1024x576 windowed through 4K fullscreen)
        let (base_w, card_h, card_gap) = Ps4Dashboard::compute_hero_card_size(screen_rect);

        // Smooth scale for cards (stays uniform during CardIntro until all cards grow to normal size,
        // then smoothly blooms the selected card to focal 1.15x right as the blue frame appears!)
        let sel_reveal = self.startup_intro.card_intro_selection_reveal();
        if !self.startup_intro.target_bg_synced && sel_reveal > 0.01 {
            self.startup_intro.target_bg_synced = true;
            self.bg_fade.set_target(self.selected_index);
        }
        for i in 0..self.current_card_scale.len() {
            let target_scale = if i == self.selected_index {
                0.90 + 0.25 * sel_reveal
            } else {
                0.90
            };
            self.current_card_scale[i] = exp_smooth(self.current_card_scale[i], target_scale, 14.0, dt);
        }

        // Cumulative target scroll position so selected card aligns perfectly at focus position
        let mut target_scroll = 0.0;
        for i in 0..self.selected_index {
            let w = base_w * self.current_card_scale.get(i).copied().unwrap_or(1.0);
            target_scroll += w + card_gap;
        }
        self.anim_scroll_x = exp_smooth(self.anim_scroll_x, target_scroll, 13.0, dt);

        // Currently selected game index (if not System cards 0..SYSTEM_CARD_COUNT)
        let current_game_idx = if self.selected_index >= SYSTEM_CARD_COUNT {
            Some(self.selected_index - SYSTEM_CARD_COUNT)
        } else {
            None
        };

        // Smooth Background Fade Through Black (shared between Home Shelf & 2x3 Library Screen)
        let (displayed_game_ref, is_discovery, black_overlay_opacity) = if self.anim_library_hub_progress > 0.5 {
            let lib_idx = if self.library_bg_fade.displayed_index >= SYSTEM_CARD_COUNT {
                Some(self.library_bg_fade.displayed_index - SYSTEM_CARD_COUNT)
            } else {
                Some(self.library_selected_item)
            };
            (
                lib_idx.and_then(|idx| self.all_games.get(idx)),
                false,
                self.library_bg_fade.black_opacity(),
            )
        } else {
            let displayed_game_idx = if self.bg_fade.displayed_index >= SYSTEM_CARD_COUNT {
                Some(self.bg_fade.displayed_index - SYSTEM_CARD_COUNT)
            } else {
                None
            };
            (
                displayed_game_idx.and_then(|idx| self.games.get(idx)),
                self.bg_fade.displayed_index == 3,
                self.bg_fade.black_opacity(),
            )
        };

        // 1. Dynamic Background (Zero dark bands - fully clean cinematic background)
        Ps4Dashboard::render_dynamic_background(
            ui,
            screen_rect,
            elapsed_sec,
            displayed_game_ref,
            is_discovery,
            black_overlay_opacity,
            &self.textures,
            &self.theme,
            &self.config.background_theme,
        );

        // 2. PS4 Top Function Bar + 3. Hero Focus Carousel + 4. Minimalist Details HUD
        let top_height = if screen_rect.height() < 760.0 { 48.0 } else { 54.0 };
        let top_rect = Rect::from_min_size(screen_rect.min, Vec2::new(screen_rect.width(), top_height));
        let unlocked_trophies_count = self
            .trophy_manager
            .lock()
            .map(|m| m.db.unlocked_count())
            .unwrap_or(0);

        let carousel_top = top_height + 4.0;
        let carousel_h = card_h * 1.15 + (if screen_rect.height() < 760.0 { 46.0 } else { 56.0 });
        let carousel_rect = Rect::from_min_size(
            Pos2::new(screen_rect.min.x, carousel_top),
            Vec2::new(screen_rect.width(), carousel_h),
        );

        let info_y = carousel_rect.max.y + 6.0;
        let footer_h = if screen_rect.height() < 700.0 { 28.0 } else { 32.0 };
        let info_rect = Rect::from_min_max(
            Pos2::new(screen_rect.min.x, info_y),
            Pos2::new(screen_rect.max.x, (screen_rect.max.y - footer_h - 4.0).max(info_y + 40.0)),
        );

        let current_game_item = current_game_idx.and_then(|idx| self.games.get(idx).cloned());
        let game_cfg_opt = current_game_item.as_ref().map(|g| {
            self.config
                .games
                .entry(g.id.to_string())
                .or_default()
                .clone()
        });

        let dashboard_alpha = self.game_transition.dashboard_alpha();
        let oobe_hide = if self.initial_setup.active { 0.0 } else { 1.0 };
        let chrome_alpha = dashboard_alpha * self.startup_intro.chrome_alpha() * oobe_hide;
        let carousel_alpha = dashboard_alpha * self.startup_intro.card_intro_alpha() * oobe_hide;
        let details_alpha = dashboard_alpha * self.startup_intro.card_intro_selection_reveal() * oobe_hide;
        let mut clicked_start = false;
        let mut out_browse_game: Option<String> = None;
        let mut launched_card_rect: Option<Rect> = None;
        let mut out_request_exit = false;
        let mut out_cycle_sort = false;
        let prev_idx = self.selected_index;

        if chrome_alpha > 0.005 {
            ui.scope(|ui| {
                if chrome_alpha < 0.999 {
                    ui.multiply_opacity(chrome_alpha);
                }
                Ps4Dashboard::render_ps4_top_bar(
                    ui,
                    top_rect,
                    &self.config,
                    &mut self.audio,
                    &self.textures,
                    &self.theme,
                    &mut self.top_hub_open,
                    &mut self.bios_hub_open,
                    &mut out_request_exit,
                    &mut out_cycle_sort,
                    unlocked_trophies_count,
                );
            });
        }

        let home_body_fade = 1.0 - self.anim_library_hub_progress;
        if carousel_alpha * home_body_fade > 0.005 {
            ui.scope(|ui| {
                let eff = carousel_alpha * home_body_fade;
                if eff < 0.999 {
                    ui.multiply_opacity(eff);
                }
                Ps4Dashboard::render_ps4_carousel(
                    ui,
                    carousel_rect,
                    base_w,
                    card_gap,
                    &self.games,
                    self.selected_index,
                    &mut self.selected_index,
                    self.anim_scroll_x,
                    &self.current_card_scale,
                    elapsed_sec,
                    &self.game_transition,
                    &self.startup_intro,
                    &self.textures,
                    &self.audio,
                    &self.theme,
                    &self.gamepad.glyphs(),
                    &mut clicked_start,
                    &self.config,
                    &self.base_dir,
                    &mut out_browse_game,
                    &mut launched_card_rect,
                );
            });
        }

        let prev_lib_open = self.library_hub_open;
        if details_alpha * home_body_fade > 0.005 {
            ui.scope(|ui| {
                let eff = details_alpha * home_body_fade;
                if eff < 0.999 {
                    ui.multiply_opacity(eff);
                }
                Ps4Dashboard::render_ps4_details(
                    ui,
                    info_rect,
                    self.selected_index,
                    current_game_item.as_ref(),
                    game_cfg_opt.as_ref(),
                    &self.config,
                    &self.base_dir,
                    &mut self.audio,
                    &self.theme,
                    &self.gamepad.glyphs(),
                    &mut self.top_hub_open,
                    &mut self.hub_open,
                    &mut self.requirements_hub_open,
                    &mut self.bios_hub_open,
                    &mut self.launcher_settings_open,
                    &mut self.library_hub_open,
                    self.games.len(),
                    self.all_games.len(),
                    &mut self.status_msg,
                    &mut out_cycle_sort,
                );
            });
        }
        if !prev_lib_open && self.library_hub_open {
            self.library_hub_open = false;
            self.start_library_open_transition();
        }

        if out_cycle_sort {
            self.cycle_game_sort_mode();
        }
        if out_request_exit {
            self.request_exit_flow();
        }

        // Paint luminous cyan shockwave ripples at full opacity even while cards fade to transparent!
        if let Some(card_rect) = launched_card_rect {
            let fx_painter = ui.painter_at(screen_rect);
            Ps4Dashboard::paint_launch_shockwaves(&fx_painter, card_rect, &self.game_transition);
        }

        if let Some(gid) = out_browse_game {
            self.trigger_file_picker(&gid);
        }

        if prev_idx != self.selected_index {
            self.on_selection_changed();
        }

        // Mouse Scroll wheel detection for Drawers (Debounced 300ms)
        let scroll_y = if self.game_transition.is_launching() || self.startup_intro.is_active() {
            0.0
        } else {
            ui.input(|i| i.smooth_scroll_delta.y)
        };
        if scroll_y.abs() > 15.0 && self.last_scroll_time.elapsed().as_millis() > 300 {
            if scroll_y > 15.0 {
                // Scroll UP gesture
                if self.hub_open {
                    self.hub_open = false;
                    self.audio.play_back();
                    self.last_scroll_time = Instant::now();
                } else if self.bios_hub_open {
                    self.bios_hub_open = false;
                    self.audio.play_back();
                    self.last_scroll_time = Instant::now();
                } else if self.requirements_hub_open {
                    self.requirements_hub_open = false;
                    self.audio.play_back();
                    self.last_scroll_time = Instant::now();
                } else if self.launcher_settings_open {
                    self.launcher_settings_open = false;
                    self.audio.play_back();
                    self.last_scroll_time = Instant::now();
                } else if self.library_hub_open && self.library_setup_game_id.is_none() {
                    self.library_hub_open = false;
                    self.audio.play_back();
                    self.last_scroll_time = Instant::now();
                } else if !self.top_hub_open {
                    self.top_hub_open = true;
                    self.top_hub_focus_idx = 0;
                    self.top_hub_focus_col = 0;
                    self.top_hub_up_arm_guard = true;
                    self.audio.play_confirm();
                    self.last_scroll_time = Instant::now();
                }
            } else if scroll_y < -15.0 {
                // Scroll DOWN gesture
                if self.top_hub_open {
                    if scroll_y < -40.0 && self.last_scroll_time.elapsed().as_millis() > 450 {
                        self.top_hub_open = false;
                        self.audio.play_back();
                        self.last_scroll_time = Instant::now();
                    }
                } else if !self.hub_open && !self.requirements_hub_open && !self.bios_hub_open && !self.launcher_settings_open && !self.library_hub_open {
                    if self.selected_index == 1 {
                        crate::log_info!("Mouse aşağı scroll: BIOS Hub açılıyor");
                        self.bios_hub_open = true;
                        self.audio.play_confirm();
                    } else if self.selected_index == 2 {
                        crate::log_info!("Mouse aşağı scroll: Launcher Ayarları açılıyor");
                        self.launcher_settings_open = true;
                        self.sync_launcher_settings_col();
                        self.audio.play_confirm();
                    } else if self.selected_index == 3 {
                        crate::log_info!("Mouse aşağı scroll: Gereksinimler Hub açılıyor");
                        self.requirements_hub_open = true;
                        self.audio.play_confirm();
                    } else if self.is_library_card_selected() {
                        crate::log_info!("Mouse aşağı scroll: Kütüphane açılıyor");
                        self.start_library_open_transition();
                    } else if self.selected_index >= SYSTEM_CARD_COUNT {
                        crate::log_info!("Mouse aşağı scroll: Game Hub açılıyor (Seçili Oyun: {})", self.selected_index);
                        self.hub_open = true;
                        self.audio.play_confirm();
                    }
                    self.last_scroll_time = Instant::now();
                }
            }
        }

        // Update Shader Splash animation
        if self.shader_splash.is_active {
            self.shader_splash.update(dt);
            if self.shader_splash.is_complete() {
                self.shader_splash.is_active = false;
                if let Some(idx) = self.pending_launch_game.take() {
                    self.execute_game_launch(idx);
                }
            }
        }

        // Frame-rate-independent exponential drawer smoothing
        let target_hub = if self.hub_open { 1.0 } else { 0.0 };
        self.anim_hub_progress = exp_smooth(self.anim_hub_progress, target_hub, 12.0, dt);

        let target_req = if self.requirements_hub_open { 1.0 } else { 0.0 };
        self.anim_requirements_hub_progress = exp_smooth(self.anim_requirements_hub_progress, target_req, 12.0, dt);

        let target_lib = if self.library_hub_open { 1.0 } else { 0.0 };
        self.anim_library_hub_progress = exp_smooth(self.anim_library_hub_progress, target_lib, 12.0, dt);
        if self.library_hub_open {
            if self.library_entry_timer < 1.5 {
                self.library_entry_timer = (self.library_entry_timer + dt).min(1.5);
                ctx.request_repaint();
            }
        } else if self.anim_library_hub_progress < 0.02 {
            self.library_entry_timer = 0.0;
        }

        let target_bios = if self.bios_hub_open { 1.0 } else { 0.0 };
        self.anim_bios_hub_progress = exp_smooth(self.anim_bios_hub_progress, target_bios, 12.0, dt);

        let target_ls = if self.launcher_settings_open { 1.0 } else { 0.0 };
        self.anim_launcher_settings_progress = exp_smooth(self.anim_launcher_settings_progress, target_ls, 12.0, dt);

        let target_top = if self.top_hub_open { 1.0 } else { 0.0 };
        self.anim_top_hub_progress = exp_smooth(self.anim_top_hub_progress, target_top, 14.0, dt);

        if clicked_start {
            self.launch_selected();
        }

        // 5. PS4 Top Utility & Profile Hub Drawer (Simplified)
        let mut top_hub_req_exit = false;
        let mut top_hub_open_settings = false;
        if self.anim_top_hub_progress > 0.001 {
            let drawer_h = (screen_rect.height() * 0.72).min(screen_rect.height() - footer_h).max(260.0);
            let slide_y = (self.anim_top_hub_progress - 1.0) * drawer_h;
            let drawer_rect = Rect::from_min_size(
                Pos2::new(screen_rect.min.x, screen_rect.min.y + slide_y),
                Vec2::new(screen_rect.width(), drawer_h),
            );

            let mut out_request_avatar_picker = false;
            let mut out_reset_avatar = false;

            Ps4Dashboard::render_top_hub_drawer(
                ui,
                drawer_rect,
                &mut self.config,
                &self.games,
                &self.base_dir,
                &mut self.audio,
                &self.theme,
                &self.textures,
                &mut self.top_hub_open,
                &mut top_hub_req_exit,
                &mut self.status_msg,
                &self.trophy_manager,
                &mut self.open_trophies,
                &mut self.bios_hub_open,
                &mut top_hub_open_settings,
                &mut out_request_avatar_picker,
                &mut out_reset_avatar,
                self.top_hub_focus_idx,
                self.top_hub_focus_col,
            );

            if out_request_avatar_picker {
                self.trigger_ui_dialog("avatar");
            }

            if out_reset_avatar {
                self.config.user_avatar_path.clear();
                let _ = self.config.save(&self.base_dir);
                let default_avatar = self.base_dir.join("assets/ui/kratos_avatar.png");
                let _ = self.textures.reload_avatar(ui.ctx(), &default_avatar);
                self.audio.play_confirm();
                self.set_status("Profil resmi varsayılana sıfırlandı.", false);
            }
        }
        if top_hub_open_settings {
            self.top_hub_open = false;
            self.launcher_settings_open = true;
            self.sync_launcher_settings_col();
        }
        if top_hub_req_exit {
            self.request_exit_flow();
        }

        // 5.5. Dedicated Launcher Settings Drawer (Card 2 — Ekran, Yenileme Hızı Hz, Ses, Kontrolcü & Tema)
        let mut settings_cycle_sort = false;
        let mut settings_pick_bg = false;
        let mut settings_open_bg_studio = false;
        let mut settings_clear_bg = false;
        let mut settings_backup_export = false;
        let mut settings_backup_import = false;
        let mut settings_factory_reset = false;
        if self.anim_launcher_settings_progress > 0.005 {
            let ls_h = (screen_rect.height() - top_height - footer_h).max(220.0);
            let slide_offset = (1.0 - self.anim_launcher_settings_progress) * ls_h;
            let target_top = top_height + slide_offset;
            let target_bottom = (target_top + ls_h).min(screen_rect.max.y + ls_h);
            let ls_rect = Rect::from_min_max(
                Pos2::new(screen_rect.min.x, target_top),
                Pos2::new(screen_rect.max.x, target_bottom),
            );
            Ps4Dashboard::render_launcher_settings_drawer(
                ui,
                ls_rect,
                &mut self.config,
                &self.hardware,
                &mut self.gamepad,
                &self.base_dir,
                &mut self.audio,
                &self.theme,
                &mut self.launcher_settings_open,
                &mut self.status_msg,
                &mut settings_cycle_sort,
                &mut settings_pick_bg,
                &mut settings_open_bg_studio,
                &mut settings_clear_bg,
                &mut settings_backup_export,
                &mut settings_backup_import,
                self.backup_task_active,
                &self.backup_task_name,
                &mut settings_factory_reset,
                self.launcher_settings_focus_idx,
                self.launcher_settings_focus_col,
            );
        }
        if settings_factory_reset {
            self.request_factory_reset_modal();
        }
        if settings_cycle_sort {
            self.cycle_game_sort_mode();
        }
        if settings_pick_bg {
            self.trigger_ui_dialog("custom_bg");
        }
        if settings_backup_export {
            self.trigger_ui_dialog("backup_export");
        }
        if settings_backup_import {
            self.trigger_ui_dialog("backup_import");
        }
        if settings_open_bg_studio {
            self.bg_theme_modal.draft = self.config.background_theme.clone();
            self.bg_theme_modal.has_unsaved_preview_tex = false;
            self.bg_theme_modal.preview_discovery = false;
            self.bg_theme_modal.focus_idx = 0;
            self.bg_theme_modal.focus_col = 0;
            self.bg_theme_modal.open = true;
        }
        if settings_clear_bg {
            self.config.background_theme.custom_image_path.clear();
            self.config.background_theme.custom_image_crop_zoom = 1.0;
            self.config.background_theme.custom_image_crop_offset_x = 0.0;
            self.config.background_theme.custom_image_crop_offset_y = 0.0;
            self.textures.clear_custom_bg();
            self.textures.clear_custom_bg_preview();
            let _ = self.config.save(&self.base_dir);
            self.set_status("Özel arka plan görseli kaldırıldı.", false);
        }

        // 5.55. Pre-Preview Image Crop / Region Selection Pop-up
        let mut crop_modal_action = crate::ps4_ui::ImageCropModalAction::None;
        Ps4Dashboard::render_image_crop_modal(
            &ctx,
            &mut self.image_crop_modal,
            &self.textures,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut crop_modal_action,
        );
        match crop_modal_action {
            crate::ps4_ui::ImageCropModalAction::None => {}
            crate::ps4_ui::ImageCropModalAction::ConfirmAndOpenPreview => {
                self.confirm_image_crop_to_preview();
            }
            crate::ps4_ui::ImageCropModalAction::Cancel => {
                self.cancel_image_crop_modal();
            }
        }

        // 5.6. Live-Preview Background & Theme Customization Pop-up
        let mut bg_modal_action = crate::ps4_ui::BackgroundThemeModalAction::None;
        Ps4Dashboard::render_background_theme_modal(
            &ctx,
            &mut self.bg_theme_modal,
            elapsed_sec,
            &self.textures,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut bg_modal_action,
        );
        match bg_modal_action {
            crate::ps4_ui::BackgroundThemeModalAction::None => {}
            crate::ps4_ui::BackgroundThemeModalAction::PickImage => {
                self.trigger_ui_dialog("custom_bg");
            }
            crate::ps4_ui::BackgroundThemeModalAction::OpenCrop => {
                self.open_image_crop_for_draft(Some(&ctx));
            }
            crate::ps4_ui::BackgroundThemeModalAction::ClearImage => {
                self.textures.clear_custom_bg_preview();
            }
            crate::ps4_ui::BackgroundThemeModalAction::SaveAndApply => {
                self.apply_and_save_bg_theme_modal(Some(&ctx));
            }
            crate::ps4_ui::BackgroundThemeModalAction::Cancel => {
                self.cancel_bg_theme_modal();
            }
        }

        // 6. Dedicated Requirements Hub Drawer (Bottom slide-up)
        let mut req_action = crate::ps4_ui::RequirementsHubAction::None;
        if self.anim_requirements_hub_progress > 0.005 {
            let req_hub_h = (screen_rect.height() - top_height - footer_h).max(200.0);
            let slide_offset = (1.0 - self.anim_requirements_hub_progress) * req_hub_h;
            let target_top = top_height + slide_offset;
            let target_bottom = (target_top + req_hub_h).min(screen_rect.max.y + req_hub_h);

            let req_hub_rect = Rect::from_min_max(
                Pos2::new(screen_rect.min.x, target_top),
                Pos2::new(screen_rect.max.x, target_bottom),
            );

            Ps4Dashboard::render_requirements_hub(
                ui,
                req_hub_rect,
                &mut self.requirements_selected_item,
                &self.requirements_cache,
                &self.config.custom_tool_bins,
                &mut self.audio,
                &self.theme,
                &self.gamepad.glyphs(),
                &mut self.requirements_hub_open,
                &self.status_msg,
                &self.dependency_tx,
                self.dependency_task_active,
                &self.dependency_task_name,
                &mut req_action,
                self.requirements_focus_pane,
                self.requirements_content_focus_col,
            );
        }

        if self.requirements_hub_open && self.anim_requirements_hub_progress > 0.98 {
            if self.requirements_cache.last_checked.elapsed() > std::time::Duration::from_secs(5) && !self.dependency_task_active {
                self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
            }
        }

        match req_action {
            crate::ps4_ui::RequirementsHubAction::InstallOrDownload(idx) => {
                self.execute_requirement_action(idx);
                self.requirements_cache.refresh_with_custom(&self.base_dir, &self.config.custom_tool_bins);
            }
            crate::ps4_ui::RequirementsHubAction::PickCustomBinary(idx) => {
                self.pick_custom_tool_binary(idx);
            }
            crate::ps4_ui::RequirementsHubAction::ResetCustomBinary(idx) => {
                self.reset_custom_tool_binary(idx);
            }
            crate::ps4_ui::RequirementsHubAction::ShowInstallCommands(idx) => {
                let tool = match idx {
                    0 => "pcsx2",
                    1 => "ppsspp",
                    _ => "rpcs3",
                };
                let (title, summary, cmds, url) = crate::dependency_manager::DependencyManager::build_linux_emulator_install_guide(tool);
                let mut p = crate::ps4_ui::PopupModal::info(title, summary);
                p.copy_command = Some(cmds);
                p.open_url = Some(url.to_string());
                self.show_popup(p);
            }
            crate::ps4_ui::RequirementsHubAction::None => {}
        }

        // 6.5. PS4 Home-Style 2x3 Game Library Grid + Per-Game Setup Pop-up
        let mut library_action = crate::ps4_ui::LibraryHubAction::None;
        if self.anim_library_hub_progress > 0.005 {
            let lib_body_rect = Rect::from_min_max(
                Pos2::new(screen_rect.min.x, top_rect.max.y),
                Pos2::new(screen_rect.max.x, (screen_rect.max.y - footer_h - 4.0).max(top_rect.max.y + 120.0)),
            );
            let displayed_games = self.library_filtered_games();
            let emu_checks: Vec<Result<String, (usize, String)>> = displayed_games
                .iter()
                .map(|g| self.check_game_emulator_ready(g))
                .collect();
            let ready_count = self.library_ready_count();
            let total_catalog_count = self.all_games.len();

            let grid_interactive = self.library_hub_open
                && !self.library_card_anim.is_animating()
                && self.library_setup_game_id.is_none()
                && self.popup_modal.is_none()
                && !self.top_hub_open;

            let mut launched_lib_card_rect: Option<Rect> = None;
            ui.scope(|ui| {
                if self.anim_library_hub_progress < 0.999 {
                    ui.multiply_opacity(self.anim_library_hub_progress);
                }
                Ps4Dashboard::render_library_grid_screen(
                    ui,
                    lib_body_rect,
                    &displayed_games,
                    &mut self.library_selected_item,
                    &self.config,
                    &self.base_dir,
                    &self.textures,
                    &emu_checks,
                    ready_count,
                    total_catalog_count,
                    self.library_filter,
                    self.library_entry_timer,
                    &self.library_card_anim,
                    elapsed_sec,
                    grid_interactive,
                    &mut self.audio,
                    &self.theme,
                    &self.gamepad.glyphs(),
                    self.library_header_focus,
                    &mut library_action,
                    &mut launched_lib_card_rect,
                );
            });
            if let Some(lib_card_rect) = launched_lib_card_rect {
                let fx_painter = ui.painter_at(screen_rect);
                Ps4Dashboard::paint_shockwave_rings(
                    &fx_painter,
                    lib_card_rect,
                    self.library_card_anim.shockwaves(),
                );
            }

            if self.library_hub_open && self.popup_modal.is_none() {
                if let Some(gid) = self.library_setup_game_id.clone() {
                    if let Some(game) = self.all_games.iter().find(|g| g.id == gid).cloned() {
                        let game_cfg = self.config.games.get(game.id).cloned().unwrap_or_default();
                        let emu_check = self.check_game_emulator_ready(&game);
                        Ps4Dashboard::render_library_game_setup_modal(
                            &ctx,
                            &game,
                            &game_cfg,
                            &self.base_dir,
                            &self.textures,
                            &emu_check,
                            self.library_modal_focus_row,
                            self.library_modal_focus_col,
                            &mut self.audio,
                            &self.theme,
                            &self.gamepad.glyphs(),
                            &mut library_action,
                        );
                    } else {
                        self.library_setup_game_id = None;
                    }
                }
            }
        }
        if library_action != crate::ps4_ui::LibraryHubAction::None {
            self.execute_library_action(library_action);
        }

        // 7. Dedicated BIOS & Firmware Hub Drawer (Bottom slide-up)
        let mut out_bios_fw_action = crate::ps4_ui::BiosFirmwareAction::None;
        if self.anim_bios_hub_progress > 0.005 {
            // Realtime BIOS scan synchronization (every 500ms while drawer is active)
            if self.last_bios_scan_time.elapsed() >= std::time::Duration::from_millis(500) {
                self.last_bios_scan_time = Instant::now();
                let current_ini_dir = crate::bios_firmware_manager::BiosFirmwareManager::get_pcsx2_bios_dir();
                if current_ini_dir != self.pcsx2_bios_dir {
                    self.pcsx2_bios_dir = current_ini_dir;
                }
                self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
            }

            let bios_hub_h = (screen_rect.height() - top_height - footer_h).max(200.0);
            let slide_offset = (1.0 - self.anim_bios_hub_progress) * bios_hub_h;
            let target_top = top_height + slide_offset;
            let target_bottom = (target_top + bios_hub_h).min(screen_rect.max.y + bios_hub_h);

            let bios_hub_rect = Rect::from_min_max(
                Pos2::new(screen_rect.min.x, target_top),
                Pos2::new(screen_rect.max.x, target_bottom),
            );

            let is_pcsx2_ok = self.is_pcsx2_installed();
            Ps4Dashboard::render_bios_hub_drawer(
                ui,
                bios_hub_rect,
                &mut self.bios_firmware_tab,
                is_pcsx2_ok,
                &self.pcsx2_bios_dir,
                &mut self.pcsx2_bios_list,
                &mut self.pcsx2_fast_boot,
                &self.ps3_firmware_info,
                &self.selected_ps3_pup_path,
                self.fw_task_active,
                &self.fw_task_name,
                self.fw_progress_pct,
                &self.fw_task_msg,
                &mut self.audio,
                &self.theme,
                &self.gamepad.glyphs(),
                &mut self.bios_hub_open,
                &mut out_bios_fw_action,
                self.bios_focus_pane,
                self.bios_content_focus_idx,
                self.bios_content_focus_col,
            );
        }

        // 8. PS4 Game Hub Split-View Drawer
        let mut launch_from_hub = false;
        if self.anim_hub_progress > 0.005 {
            if let Some(game) = current_game_item.as_ref() {
                let mut game_cfg = self.config.games.entry(game.id.to_string()).or_default().clone();

                let hub_h = (screen_rect.height() - top_height - footer_h).max(200.0);
                let slide_offset = (1.0 - self.anim_hub_progress) * hub_h;
                let target_top = top_height + slide_offset;
                let target_bottom = (target_top + hub_h).min(screen_rect.max.y + hub_h);

                let hub_rect = Rect::from_min_max(
                    Pos2::new(screen_rect.min.x, target_top),
                    Pos2::new(screen_rect.max.x, target_bottom),
                );

                let mut out_path_action = HubPathAction::None;
                let mut out_ascension_action = crate::ps4_ui::AscensionHubAction::None;
                Ps4Dashboard::render_ps4_game_hub(
                    ui,
                    hub_rect,
                    game,
                    &mut game_cfg,
                    &mut self.gow3_config,
                    &mut self.pcsx2_configs,
                    &mut self.ppsspp_configs,
                    &mut self.config,
                    &self.hardware,
                    &mut self.mods_config,
                    &mut self.installed_mods,
                    &self.available_emulators,
                    &self.base_dir,
                    &mut self.audio,
                    &self.theme,
                    &mut self.hub_tab,
                    &mut self.hub_open,
                    &mut self.listening_key_target,
                    &mut self.import_source_path,
                    &mut self.import_in_progress,
                    &mut self.import_rx,
                    &mut self.status_msg,
                    &mut launch_from_hub,
                    &self.trophy_manager,
                    &mut out_path_action,
                    &self.ascension_sfo,
                    &mut self.ascension_rpcs3_cfg,
                    &mut self.ascension_patches,
                    &self.ascension_update_info,
                    self.ascension_checking_update,
                    self.pkg_download_active,
                    self.pkg_progress_pct,
                    &self.pkg_task_msg,
                    &mut out_ascension_action,
                    &self.dependency_tx,
                    &mut self.dependency_task_active,
                    &mut self.dependency_task_name,
                    &self.requirements_cache,
                    self.hub_focus_pane,
                    self.hub_content_focus_idx,
                    self.hub_content_focus_col,
                );
                self.config.games.insert(game.id.to_string(), game_cfg);

                if game.id == "gow_a" && self.hub_open && self.hub_tab == 4 && self.ascension_update_info.is_none() && !self.ascension_checking_update {
                    self.check_ascension_updates_async();
                }

                match out_ascension_action {
                    crate::ps4_ui::AscensionHubAction::None => {}
                    crate::ps4_ui::AscensionHubAction::CheckUpdates => {
                        self.audio.play_confirm();
                        self.check_ascension_updates_async();
                    }
                    crate::ps4_ui::AscensionHubAction::DownloadPkg { url, ver, size_bytes } => {
                        self.audio.play_confirm();
                        self.start_pkg_download_and_install(url, ver, size_bytes);
                    }
                    crate::ps4_ui::AscensionHubAction::TogglePatch { key, enabled } => {
                        self.audio.play_confirm();
                        self.toggle_ascension_patch(key, enabled);
                    }
                    crate::ps4_ui::AscensionHubAction::SaveConfig => {
                        self.audio.play_confirm();
                        self.save_ascension_rpcs3_config();
                    }
                }

                match out_path_action {
                    HubPathAction::Browse => {
                        self.trigger_file_picker(game.id);
                    }
                    HubPathAction::BrowseGow3Launcher => {
                        self.trigger_gow3_launcher_picker();
                    }
                    HubPathAction::AutoScanGow3 => {
                        self.audio.play_confirm();
                        self.status_msg = Some(("God of War III için sistem ve diskler taranıyor...".into(), false));
                        self.trigger_gow3_autoscan();
                    }
                    HubPathAction::RevealInFileManager => {
                        self.reveal_game_location(game.id);
                    }
                    HubPathAction::ResetPath => {
                        self.reset_game_path(game.id);
                    }
                    HubPathAction::None => {}
                }
            }
        }

        if launch_from_hub {
            self.launch_selected();
        }

        // 8. PS4 Bottom Controller Footer (fades seamlessly with dashboard & startup intro)
        if chrome_alpha > 0.005 {
            let footer_rect = Rect::from_min_size(
                Pos2::new(screen_rect.min.x, screen_rect.max.y - footer_h),
                Vec2::new(screen_rect.width(), footer_h),
            );
            ui.scope(|ui| {
                if chrome_alpha < 0.999 {
                    ui.multiply_opacity(chrome_alpha);
                }
                Ps4Dashboard::render_footer(ui, footer_rect, &self.theme, &self.gamepad.glyphs());
            });
        }

        // 9. Visual Shader Compilation Splash Overlay (GOW3)
        if self.shader_splash.is_active {
            let action = ShaderSplashOverlay::render(
                ui,
                &mut self.shader_splash,
                &self.textures,
            );

            match action {
                crate::shader_splash::SplashAction::Cancel => {
                    self.shader_splash.is_active = false;
                    self.pending_launch_game = None;
                    self.audio.play_back();
                }
                crate::shader_splash::SplashAction::LaunchNow => {
                    self.shader_splash.is_active = false;
                    if let Some(idx) = self.pending_launch_game.take() {
                        self.execute_game_launch(idx);
                    }
                }
                crate::shader_splash::SplashAction::None => {}
            }
        }

        // Modals
        let modal_game = current_game_idx
            .and_then(|idx| self.games.get(idx))
            .or_else(|| self.games.first())
            .cloned();

        if let Some(game) = modal_game {
            Ps4Dashboard::render_settings_modal(
                &ctx,
                &mut self.open_settings,
                &mut self.settings_tab,
                &mut self.config,
                &mut self.gow3_config,
                &mut self.pcsx2_configs,
                &mut self.ppsspp_configs,
                &mut self.gamepad,
                &game,
                &self.base_dir,
                &mut self.audio,
                &self.theme,
                &mut self.import_source_path,
                &mut self.import_in_progress,
                &mut self.import_rx,
                &mut self.status_msg,
            );

            if current_game_idx.is_some() {
                Ps4Dashboard::render_story_modal(
                    &ctx,
                    &mut self.open_story,
                    &game,
                    &self.theme,
                );
            }

            // Trophy modal can also be opened from Top Hub on any system card
            let trophy_game = self
                .games
                .iter()
                .find(|g| g.id == "gow3")
                .unwrap_or(&game);
            Ps4Dashboard::render_trophies_modal(
                &ctx,
                &mut self.open_trophies,
                trophy_game,
                &self.theme,
                &self.trophy_manager,
            );
        }

        // --- UNIFIED BIOS & FIRMWARE ACTIONS EXECUTION ---
        match out_bios_fw_action {
            crate::ps4_ui::BiosFirmwareAction::None => {}
            crate::ps4_ui::BiosFirmwareAction::ChangePcsx2BiosDir => {
                self.audio.play_confirm();
                self.trigger_ui_dialog("bios_dir");
            }
            crate::ps4_ui::BiosFirmwareAction::ResetPcsx2BiosDirToDefault => {
                if let Some(default_dir) = crate::bios_firmware_manager::BiosFirmwareManager::find_default_pcsx2_bios_dir() {
                    if let Err(e) = crate::bios_firmware_manager::BiosFirmwareManager::set_pcsx2_bios_dir(&default_dir) {
                        self.audio.play_back();
                        self.status_msg = Some((format!("Varsayılan BIOS klasörü ayarlanamadı: {}", e), true));
                    } else {
                        self.pcsx2_bios_dir = default_dir;
                        self.pcsx2_bios_list = crate::bios_firmware_manager::BiosFirmwareManager::scan_pcsx2_bios_dir(&self.pcsx2_bios_dir);
                        self.last_bios_scan_time = Instant::now();
                        self.audio.play_confirm();
                        self.status_msg = Some((format!("⚡ PCSX2 BIOS klasörü varsayılan konuma sıfırlandı ({} BIOS bulundu)!", self.pcsx2_bios_list.len()), false));
                    }
                } else {
                    self.audio.play_back();
                    self.status_msg = Some(("Varsayılan BIOS konumu bulunamadı.".into(), true));
                }
            }
            crate::ps4_ui::BiosFirmwareAction::ImportPcsx2BiosFile => {
                self.audio.play_confirm();
                self.trigger_ui_dialog("bios_import");
            }
            crate::ps4_ui::BiosFirmwareAction::SelectPcsx2Bios(filename) => {
                if !self.is_pcsx2_installed() {
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "BIOS dosyaları klasörden listelendi; ancak aktif BIOS seçimi yapabilmek için sistemde PCSX2 kurulu olmalı veya Gereksinimler Merkezinden çalıştırıcı dosyası seçilmiş olmalıdır.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                } else {
                    self.audio.play_confirm();
                    self.select_pcsx2_bios(&filename);
                }
            }
            crate::ps4_ui::BiosFirmwareAction::TogglePcsx2FastBoot(enabled) => {
                if !self.is_pcsx2_installed() {
                    self.pcsx2_fast_boot = !enabled; // revert toggle state
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "Fast Boot ayarını değiştirebilmek için sistemde PCSX2 kurulu olmalıdır.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                } else {
                    self.audio.play_confirm();
                    self.toggle_pcsx2_fast_boot(enabled);
                }
            }
            crate::ps4_ui::BiosFirmwareAction::ApplyPcsx2SpeedProfile(profile) => {
                if !self.is_pcsx2_installed() {
                    self.audio.play_back();
                    let mut p = crate::ps4_ui::PopupModal::warning(
                        "PCSX2 Emülatörü Bulunamadı",
                        "Hızlandırma profillerini uygulayabilmek için sistemde PCSX2 kurulu olmalıdır.",
                    );
                    p.open_requirements_item = Some(0);
                    self.show_popup(p);
                } else {
                    self.audio.play_confirm();
                    self.apply_pcsx2_speed_profile(profile);
                }
            }
            crate::ps4_ui::BiosFirmwareAction::PickLocalPs3Pup => {
                self.audio.play_confirm();
                self.trigger_ui_dialog("ps3_pup");
            }
            crate::ps4_ui::BiosFirmwareAction::ClearSelectedPs3Pup => {
                self.selected_ps3_pup_path = None;
                self.audio.play_back();
            }
            crate::ps4_ui::BiosFirmwareAction::InstallSelectedPs3Pup => {
                if let Some(file) = self.selected_ps3_pup_path.clone() {
                    self.audio.play_confirm();
                    self.install_local_pup_file(file);
                }
            }
            crate::ps4_ui::BiosFirmwareAction::DownloadOfficialPs3Pup => {
                self.audio.play_confirm();
                self.start_pup_download_and_install();
            }
            crate::ps4_ui::BiosFirmwareAction::LaunchVirtualPs3Vsh => {
                self.audio.play_confirm();
                let rpcs3_bin = self
                    .config
                    .games
                    .get("gow_a")
                    .map(|g| g.emulator_bin.as_str())
                    .filter(|s| !s.trim().is_empty());
                match crate::bios_firmware_manager::BiosFirmwareManager::launch_virtual_ps3_vsh_with_bin(rpcs3_bin) {
                    Ok(child) => {
                        self.audio.pause_bgm();
                        self.status_msg = Some(("🎮 Sanal PlayStation 3 (XMB/VSH) başarıyla başlatıldı!".into(), false));
                        self.running_game = Some(RunningProcessInfo {
                            child,
                            game_title: "PlayStation 3 XMB / VSH".into(),
                            game_id: "ps3_vsh".into(),
                            start_time: Instant::now(),
                            gamemode_guard: crate::platform::LinuxGameModeGuard::acquire(false),
                            log_lines: Default::default(),
                            force_killed_by_user: false,
                        });
                        self.game_transition.enter_running();
                    }
                    Err(e) => {
                        self.status_msg = Some((format!("Sanal PS3 başlatılamadı: {}", e), true));
                    }
                }
            }
        }

        // --- PS4 STYLE TROPHY TOAST NOTIFICATION RENDERER ---
        let _ = self.render_active_trophy_toast(&ctx, Some(ui), self.running_game.is_some());

        // Central Pop-up Dialog & Exit Confirmation Modal
        let mut popup_open_req = None;
        let mut popup_return_home: Option<Option<String>> = None;
        let mut popup_manage_game: Option<String> = None;
        Ps4Dashboard::render_popup_modal(
            &ctx,
            &mut self.popup_modal,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut popup_open_req,
            &mut popup_return_home,
            &mut popup_manage_game,
        );
        if let Some(gid) = popup_manage_game {
            self.library_hub_open = true;
            self.library_setup_game_id = Some(gid);
            self.library_modal_focus_row = 0;
            self.library_modal_focus_col = 0;
        } else if let Some(gid_opt) = popup_return_home {
            self.return_to_home_with_game(gid_opt);
        } else if let Some(req_item) = popup_open_req {
            self.bios_hub_open = false;
            self.top_hub_open = false;
            self.hub_open = false;
            self.launcher_settings_open = false;
            self.library_hub_open = false;
            self.library_setup_game_id = None;
            self.requirements_hub_open = true;
            self.requirements_selected_item = req_item;
        }

        let mut confirm_exit = false;
        Ps4Dashboard::render_exit_confirm_modal(
            &ctx,
            &mut self.open_exit_confirm,
            self.exit_confirm_focus_yes,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut confirm_exit,
        );
        if confirm_exit {
            self.should_exit = true;
        }

        // First-Time Initial Setup Wizard & Fast Guided Home Tour & Factory Reset Confirmation Modals
        if self.initial_setup.active && !self.startup_intro.is_active() {
            let mut setup_act = crate::ps4_ui::InitialSetupAction::None;
            Ps4Dashboard::render_initial_setup_wizard(
                &ctx,
                screen_rect,
                &mut self.initial_setup,
                &mut self.config,
                &self.hardware,
                &self.textures,
                &mut self.audio,
                &self.theme,
                &self.gamepad.glyphs(),
                &mut setup_act,
            );
            match setup_act {
                crate::ps4_ui::InitialSetupAction::None => {}
                crate::ps4_ui::InitialSetupAction::PickAvatar => self.trigger_ui_dialog("avatar"),
                crate::ps4_ui::InitialSetupAction::ResetAvatar => {
                    self.config.user_avatar_path.clear();
                    let _ = self.textures.reload_avatar(&ctx, &self.base_dir.join("assets/ui/kratos_avatar.png"));
                }
                crate::ps4_ui::InitialSetupAction::SetDisplayMode(m) => {
                    self.set_display_mode(&m, Some(&ctx));
                }
                crate::ps4_ui::InitialSetupAction::Complete => {
                    self.complete_initial_setup();
                }
            }
        }

        // Profile Avatar Square/Circle Crop Modal (rendered after Initial Setup Wizard & above Order::Tooltip)
        let mut avatar_crop_action = crate::ps4_ui::AvatarCropModalAction::None;
        Ps4Dashboard::render_avatar_crop_modal(
            &ctx,
            &mut self.avatar_crop_modal,
            &self.textures,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut avatar_crop_action,
        );
        match avatar_crop_action {
            crate::ps4_ui::AvatarCropModalAction::None => {}
            crate::ps4_ui::AvatarCropModalAction::ConfirmAndApply => {
                self.confirm_avatar_crop(Some(&ctx));
            }
            crate::ps4_ui::AvatarCropModalAction::Cancel => {
                self.cancel_avatar_crop();
            }
        }

        if self.home_tour.active && !self.initial_setup.active && !self.startup_intro.is_active() {
            let prev_step = self.home_tour.step;
            Ps4Dashboard::render_home_tour_overlay(
                &ctx,
                screen_rect,
                &mut self.home_tour,
                &mut self.audio,
                &self.theme,
                &self.gamepad.glyphs(),
            );
            if self.home_tour.step != prev_step {
                self.sync_home_tour_highlight();
            }
        }

        let mut exec_factory_reset = false;
        Ps4Dashboard::render_factory_reset_confirm_modal(
            &ctx,
            &mut self.factory_reset_confirm,
            &mut self.audio,
            &self.theme,
            &self.gamepad.glyphs(),
            &mut exec_factory_reset,
        );
        if exec_factory_reset {
            self.execute_factory_reset(Some(&ctx));
        }

        if prev_hub_open != self.hub_open
            || prev_hub_tab != self.hub_tab
            || prev_req_open != self.requirements_hub_open
            || prev_req_item != self.requirements_selected_item
            || prev_top_open != self.top_hub_open
            || prev_selected_index != self.selected_index
        {
            self.update_discord_rpc();
        }

        // Enforce monitor-bounded UI refresh pacing (never alters simulation speeds)
        let detected_hz = self.hardware.refresh_rate_hz.max(60);
        let target_hz = self.config.effective_refresh_hz(detected_hz);
        if target_hz < detected_hz {
            let target_frame_dur = std::time::Duration::from_secs_f64(1.0 / (target_hz as f64));
            let elapsed = frame_now.elapsed();
            if elapsed < target_frame_dur {
                std::thread::sleep(target_frame_dur - elapsed);
            }
        }
        ctx.request_repaint();
    }
}

impl LauncherHubApp {
    fn render_active_trophy_toast(
        &mut self,
        ctx: &egui::Context,
        ui_opt: Option<&mut egui::Ui>,
        is_game_running: bool,
    ) -> bool {
        let toast_to_render = if let Ok(mut mgr) = self.trophy_manager.lock() {
            mgr.advance_queue("tr");
            mgr.active_toast.clone()
        } else {
            None
        };

        if let Some(ref toast) = toast_to_render {
            if is_game_running {
                let (pos_x, pos_y) = if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                    (mon.x - 390.0, 24.0)
                } else {
                    (1920.0 - 390.0, 24.0)
                };

                ctx.show_viewport_immediate(
                    egui::ViewportId::from_hash_of("gow3_trophy_toast_overlay"),
                    egui::ViewportBuilder::default()
                        .with_title("God of War III Trophy Toast")
                        .with_always_on_top()
                        .with_decorations(false)
                        .with_transparent(true)
                        .with_mouse_passthrough(true)
                        .with_active(false)
                        .with_visible(true)
                        .with_inner_size([380.0, 88.0])
                        .with_position([pos_x, pos_y]),
                    |ctx, _class| {
                        egui::CentralPanel::default()
                            .frame(egui::Frame::new().fill(egui::Color32::TRANSPARENT))
                            .show(ctx, |ui| {
                                crate::trophy::render_ps4_toast(ui, toast, "tr", true);
                            });
                    },
                );
            } else if let Some(ui) = ui_opt {
                crate::trophy::render_ps4_toast(ui, toast, "tr", false);
            }
            ctx.request_repaint();
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::GameConfig;

    #[test]
    fn test_render_ps4_game_hub_no_panic() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let games = GameItem::get_catalog();
                let base_dir = PathBuf::from(".");
                let trophy_manager = std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&base_dir)));
                let mut config = LauncherConfig::default();
                let mut audio = AudioEngine::new(base_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let hardware = HardwareProfile::detect();
                let mut mods_config = ModsConfig::default();
                let mut installed_mods = Vec::new();
                let available_emulators = HashMap::new();
                let mut pcsx2_configs = HashMap::new();
                let mut status_msg = None;
                let mut launch_requested = false;

                for game in &games {
                    let mut game_cfg = GameConfig::default();
                    for with_gow3_cfg in [false, true] {
                        let mut gow3_config = if with_gow3_cfg {
                            Some((base_dir.clone(), Gow3Config::default()))
                        } else {
                            None
                        };
                        for tab in 0..6 {
                            // Test full range of slide-in offsets from fully open (0.0) to partially offscreen (700.0)
                            for slide_offset in [0.0, 150.0, 450.0, 650.0] {
                                let mut hub_tab = tab;
                                let mut hub_open = true;
                                let hub_rect = Rect::from_min_max(
                                    Pos2::new(0.0, 56.0 + slide_offset),
                                    Pos2::new(1280.0, 688.0 + slide_offset),
                                );
                                 let mut ppsspp_configs = HashMap::new();
                                let ascension_sfo = None;
                                let mut ascension_rpcs3_cfg = crate::rpcs3_config::Rpcs3GameConfig::default();
                                let mut ascension_patches = Vec::new();
                                let ascension_update_info = None;
                                let mut out_ascension_action = crate::ps4_ui::AscensionHubAction::None;
                                let (dep_tx, _dep_rx) = std::sync::mpsc::channel();
                                let req_cache = crate::dependency_manager::RequirementsStatusCache::new(&base_dir);
                                let mut dep_active = false;
                                let mut dep_name = String::new();
                                Ps4Dashboard::render_ps4_game_hub(
                                    ui,
                                    hub_rect,
                                    game,
                                    &mut game_cfg,
                                    &mut gow3_config,
                                    &mut pcsx2_configs,
                                    &mut ppsspp_configs,
                                    &mut config,
                                    &hardware,
                                    &mut mods_config,
                                    &mut installed_mods,
                                    &available_emulators,
                                    &base_dir,
                                    &mut audio,
                                    &theme,
                                    &mut hub_tab,
                                    &mut hub_open,
                                    &mut None,
                                    &mut None,
                                    &mut false,
                                    &mut None,
                                    &mut status_msg,
                                    &mut launch_requested,
                                    &trophy_manager,
                                    &mut HubPathAction::None,
                                    &ascension_sfo,
                                    &mut ascension_rpcs3_cfg,
                                    &mut ascension_patches,
                                    &ascension_update_info,
                                    false,
                                    false,
                                    0.0,
                                    "",
                                    &mut out_ascension_action,
                                    &dep_tx,
                                    &mut dep_active,
                                    &mut dep_name,
                                    &req_cache,
                                    HubFocusPane::LeftTabs,
                                    0,
                                    0,
                                );
                            }
                        }
                    }
                }
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn test_render_bios_hub_drawer_no_panic() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let base_dir = PathBuf::from(".");
                let mut audio = AudioEngine::new(base_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let glyphs = crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::PlayStation);

                let mut pcsx2_bios_list = vec![
                    crate::bios_firmware_manager::Pcsx2BiosItem {
                        filename: "scph10000.bin".to_string(),
                        display_name: "Japan v01.00 (17/01/2000) Console".to_string(),
                        path: PathBuf::from("/tmp/scph10000.bin"),
                        is_active: true,
                    },
                    crate::bios_firmware_manager::Pcsx2BiosItem {
                        filename: "scph39001.bin".to_string(),
                        display_name: "USA v01.60 (07/02/2002) Console".to_string(),
                        path: PathBuf::from("/tmp/scph39001.bin"),
                        is_active: false,
                    },
                ];

                let ps3_fw_info = crate::bios_firmware_manager::Ps3FirmwareInfo {
                    is_installed: true,
                    version_str: "v4.91".to_string(),
                    vsh_available: true,
                };

                let selected_pup = Some(PathBuf::from("/tmp/PS3UPDAT.PUP"));

                for tab in [0, 1] {
                    for slide_offset in [0.0, 150.0, 450.0] {
                        let mut cur_tab = tab;
                        let mut hub_open = true;
                        let mut fast_boot = true;
                        let mut out_action = crate::ps4_ui::BiosFirmwareAction::None;
                        let hub_rect = Rect::from_min_max(
                            Pos2::new(0.0, 56.0 + slide_offset),
                            Pos2::new(1280.0, 672.0 + slide_offset),
                        );

                        Ps4Dashboard::render_bios_hub_drawer(
                            ui,
                            hub_rect,
                            &mut cur_tab,
                            true,
                            &PathBuf::from("/tmp/bios"),
                            &mut pcsx2_bios_list,
                            &mut fast_boot,
                            &ps3_fw_info,
                            &selected_pup,
                            false,
                            "",
                            0.0,
                            "",
                            &mut audio,
                            &theme,
                            &glyphs,
                            &mut hub_open,
                            &mut out_action,
                            HubFocusPane::LeftTabs,
                            0,
                            0,
                        );
                    }
                }

                // Also test rendering when bios list is empty (random folder with no BIOS files)
                let mut empty_bios_list = Vec::new();
                let mut cur_tab = 0;
                let mut hub_open = true;
                let mut fast_boot = false;
                let mut out_action = crate::ps4_ui::BiosFirmwareAction::None;
                let hub_rect = Rect::from_min_max(Pos2::new(0.0, 56.0), Pos2::new(1280.0, 672.0));
                Ps4Dashboard::render_bios_hub_drawer(
                    ui,
                    hub_rect,
                    &mut cur_tab,
                    false,
                    &PathBuf::from("/tmp/random_empty_dir"),
                    &mut empty_bios_list,
                    &mut fast_boot,
                    &ps3_fw_info,
                    &selected_pup,
                    false,
                    "",
                    0.0,
                    "",
                    &mut audio,
                    &theme,
                    &glyphs,
                    &mut hub_open,
                    &mut out_action,
                    HubFocusPane::LeftTabs,
                    0,
                    0,
                );
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn test_render_top_hub_drawer_no_panic() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let textures = TextureStore::new(&ctx, &PathBuf::from("."));

        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let games = GameItem::get_catalog();
                let base_dir = PathBuf::from(".");
                let mut config = LauncherConfig::default();
                let mut audio = AudioEngine::new(base_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let mut top_hub_open = true;
                let mut should_exit = false;
                let mut status_msg = None;
                let drawer_rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1280.0, 600.0));

                let trophy_manager = std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&base_dir)));
                let mut open_trophies = false;
                let mut open_bios_firmware = false;

                Ps4Dashboard::render_top_hub_drawer(
                    ui,
                    drawer_rect,
                    &mut config,
                    &games,
                    &base_dir,
                    &mut audio,
                    &theme,
                    &textures,
                    &mut top_hub_open,
                    &mut should_exit,
                    &mut status_msg,
                    &trophy_manager,
                    &mut open_trophies,
                    &mut open_bios_firmware,
                    &mut false,
                    &mut false,
                    &mut false,
                    0,
                    0,
                );
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn test_keyboard_navigation_no_deadlock() {
        let ctx = egui::Context::default();
        let assets_dir = PathBuf::from(".");
        let base_dir = std::env::temp_dir().join(format!(
            "gow_hub_test_kb_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&base_dir);
        let (dep_tx, dep_rx) = std::sync::mpsc::channel();
        let (file_picker_tx, file_picker_rx) = std::sync::mpsc::channel();
        let (fw_task_tx, fw_task_rx) = std::sync::mpsc::channel();
        let (pkg_task_tx, pkg_task_rx) = std::sync::mpsc::channel();
        let (pkg_guide_tx, pkg_guide_rx) = std::sync::mpsc::channel();
        let (custom_tool_tx, custom_tool_rx) = std::sync::mpsc::channel();
        let (backup_tx, backup_rx) = std::sync::mpsc::channel();
        let mut app = LauncherHubApp {
            base_dir: base_dir.clone(),
            config: LauncherConfig::default(),
            gow3_config: None,
            pcsx2_configs: HashMap::new(),
            ppsspp_configs: HashMap::new(),
            running_game: None,
            all_games: GameItem::get_catalog(),
            games: GameItem::get_catalog(),
            selected_index: SYSTEM_CARD_COUNT + 1,
            textures: TextureStore::new(&ctx, &assets_dir),
            audio: AudioEngine::new(assets_dir, false, false, 0.5, 0.5),
            game_music: crate::game_music::GameMusicLoader::new(),
            music_debounce_until: None,
            music_sync_needed: false,
            last_music_source_key: String::new(),
            theme: Ps4Theme::default(),
            bg_fade: BgFadeManager::new(SYSTEM_CARD_COUNT + 1),
            settings_tab: 0,
            open_settings: false,
            open_story: false,
            open_trophies: false,
            status_msg: None,
            status_msg_set_at: None,
            last_seen_status_msg: None,
            popup_modal: None,
            open_exit_confirm: false,
            exit_confirm_focus_yes: 1,
            should_exit: false,
            start_time: Instant::now(),
            anim_scroll_x: 0.0,
            current_card_scale: vec![1.0; 12],
            top_hub_open: false,
            anim_top_hub_progress: 0.0,
            top_hub_focus_idx: 0,
            top_hub_focus_col: 0,
            top_hub_down_arm_guard: false,
            top_hub_up_arm_guard: false,
            launcher_settings_open: false,
            anim_launcher_settings_progress: 0.0,
            launcher_settings_focus_idx: 0,
            launcher_settings_focus_col: 0,
            avatar_crop_modal: crate::ps4_ui::AvatarCropModalState::default(),
            image_crop_modal: crate::ps4_ui::ImageCropModalState::default(),
            bg_theme_modal: crate::ps4_ui::BackgroundThemeModalState::default(),
            last_frame_instant: Instant::now(),
            ui_dialog_tx: std::sync::mpsc::channel().0,
            ui_dialog_rx: std::sync::mpsc::channel().1,
            kb_repeat: KeyboardNavRepeat::new(),
            last_scroll_time: Instant::now(),
            hardware: HardwareProfile::detect(),
            discord_rpc: DiscordRpcService::new(),
            shader_splash: ShaderSplashState::new(),
            mods_config: ModsConfig::default(),
            installed_mods: Vec::new(),
            available_emulators: HashMap::new(),
            hub_open: true,
            anim_hub_progress: 1.0,
            hub_tab: 0,
            hub_focus_pane: if std::env::var("HUB_PANE").map(|s| s == "1" || s == "right").unwrap_or(false) { HubFocusPane::RightContent } else { HubFocusPane::LeftTabs },
            hub_content_focus_idx: std::env::var("HUB_IDX").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            hub_content_focus_col: std::env::var("HUB_COL").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            listening_key_target: None,
            initial_display_mode_applied: false,
            pending_display_mode_sync: false,
            pending_fullscreen_restore_until: None,
            last_fullscreen_restore_attempt: None,
            was_window_focused: false,
            game_transition: crate::ps4_ui::GameTransitionAnim::new(),
            startup_intro: crate::ps4_ui::StartupIntroAnim::done(),
            factory_reset_confirm: crate::ps4_ui::FactoryResetModalStep::None,
            factory_reset_anim: crate::ps4_ui::FactoryResetAnim::new(),
            initial_setup: crate::ps4_ui::InitialSetupWizardState::default(),
            home_tour: crate::ps4_ui::HomeTourState::default(),
            import_in_progress: false,
            import_source_path: None,
            import_rx: None,
            pending_launch_game: None,
            gamepad: crate::gamepad::GamepadManager::new(crate::gamepad::ControllerPromptMode::Auto),
            library_hub_open: false,
            anim_library_hub_progress: 0.0,
            library_entry_timer: 1.0,
            library_card_anim: crate::ps4_ui::LibraryCardLaunchAnim::default(),
            library_filter: crate::ps4_ui::LibraryFilterMode::All,
            library_selected_item: 0,
            library_header_focus: None,
            library_setup_game_id: None,
            library_modal_focus_row: 0,
            library_modal_focus_col: 0,
            library_bg_fade: BgFadeManager::new(SYSTEM_CARD_COUNT),
            requirements_hub_open: false,
            anim_requirements_hub_progress: 0.0,
            requirements_focus_pane: HubFocusPane::LeftTabs,
            requirements_content_focus_col: 0,
            requirements_selected_item: 0,
            requirements_category: 0,
            dependency_tx: dep_tx,
            dependency_rx: dep_rx,
            pkg_guide_tx,
            pkg_guide_rx,
            custom_tool_tx,
            custom_tool_rx,
            backup_tx,
            backup_rx,
            backup_task_active: false,
            backup_task_name: String::new(),
            dependency_task_active: false,
            dependency_task_name: String::new(),
            requirements_cache: crate::dependency_manager::RequirementsStatusCache::new(&base_dir),
            trophy_manager: std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&base_dir))),
            trophy_watcher: None,
            file_picker_tx,
            file_picker_rx,

            bios_hub_open: false,
            anim_bios_hub_progress: 0.0,
            open_bios_firmware_modal: std::env::var("OPEN_BIOS_MODAL").is_ok(),
            bios_firmware_tab: std::env::var("BIOS_TAB").ok().and_then(|v| v.parse().ok()).unwrap_or(0),
            bios_focus_pane: HubFocusPane::LeftTabs,
            bios_content_focus_idx: 0,
            bios_content_focus_col: 0,
            pcsx2_bios_dir: PathBuf::from("/tmp"),
            pcsx2_bios_list: Vec::new(),
            last_bios_scan_time: Instant::now(),
            pcsx2_fast_boot: false,
            ps3_firmware_info: crate::bios_firmware_manager::Ps3FirmwareInfo::default(),
            selected_ps3_pup_path: std::env::var("TEST_PUP_PATH").ok().map(PathBuf::from),
            fw_task_active: false,
            fw_task_name: String::new(),
            fw_progress_pct: 0.0,
            fw_task_msg: String::new(),
            fw_task_tx,
            fw_task_rx,

            ascension_sfo: None,
            ascension_rpcs3_cfg: crate::rpcs3_config::Rpcs3GameConfig::default(),
            ascension_patches: Vec::new(),
            ascension_update_info: None,
            ascension_checking_update: false,
            ascension_update_status: None,
            pkg_download_active: false,
            pkg_progress_pct: 0.0,
            pkg_task_msg: String::new(),
            pkg_task_tx,
            pkg_task_rx,
            ascension_update_rx: None,
        };

        // Run handle_keyboard_inputs multiple times while hub_open is true
        app.handle_keyboard_inputs(&ctx);
        app.hub_tab = 1;
        app.handle_keyboard_inputs(&ctx);
        app.hub_open = false;
        app.handle_keyboard_inputs(&ctx);
        app.top_hub_open = true;
        app.handle_keyboard_inputs(&ctx);
    }

    #[test]
    fn test_render_requirements_hub_no_panic() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let (dep_tx, _dep_rx) = std::sync::mpsc::channel();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let base_dir = PathBuf::from(".");
                let cache = crate::dependency_manager::RequirementsStatusCache::new(&base_dir);
                let mut audio = AudioEngine::new(base_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let glyphs = crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::PlayStation);
                let custom_bins = HashMap::new();
                let status_msg = None;
                let mut req_action = crate::ps4_ui::RequirementsHubAction::None;

                for item in 0..7 {
                    for slide_offset in [0.0, 100.0, 300.0, 600.0] {
                        let mut selected_item = item;
                        let mut hub_open = true;
                        let hub_rect = Rect::from_min_max(
                            Pos2::new(0.0, 56.0 + slide_offset),
                            Pos2::new(1280.0, 672.0 + slide_offset),
                        );
                        Ps4Dashboard::render_requirements_hub(
                            ui,
                            hub_rect,
                            &mut selected_item,
                            &cache,
                            &custom_bins,
                            &mut audio,
                            &theme,
                            &glyphs,
                            &mut hub_open,
                            &status_msg,
                            &dep_tx,
                            false,
                            "",
                            &mut req_action,
                            HubFocusPane::LeftTabs,
                            0,
                        );
                    }
                }
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn test_realtime_trophy_profile_counter() {
        let temp_dir = std::env::temp_dir().join(format!("gow3_rt_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let mut mgr = crate::trophy::TrophyManager::new(&temp_dir);
        let initial_unlocked = mgr.db.unlocked_count();
        let initial_pct = mgr.db.percentage();

        // Simulate in-game trophy unlock (e.g. Trophy 11: "Hit Man" 1000-hit combo)
        let unlocked = mgr.unlock_and_notify(11, "tr");
        assert!(unlocked);

        let updated_unlocked = mgr.db.unlocked_count();
        let updated_pct = mgr.db.percentage();

        assert_eq!(updated_unlocked, initial_unlocked + 1);
        assert!(updated_pct > initial_pct);

        // Verify active toast was popped
        assert!(mgr.active_toast.is_some());
        let toast = mgr.active_toast.as_ref().unwrap();
        assert_eq!(toast.trophy_id, 11);
        assert_eq!(toast.title, "Vur Kaç");

        // Verify rendering in top hub drawer with Arc<Mutex<TrophyManager>>
        let trophy_arc = std::sync::Arc::new(std::sync::Mutex::new(mgr));
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let textures = TextureStore::new(&ctx, &temp_dir);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let games = GameItem::get_catalog();
                let mut config = LauncherConfig::default();
                let mut audio = AudioEngine::new(temp_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let mut top_hub_open = true;
                let mut should_exit = false;
                let mut status_msg = None;
                let mut open_trophies = false;
                let mut open_bios_firmware = false;
                let drawer_rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1280.0, 600.0));

                Ps4Dashboard::render_top_hub_drawer(
                    ui,
                    drawer_rect,
                    &mut config,
                    &games,
                    &temp_dir,
                    &mut audio,
                    &theme,
                    &textures,
                    &mut top_hub_open,
                    &mut should_exit,
                    &mut status_msg,
                    &trophy_arc,
                    &mut open_trophies,
                    &mut open_bios_firmware,
                    &mut false,
                    &mut false,
                    &mut false,
                    0,
                    0,
                );
            });
        });
        out.textures_delta.clear();

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    fn create_test_app(ctx: &egui::Context) -> LauncherHubApp {
        let assets_dir = PathBuf::from(".");
        let base_dir = std::env::temp_dir().join(format!(
            "gow_hub_test_app_{}_{}",
            std::process::id(),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&base_dir);
        let (dep_tx, dep_rx) = std::sync::mpsc::channel();
        let (file_picker_tx, file_picker_rx) = std::sync::mpsc::channel();
        let (_fw_task_tx, fw_task_rx) = std::sync::mpsc::channel();
        let (_pkg_task_tx, pkg_task_rx) = std::sync::mpsc::channel();
        let (pkg_guide_tx, pkg_guide_rx) = std::sync::mpsc::channel();
        let (custom_tool_tx, custom_tool_rx) = std::sync::mpsc::channel();
        let (backup_tx, backup_rx) = std::sync::mpsc::channel();
        let (ui_dialog_tx, ui_dialog_rx) = std::sync::mpsc::channel();
        LauncherHubApp {
            base_dir: base_dir.clone(),
            config: LauncherConfig::default(),
            gow3_config: None,
            pcsx2_configs: HashMap::new(),
            ppsspp_configs: HashMap::new(),
            running_game: None,
            all_games: GameItem::get_catalog(),
            games: GameItem::get_catalog(),
            selected_index: SYSTEM_CARD_COUNT + 1,
            textures: TextureStore::new(ctx, &assets_dir),
            audio: AudioEngine::new(assets_dir, false, false, 0.5, 0.5),
            game_music: crate::game_music::GameMusicLoader::new(),
            music_debounce_until: None,
            music_sync_needed: false,
            last_music_source_key: String::new(),
            theme: Ps4Theme::default(),
            bg_fade: BgFadeManager::new(SYSTEM_CARD_COUNT + 1),
            settings_tab: 0,
            open_settings: false,
            open_story: false,
            open_trophies: false,
            status_msg: None,
            status_msg_set_at: None,
            last_seen_status_msg: None,
            popup_modal: None,
            open_exit_confirm: false,
            exit_confirm_focus_yes: 1,
            should_exit: false,
            start_time: Instant::now(),
            anim_scroll_x: 0.0,
            current_card_scale: vec![1.0; 12],
            top_hub_open: false,
            anim_top_hub_progress: 0.0,
            top_hub_focus_idx: 0,
            top_hub_focus_col: 0,
            top_hub_down_arm_guard: false,
            top_hub_up_arm_guard: false,
            launcher_settings_open: false,
            anim_launcher_settings_progress: 0.0,
            launcher_settings_focus_idx: 0,
            launcher_settings_focus_col: 0,
            avatar_crop_modal: crate::ps4_ui::AvatarCropModalState::default(),
            image_crop_modal: crate::ps4_ui::ImageCropModalState::default(),
            bg_theme_modal: crate::ps4_ui::BackgroundThemeModalState::default(),
            last_frame_instant: Instant::now(),
            ui_dialog_tx,
            ui_dialog_rx,
            kb_repeat: KeyboardNavRepeat::new(),
            last_scroll_time: Instant::now(),
            hardware: HardwareProfile::detect(),
            discord_rpc: DiscordRpcService::new(),
            shader_splash: ShaderSplashState::new(),
            mods_config: ModsConfig::default(),
            installed_mods: Vec::new(),
            available_emulators: HashMap::new(),
            hub_open: true,
            anim_hub_progress: 1.0,
            hub_tab: 0,
            hub_focus_pane: if std::env::var("HUB_PANE").map(|s| s == "1" || s == "right").unwrap_or(false) { HubFocusPane::RightContent } else { HubFocusPane::LeftTabs },
            hub_content_focus_idx: std::env::var("HUB_IDX").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            hub_content_focus_col: std::env::var("HUB_COL").ok().and_then(|s| s.parse().ok()).unwrap_or(0),
            listening_key_target: None,
            initial_display_mode_applied: false,
            pending_display_mode_sync: false,
            pending_fullscreen_restore_until: None,
            last_fullscreen_restore_attempt: None,
            was_window_focused: false,
            game_transition: crate::ps4_ui::GameTransitionAnim::new(),
            startup_intro: crate::ps4_ui::StartupIntroAnim::done(),
            factory_reset_confirm: crate::ps4_ui::FactoryResetModalStep::None,
            factory_reset_anim: crate::ps4_ui::FactoryResetAnim::new(),
            initial_setup: crate::ps4_ui::InitialSetupWizardState::default(),
            home_tour: crate::ps4_ui::HomeTourState::default(),
            import_in_progress: false,
            import_source_path: None,
            import_rx: None,
            pending_launch_game: None,
            gamepad: crate::gamepad::GamepadManager::new(crate::gamepad::ControllerPromptMode::Auto),
            library_hub_open: false,
            anim_library_hub_progress: 0.0,
            library_entry_timer: 1.0,
            library_card_anim: crate::ps4_ui::LibraryCardLaunchAnim::default(),
            library_filter: crate::ps4_ui::LibraryFilterMode::All,
            library_selected_item: 0,
            library_header_focus: None,
            library_setup_game_id: None,
            library_modal_focus_row: 0,
            library_modal_focus_col: 0,
            library_bg_fade: BgFadeManager::new(SYSTEM_CARD_COUNT),
            requirements_hub_open: false,
            anim_requirements_hub_progress: 0.0,
            requirements_focus_pane: HubFocusPane::LeftTabs,
            requirements_content_focus_col: 0,
            requirements_selected_item: 0,
            requirements_category: 0,
            dependency_tx: dep_tx,
            dependency_rx: dep_rx,
            pkg_guide_tx,
            pkg_guide_rx,
            custom_tool_tx,
            custom_tool_rx,
            backup_tx,
            backup_rx,
            backup_task_active: false,
            backup_task_name: String::new(),
            dependency_task_active: false,
            dependency_task_name: String::new(),
            requirements_cache: crate::dependency_manager::RequirementsStatusCache::new(&base_dir),
            trophy_manager: std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&base_dir))),
            trophy_watcher: None,
            file_picker_tx,
            file_picker_rx,
            open_bios_firmware_modal: false,
            bios_hub_open: false,
            anim_bios_hub_progress: 0.0,
            bios_firmware_tab: 0,
            bios_focus_pane: HubFocusPane::LeftTabs,
            bios_content_focus_idx: 0,
            bios_content_focus_col: 0,
            pcsx2_bios_dir: PathBuf::from("/tmp"),
            pcsx2_bios_list: Vec::new(),
            last_bios_scan_time: Instant::now(),
            pcsx2_fast_boot: false,
            ps3_firmware_info: crate::bios_firmware_manager::Ps3FirmwareInfo::default(),
            selected_ps3_pup_path: None,
            fw_task_active: false,
            fw_task_name: String::new(),
            fw_progress_pct: 0.0,
            fw_task_msg: String::new(),
            fw_task_tx: _fw_task_tx,
            fw_task_rx,

            ascension_sfo: None,
            ascension_rpcs3_cfg: crate::rpcs3_config::Rpcs3GameConfig::default(),
            ascension_patches: Vec::new(),
            ascension_update_info: None,
            ascension_update_rx: None,
            ascension_checking_update: false,
            ascension_update_status: None,
            pkg_task_tx: _pkg_task_tx,
            pkg_task_rx,
            pkg_download_active: false,
            pkg_progress_pct: 0.0,
            pkg_task_msg: String::new(),
        }
    }

    #[test]
    fn test_two_pane_navigation_and_clamping() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.selected_index = SYSTEM_CARD_COUNT + 2; // GOW3
        app.hub_open = true;
        app.hub_tab = 1; // Tab 1 (Hızlı Ayarlar)
        app.hub_focus_pane = HubFocusPane::LeftTabs;
        app.hub_content_focus_idx = 0;

        // 1. Confirm or Right moves to RightContent
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Right]);
        assert_eq!(app.hub_focus_pane, HubFocusPane::RightContent);
        assert_eq!(app.hub_content_focus_idx, 0);

        // 2. Navigating Up while at index 0 stays clamped at 0 and NEVER closes menu
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Up]);
        assert_eq!(app.hub_content_focus_idx, 0);
        assert!(app.hub_open, "Game Hub should stay open when pressing Up in right pane");

        // 3. Navigating Down increments content focus
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Down]);
        assert_eq!(app.hub_content_focus_idx, 1);

        // 4. Cancel (O / B button) returns to LeftTabs without closing hub
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Cancel]);
        assert_eq!(app.hub_focus_pane, HubFocusPane::LeftTabs);
        assert!(app.hub_open, "Game Hub should still be open when returning to tabs");

        // 5. In LeftTabs, Cancel closes the hub
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Cancel]);
        assert!(!app.hub_open, "Game Hub should close when Cancel is pressed in LeftTabs");
    }

    #[test]
    fn test_gow3_resolution_and_custom_launcher_settings() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        let gow3_idx = app.games.iter().position(|g| g.id == "gow3").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = gow3_idx; // GOW3
        app.hub_open = true;
        app.hub_tab = 1;
        app.hub_focus_pane = HubFocusPane::RightContent;
        app.hub_content_focus_idx = 0; // Resolution item

        let temp_dir = std::env::temp_dir().join(format!("gow3_res_test_{}", std::process::id()));
        let _ = std::fs::create_dir_all(&temp_dir);
        let mut cfg = Gow3Config::default();
        cfg.render_resolution = "1080p".into();
        app.gow3_config = Some((temp_dir.clone(), cfg));

        // Stepper check
        assert!(app.is_current_hub_item_horizontal_stepper());

        // Step right: moves from 1080p to 1440p
        app.step_current_hub_item_horizontal(1);
        let current_res = app.gow3_config.as_ref().unwrap().1.render_resolution.clone();
        assert_eq!(current_res, "1440p");

        // Step right again: moves from 1440p to 4K
        app.step_current_hub_item_horizontal(1);
        let current_res2 = app.gow3_config.as_ref().unwrap().1.render_resolution.clone();
        assert_eq!(current_res2, "4K");

        // Test custom launcher executable setting
        app.config.games.entry("gow3".to_string()).or_default().emulator_bin = "/custom/path/gow3-launcher".to_string();
        assert_eq!(app.config.games.get("gow3").unwrap().emulator_bin, "/custom/path/gow3-launcher");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_bios_hub_keyboard_up_exit() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.bios_hub_open = true;
        assert!(app.bios_hub_open);

        let mut raw_input = egui::RawInput::default();
        raw_input.events.push(egui::Event::Key {
            key: egui::Key::ArrowUp,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });

        let mut out = ctx.run_ui(raw_input, |_| {});
        out.textures_delta.clear();
        app.handle_keyboard_inputs(&ctx);

        assert!(!app.bios_hub_open, "BIOS Hub should close on ArrowUp key");
    }

    #[test]
    fn test_2d_hub_grid_navigation_and_column_traversal() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        let gow3_idx = app.games.iter().position(|g| g.id == "gow3").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = gow3_idx;
        app.hub_open = true;
        app.hub_tab = 1; // Tab 1 (Ayarlar)
        app.hub_focus_pane = HubFocusPane::RightContent;
        app.hub_content_focus_idx = 0; // Row 0 (Resolution: 6 columns)
        app.hub_content_focus_col = 0;

        // 1. Right moves to next column in the same row
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Right]);
        assert_eq!(app.hub_content_focus_col, 1);
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Right]);
        assert_eq!(app.hub_content_focus_col, 2);

        // 2. Left moves back one column
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Left]);
        assert_eq!(app.hub_content_focus_col, 1);
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Left]);
        assert_eq!(app.hub_content_focus_col, 0);

        // 3. Left from col 0 smoothly returns focus to LeftTabs without closing hub
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Left]);
        assert_eq!(app.hub_focus_pane, HubFocusPane::LeftTabs);
        assert!(app.hub_open);

        // 4. Right returns to RightContent
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Right]);
        assert_eq!(app.hub_focus_pane, HubFocusPane::RightContent);

        // 5. Down moves to row 1 (FPS: 6 columns)
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Down]);
        assert_eq!(app.hub_content_focus_idx, 1);

        // Move to column 5 (last column of 6)
        for _ in 0..5 {
            app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Right]);
        }
        assert_eq!(app.hub_content_focus_col, 5);

        // 6. Down moves to row 2 (Preset: 4 columns) -> column should be automatically clamped to 3!
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Down]);
        assert_eq!(app.hub_content_focus_idx, 2);
        assert!(app.hub_content_focus_col < 4, "Column must be clamped to row's max columns");

        // 7. Cancel returns to LeftTabs
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Cancel]);
        assert_eq!(app.hub_focus_pane, HubFocusPane::LeftTabs);
        assert!(app.hub_open);
    }

    #[test]
    fn test_custom_avatar_and_active_trophy_showcase() {
        let temp_dir = std::env::temp_dir().join(format!("gow_hub_avatar_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _ = std::fs::create_dir_all(&temp_dir);

        // 1. Config serialization with user_avatar_path
        let mut config = LauncherConfig::default();
        assert_eq!(config.user_avatar_path, "");
        config.user_avatar_path = "/tmp/test_avatar.png".to_string();
        let _ = config.save(&temp_dir);
        let loaded = LauncherConfig::load(&temp_dir);
        assert_eq!(loaded.user_avatar_path, "/tmp/test_avatar.png");

        // 2. TextureStore reload_avatar
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut textures = TextureStore::new(&ctx, &PathBuf::from("."));
        // Non-existent path returns false
        assert!(!textures.reload_avatar(&ctx, Path::new("/non/existent/path.png")));

        // Create a minimal 2x2 PNG to test real image loading
        let test_img_path = temp_dir.join("avatar.png");
        let img = image::RgbaImage::new(2, 2);
        let _ = img.save(&test_img_path);
        if test_img_path.exists() {
            assert!(textures.reload_avatar(&ctx, &test_img_path));
            assert!(textures.get("kratos_avatar").is_some());
        }

        // 3. Trophy Database real-time calculation strictly for active games
        let trophy_manager = std::sync::Arc::new(std::sync::Mutex::new(crate::trophy::TrophyManager::new(&temp_dir)));
        {
            let mut mgr = trophy_manager.lock().unwrap();
            assert_eq!(mgr.db.total_count(), 35);
            assert_eq!(mgr.db.total_by_grade(crate::trophy::TrophyGrade::Platinum), 1);
            assert_eq!(mgr.db.total_by_grade(crate::trophy::TrophyGrade::Gold), 5);
            assert_eq!(mgr.db.total_by_grade(crate::trophy::TrophyGrade::Silver), 10);
            assert_eq!(mgr.db.total_by_grade(crate::trophy::TrophyGrade::Bronze), 19);

            // Unlock a trophy and verify sync_from_disk
            mgr.db.unlock(1, 123456);
            mgr.db.save(&temp_dir);
            drop(mgr);
        }

        // 4. Test render_top_hub_drawer with avatar and trophy arguments
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let games = GameItem::get_catalog();
                let mut audio = AudioEngine::new(temp_dir.clone(), false, false, 0.5, 0.5);
                let theme = Ps4Theme::default();
                let mut top_hub_open = true;
                let mut should_exit = false;
                let mut status_msg = None;
                let mut open_trophies = false;
                let mut open_bios_firmware = false;
                let drawer_rect = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(1280.0, 600.0));

                Ps4Dashboard::render_top_hub_drawer(
                    ui,
                    drawer_rect,
                    &mut config,
                    &games,
                    &temp_dir,
                    &mut audio,
                    &theme,
                    &textures,
                    &mut top_hub_open,
                    &mut should_exit,
                    &mut status_msg,
                    &trophy_manager,
                    &mut open_trophies,
                    &mut open_bios_firmware,
                    &mut false,
                    &mut false,
                    &mut false,
                    0,
                    0,
                );
            });
        });
        out.textures_delta.clear();

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_display_mode_fullscreen_and_windowed_toggles() {
        let temp_dir = std::env::temp_dir().join(format!("gow_hub_display_test_{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let _ = std::fs::create_dir_all(&temp_dir);

        let mut config = LauncherConfig::default();
        assert_eq!(config.display_mode, "Tam Ekran");

        // Toggle to Pencereli
        config.display_mode = "Pencereli".to_string();
        let _ = config.save(&temp_dir);
        let loaded = LauncherConfig::load(&temp_dir);
        assert_eq!(loaded.display_mode, "Pencereli");

        // Toggle back to Tam Ekran
        config.display_mode = "Tam Ekran".to_string();
        let _ = config.save(&temp_dir);
        let loaded2 = LauncherConfig::load(&temp_dir);
        assert_eq!(loaded2.display_mode, "Tam Ekran");

        // Verify audio file calm_menu.ogg exists and is playable
        let audio_path = PathBuf::from("assets/audio/calm_menu.ogg");
        assert!(audio_path.exists(), "calm_menu.ogg must exist in assets/audio");

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_gamemode_per_game_configuration_and_toggle() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);

        // 1. Verify all games have gamemode enabled by default
        for gid in &["gow1", "gow2", "gow3", "gow_coo", "gow_gos", "gow_a"] {
            let cfg = app.config.games.get(*gid).unwrap();
            assert!(cfg.gamemode_enabled, "GameMode should be enabled by default for {}", gid);
        }

        // 2. Test toggling GameMode for GOW3 (Tab 1, Row 6)
        let gow3_idx = app.games.iter().position(|g| g.id == "gow3").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = gow3_idx;
        app.hub_open = true;
        app.hub_tab = 1;
        app.hub_focus_pane = HubFocusPane::RightContent;
        app.hub_content_focus_idx = 6; // GameMode row
        app.hub_content_focus_col = 0;

        // Toggle OFF
        app.activate_current_hub_item();
        assert!(!app.config.games.get("gow3").unwrap().gamemode_enabled);

        // Toggle ON
        app.activate_current_hub_item();
        assert!(app.config.games.get("gow3").unwrap().gamemode_enabled);

        // 3. Test toggling GameMode for GOW1 (Tab 1, Row 8)
        let gow1_idx = app.games.iter().position(|g| g.id == "gow1").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = gow1_idx;
        app.hub_content_focus_idx = 8; // GameMode row for GOW1
        app.activate_current_hub_item();
        assert!(!app.config.games.get("gow1").unwrap().gamemode_enabled);
        app.activate_current_hub_item();
        assert!(app.config.games.get("gow1").unwrap().gamemode_enabled);

        // 4. Test toggling GameMode for PSP GOW COO (Tab 1, Row 6)
        let coo_idx = app.games.iter().position(|g| g.id == "gow_coo").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = coo_idx;
        app.hub_content_focus_idx = 6; // GameMode row for PSP
        app.activate_current_hub_item();
        assert!(!app.config.games.get("gow_coo").unwrap().gamemode_enabled);
        app.activate_current_hub_item();
        assert!(app.config.games.get("gow_coo").unwrap().gamemode_enabled);

        // 5. Test toggling GameMode for Ascension (Tab 1, Row 1)
        let a_idx = app.games.iter().position(|g| g.id == "gow_a").unwrap() + SYSTEM_CARD_COUNT;
        app.selected_index = a_idx;
        app.hub_content_focus_idx = 1; // GameMode row for Ascension
        app.activate_current_hub_item();
        assert!(!app.config.games.get("gow_a").unwrap().gamemode_enabled);
        app.activate_current_hub_item();
        assert!(app.config.games.get("gow_a").unwrap().gamemode_enabled);
    }

    #[test]
    fn test_gamepad_launcher_settings_display_mode_switch_applies_viewport_sync() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = false;
        app.launcher_settings_open = true;
        app.config.display_mode = "Pencereli".to_string();
        app.launcher_settings_focus_idx = 1;
        app.launcher_settings_focus_col = 0;

        // Move Up to Row 0 (Display Mode): should default focus to current mode ("Pencereli" => col 0)
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Up], Some(&ctx));
        assert_eq!(app.launcher_settings_focus_idx, 0);
        assert_eq!(app.launcher_settings_focus_col, 0);

        // Move Right to "Tam Ekran" (col 1) and Confirm
        app.handle_gamepad_inputs_with_ctx(
            &[
                crate::gamepad::GamepadNavAction::Right,
                crate::gamepad::GamepadNavAction::Confirm,
            ],
            Some(&ctx),
        );
        assert_eq!(app.launcher_settings_focus_col, 1);
        assert_eq!(app.config.display_mode, "Tam Ekran");
        assert!(!app.pending_display_mode_sync, "With ctx provided, viewport command is sent immediately");
        assert!(app.pending_fullscreen_restore_until.is_some());

        // Move Left back to "Pencereli" (col 0) and Confirm without ctx (fallback sync flag)
        app.handle_gamepad_inputs_with_ctx(
            &[
                crate::gamepad::GamepadNavAction::Left,
                crate::gamepad::GamepadNavAction::Confirm,
            ],
            None,
        );
        assert_eq!(app.launcher_settings_focus_col, 0);
        assert_eq!(app.config.display_mode, "Pencereli");
        assert!(app.pending_display_mode_sync, "Without ctx, pending_display_mode_sync must be armed for next frame");
        assert!(app.pending_fullscreen_restore_until.is_none());
    }

    #[test]
    fn test_bg_fade_skips_transition_between_updates_and_bios_cards() {
        let mut fade = BgFadeManager::new(0);
        // Switching between index 0 (Güncellemeleri Denetle), 1 (BIOS & Firmware), and 2 (Launcher Ayarları)
        // must NOT trigger any fade because all three share the same PS4 procedural background.
        fade.set_target(1);
        assert!(!fade.is_fading);
        assert_eq!(fade.displayed_index, 1);
        assert_eq!(fade.black_opacity(), 0.0);

        fade.set_target(2);
        assert!(!fade.is_fading);
        assert_eq!(fade.displayed_index, 2);
        assert_eq!(fade.black_opacity(), 0.0);

        fade.set_target(0);
        assert!(!fade.is_fading);
        assert_eq!(fade.displayed_index, 0);
        assert_eq!(fade.black_opacity(), 0.0);

        // Switching to index 3 (Gereksinimler) MUST trigger fade (different discovery background).
        fade.set_target(3);
        assert!(fade.is_fading);
        fade.update(0.19);
        assert!(fade.black_opacity() > 0.5);
        fade.update(0.30);
        assert!(!fade.is_fading);
        assert_eq!(fade.displayed_index, 3);

        // Switching from index 3 to 1 and quickly to 0 mid-fade keeps fading smoothly without restarting
        fade.set_target(1);
        assert!(fade.is_fading);
        fade.update(0.10);
        let progress_before = fade.progress;
        fade.set_target(0);
        assert!(fade.is_fading);
        assert_eq!(fade.progress, progress_before);
        fade.update(0.40);
        assert!(!fade.is_fading);
        assert_eq!(fade.displayed_index, 0);
    }

    #[test]
    fn test_smooth_cover_zoom_uv_stays_within_bounds_and_subpixel_continuous() {
        let tex = Vec2::new(1920.0, 1080.0);
        let screen = Vec2::new(1920.0, 1080.0);
        let uv1 = Ps4Dashboard::compute_cover_zoom_uv(tex, screen, 1.0);
        let uv2 = Ps4Dashboard::compute_cover_zoom_uv(tex, screen, 1.0005);
        let uv3 = Ps4Dashboard::compute_cover_zoom_uv(tex, screen, 1.045);

        assert_eq!(uv1, Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)));
        assert!(uv2.width() < uv1.width(), "Sub-pixel zoom step must produce distinct continuous UV");
        assert!(uv3.min.x >= 0.0 && uv3.min.y >= 0.0 && uv3.max.x <= 1.0 && uv3.max.y <= 1.0);

        // Ultrawide screen crops vertically while staying inside [0, 1]
        let uv_wide = Ps4Dashboard::compute_cover_zoom_uv(tex, Vec2::new(2560.0, 1080.0), 1.02);
        assert!(uv_wide.min.x >= 0.0 && uv_wide.max.x <= 1.0);
        assert!(uv_wide.min.y > 0.0 && uv_wide.max.y < 1.0);
    }

    #[test]
    fn test_game_transition_launch_running_and_return_choreography() {
        let mut anim = crate::ps4_ui::GameTransitionAnim::new();
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Idle);
        assert_eq!(anim.dashboard_alpha(), 1.0);
        assert_eq!(anim.card_scale_multiplier(4, 4), 1.0);

        // Start launch for game_idx 1 (card_index = SYSTEM_CARD_COUNT + 1 = 5)
        anim.start_launch(1);
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Launching);
        assert_eq!(anim.launched_card_index, 5);

        // 1. Shrink phase (~0.10s): selected card shrinks below 1.0
        anim.update(0.10);
        let shrink_scale = anim.card_scale_multiplier(5, 5);
        assert!(shrink_scale < 0.96 && shrink_scale >= 0.89, "Expected shrink, got {}", shrink_scale);
        assert_eq!(anim.dashboard_alpha(), 1.0);
        assert!(!anim.should_spawn_now());

        // 2. Growth peak (~0.42s): selected card expands > 1.08, cyan border flashes brightly, shockwaves emit
        anim.update(0.32);
        let peak_scale = anim.card_scale_multiplier(5, 5);
        assert!(peak_scale > 1.08, "Expected hero pop growth, got {}", peak_scale);
        assert!(anim.launch_flash_intensity() > 0.7, "Expected bright cyan peak flash");
        let waves = anim.launch_shockwaves();
        assert!(waves[0].0 > 0.0 && waves[0].1 > 0.0, "Expected expanding launch shockwave");

        // 3. Card fade-out completes by ~0.85s, then pure wallpaper holds for ~2.26s BEFORE triggering game!
        anim.update(0.45);
        assert_eq!(anim.dashboard_alpha(), 0.0, "Cards must be invisible during pure wallpaper hold");
        assert!(!anim.should_spawn_now(), "Game must NOT spawn yet during the 2-3s wallpaper pause");

        // Still pure wallpaper at ~2.0s (no Force Close button yet)
        anim.update(1.15);
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Launching);
        assert!(!anim.should_spawn_now());
        assert_eq!(anim.force_close_button_progress(), 0.0);

        // 4. At ~3.10s, game process triggers and transitions into Running -> Force Close button glides in!
        anim.update(1.15);
        assert!(anim.should_spawn_now());
        anim.process_spawned = true;
        anim.update(0.05);
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Running);
        assert_eq!(anim.dashboard_alpha(), 0.0, "All cards must be completely invisible while running");
        assert_eq!(anim.force_close_button_progress(), 0.0);

        // 5. Force Close button glides into view
        anim.update(0.22);
        let mid_btn = anim.force_close_button_progress();
        assert!(mid_btn > 0.5 && mid_btn < 1.0);
        anim.update(0.30);
        assert_eq!(anim.force_close_button_progress(), 1.0);

        // 6. Game exits -> Returning phase: cards appear smaller (~0.74x) and grow back to 1.0x
        anim.start_return();
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Returning);
        let start_return_scale = anim.card_scale_multiplier(5, 5);
        assert!(start_return_scale < 0.80, "Cards must start smaller on return, got {}", start_return_scale);
        anim.update(0.22);
        let mid_return_scale = anim.card_scale_multiplier(5, 5);
        assert!(mid_return_scale > start_return_scale && mid_return_scale < 1.0);
        assert!(anim.dashboard_alpha() > 0.5);

        // 7. Return completes -> Idle at full size
        anim.update(0.45);
        assert_eq!(anim.phase, crate::ps4_ui::GameTransitionPhase::Idle);
        assert_eq!(anim.card_scale_multiplier(5, 5), 1.0);
        assert_eq!(anim.dashboard_alpha(), 1.0);
    }

    #[test]
    fn test_ps4_startup_intro_full_and_fast_card_intro_choreography() {
        // 1. Full boot mode (startup_intro_enabled = true):
        //    BrandSplash -> LegalNotice -> FadeToBlue -> WavesReveal -> CardIntro -> Done
        let mut intro = crate::ps4_ui::StartupIntroAnim::new(true);
        assert_eq!(intro.phase, crate::ps4_ui::StartupIntroPhase::BrandSplash);
        assert!(intro.is_fullscreen_boot_stage());
        assert_eq!(intro.blue_bg_alpha(), 0.0);

        intro.update(1.2);
        assert!(intro.notice_alpha() > 0.9);
        intro.update(1.6);
        assert_eq!(intro.phase, crate::ps4_ui::StartupIntroPhase::LegalNotice);
        intro.update(2.0);
        assert!(intro.notice_alpha() > 0.9);
        intro.update(3.1);
        assert_eq!(intro.phase, crate::ps4_ui::StartupIntroPhase::FadeToBlue);
        intro.update(0.5);
        assert!(intro.blue_bg_alpha() > 0.2 && intro.blue_bg_alpha() < 0.9);
        assert_eq!(intro.waves_alpha(), 0.0, "Waves must stay hidden until blue background finishes fading in");
        intro.update(0.7);
        assert_eq!(intro.phase, crate::ps4_ui::StartupIntroPhase::WavesReveal);
        intro.update(0.5);
        assert_eq!(intro.blue_bg_alpha(), 1.0);
        assert!(intro.waves_alpha() > 0.2 && intro.waves_alpha() < 0.9);
        intro.update(0.6);
        assert_eq!(intro.phase, crate::ps4_ui::StartupIntroPhase::CardIntro);
        assert!(!intro.is_fullscreen_boot_stage());

        // 2. Fast mode (startup_intro_enabled = false): skips logo/legal straight into CardIntro!
        let mut fast = crate::ps4_ui::StartupIntroAnim::new(false);
        assert_eq!(fast.phase, crate::ps4_ui::StartupIntroPhase::CardIntro);
        assert!(!fast.is_fullscreen_boot_stage());

        // Sub-phase A: Small cards slide right-to-left & proportion themselves, NO blue frame yet
        fast.update(0.20);
        assert!(fast.card_intro_slide_offset_x(3) > fast.card_intro_slide_offset_x(0));
        assert!((fast.card_intro_scale_mult() - 0.62).abs() < 0.01);
        assert_eq!(fast.card_intro_selection_reveal(), 0.0, "Blue frame must NOT appear while sliding small");

        // Sub-phase B: Aligned cards grow smoothly from 0.62x -> 1.00x, STILL no blue frame yet
        fast.update(0.65); // t = 0.85s
        assert_eq!(fast.card_intro_slide_offset_x(2), 0.0);
        assert!(fast.card_intro_scale_mult() > 0.70 && fast.card_intro_scale_mult() < 1.0);
        assert_eq!(fast.card_intro_selection_reveal(), 0.0, "Blue frame appears ONLY after normal size is reached");

        // Sub-phase C: Cards at normal size -> selected card & blue frame illuminate
        fast.update(0.45); // t = 1.30s
        assert!((fast.card_intro_scale_mult() - 1.0).abs() < 0.001);
        assert!(fast.card_intro_selection_reveal() > 0.2 && fast.card_intro_selection_reveal() < 1.0);

        // Complete -> Done
        fast.update(0.35);
        assert_eq!(fast.phase, crate::ps4_ui::StartupIntroPhase::Done);
        assert_eq!(fast.card_intro_selection_reveal(), 1.0);
    }

    #[test]
    fn test_launcher_settings_startup_intro_one_click_toggle() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = false;
        app.launcher_settings_open = true;
        app.config.startup_intro_enabled = true;
        app.launcher_settings_focus_idx = 2;
        app.launcher_settings_focus_col = 0;

        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Confirm], Some(&ctx));
        assert!(!app.config.startup_intro_enabled);

        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Confirm], Some(&ctx));
        assert!(app.config.startup_intro_enabled);
    }

    #[test]
    fn test_boot_chime_wav_is_valid_stereo_pcm_and_silent_during_black_intro() {
        // 1. Verify synthesized royalty-free boot chime WAV decodes cleanly with rodio
        let wav = AudioEngine::synthesize_boot_chime_wav();
        assert!(wav.len() > 100_000, "Boot chime WAV should be >100 KB");
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..12], b"WAVE");
        let decoder = rodio::Decoder::new(std::io::Cursor::new(wav));
        assert!(decoder.is_ok(), "Synthesized boot chime WAV must decode cleanly in rodio");

        // 2. Verify AudioEngine::new_with_autoplay(..., false) stays silent until explicitly started
        let base_dir = PathBuf::from(".");
        let engine = AudioEngine::new_with_autoplay(base_dir, false, true, 0.5, 0.5, false);
        assert!(
            engine.current_track.is_none(),
            "BGM must remain silent during black BrandSplash/LegalNotice boot screens"
        );
    }

    #[test]
    fn test_game_sort_modes_and_selection_preservation() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        let dummy_emu = app.base_dir.join("dummy_emu");
        std::fs::write(&dummy_emu, b"emu").unwrap();
        let emu_str = dummy_emu.to_string_lossy().to_string();
        for (idx, id) in ["gow1", "gow2", "gow_coo", "gow_gos", "gow_a"].iter().enumerate() {
            let iso = app.base_dir.join(format!("{}_{}.iso", id, idx));
            std::fs::write(&iso, vec![0u8; 1024 * 1024 + 10]).unwrap();
            let gc = app.config.games.get_mut(*id).unwrap();
            gc.game_path = iso.to_string_lossy().to_string();
            gc.emulator_bin = emu_str.clone();
        }
        let gow3_dir = app.base_dir.join("CUSA01715_SORT");
        std::fs::create_dir_all(gow3_dir.join("sce_sys")).unwrap();
        std::fs::write(gow3_dir.join("sce_sys/param.sfo"), b"PARAM_SFO_DATA").unwrap();
        let gow3_eboot = gow3_dir.join("eboot.bin");
        std::fs::write(&gow3_eboot, vec![0u8; 600_000]).unwrap();
        {
            let gc3 = app.config.games.get_mut("gow3").unwrap();
            gc3.game_path = gow3_eboot.to_string_lossy().to_string();
            gc3.emulator_bin = emu_str;
        }
        crate::scanner::invalidate_link_status_cache();
        app.refresh_visible_games();

        app.config.per_game_stats.insert(
            "gow_gos".to_string(),
            crate::config::PerGamePlayStats {
                play_time_seconds: 1200,
                last_played_at: 999999,
            },
        );
        // Select gow2 in ReleaseYear order
        let gow2_pos = app.games.iter().position(|g| g.id == "gow2").unwrap();
        app.selected_index = gow2_pos + SYSTEM_CARD_COUNT;
        assert_eq!(app.config.game_sort_mode, crate::config::GameSortMode::ReleaseYear);

        // Cycle -> StoryOrder (Ascension first, GOW3 last) while keeping gow2 selected
        app.cycle_game_sort_mode();
        assert_eq!(app.config.game_sort_mode, crate::config::GameSortMode::StoryOrder);
        assert_eq!(app.games[0].id, "gow_a");
        assert_eq!(app.games[1].id, "gow_coo");
        assert_eq!(app.games[2].id, "gow1");
        assert_eq!(app.games[3].id, "gow_gos");
        assert_eq!(app.games[4].id, "gow2");
        assert_eq!(app.games[5].id, "gow3");
        assert_eq!(app.games[app.selected_index - SYSTEM_CARD_COUNT].id, "gow2");

        // Cycle -> LastPlayed (gow_gos should be first!)
        app.cycle_game_sort_mode();
        assert_eq!(app.config.game_sort_mode, crate::config::GameSortMode::LastPlayed);
        assert_eq!(app.games[0].id, "gow_gos");
        assert_eq!(app.games[app.selected_index - SYSTEM_CARD_COUNT].id, "gow2");

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }

    #[test]
    fn test_exit_confirmation_modal_vs_direct_exit_setting() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = false;

        // By default, direct_exit_enabled is false -> Cancel opens confirmation modal without exiting
        assert!(!app.config.direct_exit_enabled);
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Cancel], Some(&ctx));
        assert!(app.open_exit_confirm);
        assert!(!app.should_exit);

        // Default focus on "Hayır" (1) -> Confirm closes modal cleanly without exiting
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Confirm], Some(&ctx));
        assert!(!app.open_exit_confirm);
        assert!(!app.should_exit);

        // Re-open, switch to "Evet" (0) and Confirm -> sets should_exit = true
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Cancel], Some(&ctx));
        app.handle_gamepad_inputs_with_ctx(
            &[
                crate::gamepad::GamepadNavAction::Left,
                crate::gamepad::GamepadNavAction::Confirm,
            ],
            Some(&ctx),
        );
        assert!(app.should_exit);

        // Now test direct_exit_enabled = true -> skips modal completely
        app.should_exit = false;
        app.open_exit_confirm = false;
        app.config.direct_exit_enabled = true;
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Cancel], Some(&ctx));
        assert!(!app.open_exit_confirm);
        assert!(app.should_exit);
    }

    #[test]
    fn test_top_hub_down_hold_release_guard_before_closing() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = true;
        app.top_hub_focus_idx = 3;

        // Holding Down transitions to row 4 (bottom row) and arms the release guard
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Down], Some(&ctx));
        assert_eq!(app.top_hub_focus_idx, 4);
        assert!(app.top_hub_open);
        assert!(app.top_hub_down_arm_guard);

        // Continuing to repeat Down while held MUST NOT close Top Hub prematurely
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Down], Some(&ctx));
        assert!(app.top_hub_open);

        // Releasing Down (empty actions slice) disarms guard -> next fresh Down closes Top Hub!
        app.handle_gamepad_inputs_with_ctx(&[], Some(&ctx));
        assert!(!app.top_hub_down_arm_guard);
        app.handle_gamepad_inputs_with_ctx(&[crate::gamepad::GamepadNavAction::Down], Some(&ctx));
        assert!(!app.top_hub_open);
    }

    #[test]
    fn test_keyboard_mode_not_overwritten_by_refresh_connected() {
        let mut gm = crate::gamepad::GamepadManager::new(crate::gamepad::ControllerPromptMode::Auto);
        gm.active_device = crate::gamepad::InputDeviceType::Xbox;
        gm.on_keyboard_used();
        assert_eq!(gm.active_device, crate::gamepad::InputDeviceType::Keyboard);
        gm.refresh_connected();
        assert_eq!(gm.active_device, crate::gamepad::InputDeviceType::Keyboard);
    }

    #[test]
    fn test_top_hub_opens_on_arrow_up_without_instant_reclose() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = false;

        // Frame 1: fresh ArrowUp press opens Top Hub cleanly
        let raw1 = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out1 = ctx.run_ui(raw1, |ctx| {
            app.handle_keyboard_inputs(ctx);
        });
        out1.textures_delta.clear();
        assert!(app.top_hub_open, "Top Hub must open on first ArrowUp press");

        // Frame 2: ArrowUp still held down (repeat event) -> Top Hub MUST remain open (no frame-2 snap-shut!)
        let raw2 = egui::RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: None,
                pressed: true,
                repeat: true,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut out2 = ctx.run_ui(raw2, |ctx| {
            app.handle_keyboard_inputs(ctx);
        });
        out2.textures_delta.clear();
        assert!(app.top_hub_open, "Top Hub must stay open while ArrowUp is held on Frame 2");
    }

    #[test]
    fn test_refresh_rate_lock_and_frame_rate_independent_exp_smooth() {
        // 1. 60 Hz monitor: 60 unlocked, 75..=240 locked; effective clamped to 60
        let opts_60 = LauncherConfig::available_refresh_options(60);
        assert_eq!(opts_60[0], (60, true));
        assert!(opts_60[1..].iter().all(|(_, unlocked)| !unlocked));

        let mut cfg = LauncherConfig::default();
        cfg.target_refresh_hz = 144;
        assert_eq!(cfg.effective_refresh_hz(60), 60);

        // 2. 144 Hz monitor: 60..=144 unlocked, 165 & 240 locked
        let opts_144 = LauncherConfig::available_refresh_options(144);
        assert!(opts_144.iter().filter(|(hz, _)| *hz <= 144).all(|(_, u)| *u));
        assert!(opts_144.iter().filter(|(hz, _)| *hz > 144).all(|(_, u)| !*u));
        assert_eq!(cfg.effective_refresh_hz(144), 144);

        // 3. Selecting a locked Hz option via Launcher Ayarları is rejected cleanly
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hardware.refresh_rate_hz = 60;
        app.config.target_refresh_hz = 60;
        app.hub_open = false;
        app.launcher_settings_open = true;
        app.launcher_settings_focus_idx = 1; // Yenileme Hızı (Hz)
        app.launcher_settings_focus_col = 4; // 144 Hz (locked on 60 Hz monitor)
        app.activate_current_launcher_settings_item(Some(&ctx));
        assert_eq!(app.config.target_refresh_hz, 60);
        assert!(app.status_msg.as_ref().map(|(_, is_err)| *is_err).unwrap_or(false));

        // 4. exp_smooth produces identical 1-second progression at 60 Hz and 144 Hz
        let mut val_60 = 0.0_f32;
        for _ in 0..60 {
            val_60 = exp_smooth(val_60, 1.0, 12.0, 1.0 / 60.0);
        }
        let mut val_144 = 0.0_f32;
        for _ in 0..144 {
            val_144 = exp_smooth(val_144, 1.0, 12.0, 1.0 / 144.0);
        }
        assert!(
            (val_60 - val_144).abs() < 0.001,
            "60 Hz ({}) and 144 Hz ({}) must travel identically per second",
            val_60,
            val_144
        );
    }

    #[test]
    fn test_card2_opens_launcher_settings_and_render_no_panic() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        app.hub_open = false;
        app.top_hub_open = false;
        app.selected_index = 2;
        app.launch_selected();
        assert!(app.launcher_settings_open, "Card 2 must open dedicated Launcher Ayarları drawer");

        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cycle_sort = false;
                let mut pick_bg = false;
                let mut open_studio = false;
                let mut clear_bg = false;
                let mut backup_export = false;
                let mut backup_import = false;
                let mut factory_reset = false;
                Ps4Dashboard::render_launcher_settings_drawer(
                    ui,
                    Rect::from_min_size(Pos2::new(0.0, 56.0), Vec2::new(1280.0, 620.0)),
                    &mut app.config,
                    &app.hardware,
                    &mut app.gamepad,
                    &app.base_dir,
                    &mut app.audio,
                    &app.theme,
                    &mut app.launcher_settings_open,
                    &mut app.status_msg,
                    &mut cycle_sort,
                    &mut pick_bg,
                    &mut open_studio,
                    &mut clear_bg,
                    &mut backup_export,
                    &mut backup_import,
                    false,
                    "",
                    &mut factory_reset,
                    1,
                    0,
                );
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn test_background_theme_modal_preview_and_save_workflow() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut app = create_test_app(&ctx);
        let temp_dir = std::env::temp_dir().join(format!(
            "gow_hub_bg_theme_test_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&temp_dir);
        let img_path = temp_dir.join("custom_bg.png");
        let img = image::RgbaImage::new(16, 9);
        let _ = img.save(&img_path);

        assert!(app.textures.reload_custom_bg_preview(&ctx, &img_path));
        app.bg_theme_modal.open = true;
        app.bg_theme_modal.has_unsaved_preview_tex = true;
        app.bg_theme_modal.draft.custom_image_path = img_path.to_string_lossy().to_string();
        app.bg_theme_modal.draft.normal_waves_enabled = false;
        app.bg_theme_modal.draft.normal_ps_symbols_enabled = false;
        app.bg_theme_modal.draft.apply_image_to_discovery = true;
        app.bg_theme_modal.draft.discovery_waves_enabled = true;
        app.bg_theme_modal.draft.discovery_ps_symbols_enabled = false;

        // Render both Normal and Discovery preview modes cleanly without panic
        let glyphs = crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::PlayStation);
        for preview_disc in [false, true] {
            app.bg_theme_modal.preview_discovery = preview_disc;
            let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
                let mut action = crate::ps4_ui::BackgroundThemeModalAction::None;
                Ps4Dashboard::render_background_theme_modal(
                    ctx,
                    &mut app.bg_theme_modal,
                    1.5,
                    &app.textures,
                    &mut app.audio,
                    &app.theme,
                    &glyphs,
                    &mut action,
                );
            });
            out.textures_delta.clear();
        }

        // Apply & Save writes custom image + separate Normal/Discovery toggles to config
        app.config.background_theme = app.bg_theme_modal.draft.clone();
        assert!(app.textures.reload_custom_bg(&ctx, &img_path));
        assert!(app.textures.get("custom_user_bg").is_some());
        assert!(!app.config.background_theme.normal_waves_enabled);
        assert!(!app.config.background_theme.normal_ps_symbols_enabled);
        assert!(app.config.background_theme.apply_image_to_discovery);
        assert!(app.config.background_theme.discovery_waves_enabled);
        assert!(!app.config.background_theme.discovery_ps_symbols_enabled);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_cover_crop_uv_bounds_and_panning() {
        let tex_wide = egui::Vec2::new(3840.0, 1080.0);
        let screen_16_9 = egui::Vec2::new(1920.0, 1080.0);

        let uv_left = Ps4Dashboard::compute_cover_crop_uv(tex_wide, screen_16_9, 1.0, -1.0, 0.0);
        let uv_right = Ps4Dashboard::compute_cover_crop_uv(tex_wide, screen_16_9, 1.0, 1.0, 0.0);
        assert!((uv_left.min.x - 0.0).abs() < 1e-4);
        assert!((uv_right.max.x - 1.0).abs() < 1e-4);
        assert!(uv_left.max.x < uv_right.max.x);

        let uv_zoomed = Ps4Dashboard::compute_cover_crop_uv(tex_wide, screen_16_9, 2.0, 0.5, -0.5);
        assert!(uv_zoomed.min.x >= 0.0 && uv_zoomed.max.x <= 1.0);
        assert!(uv_zoomed.min.y >= 0.0 && uv_zoomed.max.y <= 1.0);
        assert!((uv_zoomed.width() - 0.25).abs() < 1e-4);
        assert!((uv_zoomed.height() - 0.50).abs() < 1e-4);
    }

    #[test]
    fn test_custom_bg_crop_modal_workflow_and_keyboard_gamepad_nav() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut app = create_test_app(&ctx);
        let temp_dir = std::env::temp_dir().join(format!(
            "gow_hub_crop_nav_test_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let _ = std::fs::create_dir_all(&temp_dir);
        app.base_dir = temp_dir.clone();
        let img_path = temp_dir.join("wide_wallpaper.png");
        let img = image::RgbaImage::new(32, 9);
        let _ = img.save(&img_path);

        assert!(app.textures.reload_custom_bg_preview(&ctx, &img_path));

        // Step 1: Picking custom image opens Crop Modal FIRST before Preview Modal
        app.image_crop_modal.open = true;
        app.image_crop_modal.image_path = img_path.clone();
        app.image_crop_modal.focus_idx = 0; // Zoom row

        // Navigate & adjust crop via Gamepad/Keyboard handler
        app.handle_image_crop_modal_nav(0, 5, false, false); // Zoom +0.5 -> 1.50
        assert!((app.image_crop_modal.crop_zoom - 1.5).abs() < 1e-4);

        app.handle_image_crop_modal_nav(1, 0, false, false); // Move to Offset X row
        assert_eq!(app.image_crop_modal.focus_idx, 1);
        app.handle_image_crop_modal_nav(0, -3, false, false); // Offset X = -0.24
        assert!((app.image_crop_modal.crop_offset_x - (-0.24)).abs() < 1e-4);

        // Render crop modal cleanly
        let glyphs = crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::PlayStation);
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            let mut action = crate::ps4_ui::ImageCropModalAction::None;
            Ps4Dashboard::render_image_crop_modal(
                ctx,
                &mut app.image_crop_modal,
                &app.textures,
                &mut app.audio,
                &app.theme,
                &glyphs,
                &mut action,
            );
        });
        out.textures_delta.clear();

        // Confirm crop -> closes Crop modal and opens Theme Preview modal with preserved crop!
        app.handle_image_crop_modal_nav(0, 0, true, false);
        assert!(!app.image_crop_modal.open);
        assert!(app.bg_theme_modal.open);
        assert!((app.bg_theme_modal.draft.custom_image_crop_zoom - 1.5).abs() < 1e-4);
        assert!((app.bg_theme_modal.draft.custom_image_crop_offset_x - (-0.24)).abs() < 1e-4);

        // Step 2: Navigate inside BackgroundThemeModal using keyboard/gamepad helpers
        // Row 1 (presets): Down -> Row 1, Right -> spartan_crimson, Confirm -> applies draft preset
        app.bg_theme_modal.focus_idx = 0;
        app.bg_theme_modal.focus_col = 0;
        app.handle_bg_theme_modal_nav(Some(&ctx), 1, 1, 0, true, false);
        assert_eq!(app.bg_theme_modal.draft.color_preset, "spartan_crimson");

        // Navigate down to Row 3 (Normal Waves) & toggle off via Confirm
        app.handle_bg_theme_modal_nav(Some(&ctx), 2, 0, 0, true, false);
        assert!(!app.bg_theme_modal.draft.normal_waves_enabled);
        assert!(!app.bg_theme_modal.preview_discovery);

        // Navigate down to Row 5 (Apply Image to Discovery) & toggle ON (switches preview to Discovery!)
        app.handle_bg_theme_modal_nav(Some(&ctx), 2, 0, 0, true, false);
        assert!(app.bg_theme_modal.draft.apply_image_to_discovery);
        assert!(app.bg_theme_modal.preview_discovery);

        // Navigate to Footer Row 8 Col 0 (Save & Apply) & Confirm
        app.handle_bg_theme_modal_nav(Some(&ctx), 3, 0, 0, true, false);
        assert!(!app.bg_theme_modal.open);
        assert_eq!(app.config.background_theme.color_preset, "spartan_crimson");
        assert!((app.config.background_theme.custom_image_crop_zoom - 1.5).abs() < 1e-4);
        assert!(app.config.background_theme.apply_image_to_discovery);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_settings_card_asset_exists() {
        let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert!(base_dir.join("assets/ui/settings_card.png").is_file());
    }

    #[test]
    fn test_ascension_path_persistence_across_restarts_and_ps3_game_subfolder() {
        let temp_dir = std::env::temp_dir().join(format!(
            "gow_hub_ascension_persist_{}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
        ));
        let game_dir = temp_dir.join("God of War - Ascension");
        let ps3_game = game_dir.join("PS3_GAME");
        let _ = std::fs::create_dir_all(&ps3_game);
        let sfo_dummy_path = ps3_game.join("PARAM.SFO");
        std::fs::write(&sfo_dummy_path, b"not_psf").unwrap();

        // Picking inner PS3_GAME folder normalizes cleanly to its parent game folder
        let validated = crate::scanner::validate_ascension_path(&ps3_game)
            .expect("Picking PS3_GAME subfolder directly should resolve to parent folder");
        assert_eq!(validated, game_dir);

        // Save config and simulate full launcher restart (reload from disk)
        let mut cfg = LauncherConfig::default_for_os(false);
        cfg.games.get_mut("gow_a").unwrap().game_path = validated.to_string_lossy().to_string();
        cfg.save_for_os(&temp_dir, false).unwrap();

        crate::scanner::invalidate_link_status_cache();
        let reloaded = LauncherConfig::load_for_os(&temp_dir, false);
        assert_eq!(
            reloaded.games.get("gow_a").unwrap().game_path,
            game_dir.to_string_lossy().to_string(),
            "Ascension path must persist across launcher restarts"
        );
        assert_eq!(
            crate::scanner::get_game_link_status("gow_a", &reloaded.games.get("gow_a").unwrap().game_path, &temp_dir),
            crate::scanner::GameLinkStatus::Ready
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_library_and_update_card_assets_exist() {
        let base_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        assert!(base_dir.join("assets/ui/library_card.png").is_file());
        assert!(base_dir.join("assets/ui/update_card.png").is_file());
    }

    #[test]
    fn test_unlinked_games_hidden_and_library_always_last() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        for gc in app.config.games.values_mut() {
            gc.game_path.clear();
            gc.emulator_bin.clear();
        }
        app.config.custom_tool_bins.clear();
        crate::scanner::invalidate_link_status_cache();
        app.refresh_visible_games();

        assert_eq!(app.all_games.len(), 6, "Library always keeps all 6 catalog games");
        assert!(app.games.is_empty(), "Clean unlinked install must hide all games from Home Shelf");
        assert_eq!(app.library_card_index(), SYSTEM_CARD_COUNT, "Library must sit immediately after System cards");
        assert_eq!(app.total_carousel_items(), SYSTEM_CARD_COUNT + 1);

        let eboot = app.base_dir.join("CUSA01715_TEST/eboot.bin");
        let sce_sys = app.base_dir.join("CUSA01715_TEST/sce_sys");
        std::fs::create_dir_all(&sce_sys).unwrap();
        std::fs::write(sce_sys.join("param.sfo"), b"PARAM_SFO_DATA").unwrap();
        std::fs::write(&eboot, vec![0u8; 600_000]).unwrap();
        app.config.games.get_mut("gow3").unwrap().game_path = eboot.to_string_lossy().to_string();
        app.config.games.get_mut("gow3").unwrap().emulator_bin = String::new();
        crate::scanner::invalidate_link_status_cache();
        app.refresh_visible_games();
        assert!(
            !app.games.iter().any(|g| g.id == "gow3"),
            "Without gow3-launcher binary, GOW3 must remain hidden from Home Shelf"
        );
        assert_eq!(app.library_card_index(), SYSTEM_CARD_COUNT + app.games.len());

        let launcher_bin = app.base_dir.join("gow3-launcher");
        std::fs::write(&launcher_bin, b"#!/bin/sh\n").unwrap();
        app.config.games.get_mut("gow3").unwrap().emulator_bin = launcher_bin.to_string_lossy().to_string();
        app.refresh_visible_games();
        assert!(app.games.iter().any(|g| g.id == "gow3"));
        assert_eq!(
            app.library_card_index(),
            SYSTEM_CARD_COUNT + app.games.len(),
            "Library card must always be last after adding a game"
        );

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }

    #[test]
    fn test_library_add_game_requires_emulator_and_two_button_success_popup() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);
        for gc in app.config.games.values_mut() {
            gc.game_path.clear();
            gc.emulator_bin.clear();
        }
        app.config.custom_tool_bins.clear();
        crate::scanner::invalidate_link_status_cache();
        app.refresh_visible_games();

        let eboot = app.base_dir.join("CUSA01715_LIB/eboot.bin");
        let sce_sys = app.base_dir.join("CUSA01715_LIB/sce_sys");
        std::fs::create_dir_all(&sce_sys).unwrap();
        std::fs::write(sce_sys.join("param.sfo"), b"PARAM_SFO_DATA").unwrap();
        std::fs::write(&eboot, vec![0u8; 600_000]).unwrap();

        app.library_hub_open = true;
        app.finalize_game_path_assignment("gow3", eboot.clone());
        let err_pop = app.popup_modal.as_ref().expect("Must show error popup when launcher is missing");
        assert_eq!(err_pop.kind, crate::ps4_ui::PopupKind::Error);
        assert_eq!(err_pop.open_requirements_item, Some(2));
        assert!(!err_pop.show_return_to_home);
        assert!(!app.games.iter().any(|g| g.id == "gow3"));
        app.popup_modal = None;

        let launcher_bin = app.base_dir.join("gow3-launcher");
        std::fs::write(&launcher_bin, b"#!/bin/sh\n").unwrap();
        app.config.games.get_mut("gow3").unwrap().emulator_bin = launcher_bin.to_string_lossy().to_string();
        app.finalize_game_path_assignment("gow3", eboot);

        let ok_pop = app.popup_modal.as_ref().expect("Must show success popup when game + launcher ready");
        assert_eq!(ok_pop.kind, crate::ps4_ui::PopupKind::Success);
        assert_eq!(ok_pop.title, "Oyun Başarıyla Yüklendi");
        assert!(ok_pop.show_return_to_home, "Success popup must provide 'Tamam' and 'Ana Menüye Dön' choices");
        assert_eq!(ok_pop.return_to_home_game_id.as_deref(), Some("gow3"));
        assert!(app.games.iter().any(|g| g.id == "gow3"));

        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Confirm]);
        assert!(app.popup_modal.is_none());
        assert!(!app.library_hub_open);
        assert_eq!(app.games[app.selected_index - SYSTEM_CARD_COUNT].id, "gow3");

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }

    #[test]
    fn test_library_hub_render_and_navigation_no_panic() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut app = create_test_app(&ctx);
        for gc in app.config.games.values_mut() {
            gc.game_path.clear();
            gc.emulator_bin.clear();
        }
        app.config.custom_tool_bins.clear();
        crate::scanner::invalidate_link_status_cache();
        app.open_library();

        let glyphs = crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::PlayStation);
        let displayed = app.library_filtered_games();
        let emu_checks: Vec<Result<String, (usize, String)>> = displayed
            .iter()
            .map(|g| app.check_game_emulator_ready(g))
            .collect();
        let ready_cnt = app.library_ready_count();
        let total_cnt = app.all_games.len();

        // 1. Render 2x3 Library Grid during entrance animation AND settled state without panic
        app.library_entry_timer = 0.22;
        let mut dummy_launch_rect = None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut act = crate::ps4_ui::LibraryHubAction::None;
                Ps4Dashboard::render_library_grid_screen(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 620.0)),
                    &displayed,
                    &mut app.library_selected_item,
                    &app.config,
                    &app.base_dir,
                    &app.textures,
                    &emu_checks,
                    ready_cnt,
                    total_cnt,
                    app.library_filter,
                    app.library_entry_timer,
                    &app.library_card_anim,
                    1.0,
                    true,
                    &mut app.audio,
                    &app.theme,
                    &glyphs,
                    app.library_header_focus,
                    &mut act,
                    &mut dummy_launch_rect,
                );
            });
        });
        out.textures_delta.clear();
        app.library_entry_timer = 1.0;

        // 1b. Verify Home Library card launch animation -> invisible cards -> pause -> opens 2x3 Library
        app.library_hub_open = false;
        app.selected_index = app.library_card_index();
        app.start_library_open_transition();
        assert!(app.game_transition.is_launching());
        assert_eq!(app.game_transition.launch_kind, crate::ps4_ui::GameLaunchKind::Library);
        app.game_transition.update(0.86);
        assert!(app.game_transition.dashboard_alpha() <= 0.001, "Home cards must vanish before Library opens");
        assert!(!app.game_transition.should_open_library_now(), "Must wait briefly after Home cards vanish");
        app.game_transition.update(0.35);
        assert!(app.game_transition.should_open_library_now());
        app.game_transition.reset_idle();
        app.open_library();
        assert!(app.library_hub_open);
        assert_eq!(app.library_entry_timer, 0.0);
        app.library_entry_timer = 1.0;

        // 1c. Verify custom sort reflection & filter modes ("Tümü" -> "Yüklü" (empty state) -> "Yüklü Değil" -> "Tümü")
        app.execute_library_action(crate::ps4_ui::LibraryHubAction::CycleSort);
        assert_eq!(app.config.game_sort_mode, crate::config::GameSortMode::StoryOrder);
        assert_eq!(app.library_filtered_games()[0].id, "gow_a");
        app.execute_library_action(crate::ps4_ui::LibraryHubAction::CycleFilter);
        assert_eq!(app.library_filter, crate::ps4_ui::LibraryFilterMode::Installed);
        assert!(app.library_filtered_games().is_empty());
        let mut out_empty = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut act = crate::ps4_ui::LibraryHubAction::None;
                Ps4Dashboard::render_library_grid_screen(
                    ui,
                    Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 620.0)),
                    &app.library_filtered_games(),
                    &mut app.library_selected_item,
                    &app.config,
                    &app.base_dir,
                    &app.textures,
                    &[],
                    0,
                    total_cnt,
                    app.library_filter,
                    1.0,
                    &app.library_card_anim,
                    1.0,
                    true,
                    &mut app.audio,
                    &app.theme,
                    &glyphs,
                    app.library_header_focus,
                    &mut act,
                    &mut dummy_launch_rect,
                );
            });
        });
        out_empty.textures_delta.clear();
        app.execute_library_action(crate::ps4_ui::LibraryHubAction::ResetFilter);
        assert_eq!(app.library_filter, crate::ps4_ui::LibraryFilterMode::All);
        app.config.game_sort_mode = crate::config::GameSortMode::ReleaseYear;
        app.refresh_visible_games();

        // 2. Test 2x3 grid keyboard/gamepad traversal (Right -> Down -> Left -> Up)
        app.handle_library_hub_nav(0, 1, false, false);
        assert_eq!(app.library_selected_item, 1);
        app.handle_library_hub_nav(1, 0, false, false);
        assert_eq!(app.library_selected_item, 4);
        app.handle_library_hub_nav(0, -1, false, false);
        assert_eq!(app.library_selected_item, 3);
        app.handle_library_hub_nav(-1, 0, false, false);
        assert_eq!(app.library_selected_item, 0);

        // Test Row 0 -> Up enters Library header buttons (0: Klasörden Toplu Tara, 1: Ana Menüye Dön), Down returns
        app.handle_library_hub_nav(-1, 0, false, false);
        assert_eq!(app.library_header_focus, Some(0));
        app.handle_library_hub_nav(0, 1, false, false);
        assert_eq!(app.library_header_focus, Some(1));
        app.handle_library_hub_nav(1, 0, false, false);
        assert_eq!(app.library_header_focus, None);

        // 3. Selecting an uninstalled game plays Library card launch animation -> cards vanish -> wait -> Game Setup Pop-up opens
        app.handle_library_hub_nav(0, 0, true, false);
        assert!(app.library_card_anim.is_animating());
        assert!(app.library_setup_game_id.is_none());
        app.library_card_anim.update(0.86);
        assert!(app.library_card_anim.grid_alpha() <= 0.001, "Library cards must vanish before setup modal");
        assert!(!app.library_card_anim.should_open_modal_now());
        app.library_card_anim.update(0.25);
        assert!(app.library_card_anim.should_open_modal_now());
        let cidx = app.library_card_anim.card_idx;
        app.library_card_anim.mark_revealed();
        app.activate_library_game_card(cidx);
        assert_eq!(app.library_setup_game_id.as_deref(), Some(app.all_games[0].id));
        let modal_game = app.all_games[0].clone();
        let modal_cfg = app.config.games.get(modal_game.id).cloned().unwrap_or_default();
        let mut out2 = ctx.run_ui(egui::RawInput::default(), |ctx| {
            let mut act = crate::ps4_ui::LibraryHubAction::None;
            Ps4Dashboard::render_library_game_setup_modal(
                ctx,
                &modal_game,
                &modal_cfg,
                &app.base_dir,
                &app.textures,
                &emu_checks[0],
                app.library_modal_focus_row,
                app.library_modal_focus_col,
                &mut app.audio,
                &app.theme,
                &glyphs,
                &mut act,
            );
        });
        out2.textures_delta.clear();

        // Cancel closes Setup Pop-up and restores Library cards, second Cancel returns to Home
        app.handle_library_hub_nav(0, 0, false, true);
        assert!(app.library_setup_game_id.is_none());
        app.library_card_anim.reset();
        assert!(app.library_hub_open);
        app.handle_library_hub_nav(0, 0, false, true);
        assert!(!app.library_hub_open);

        // 4. Selecting an already-installed game plays Library card launch animation -> opens "Oyun Zaten Yüklü" 3-button Pop-up
        //    (0: Tamam, 1: Dosyayı Değiştir, 2: Ana Menüye Dön)
        let iso = app.base_dir.join("gow1_installed.iso");
        let emu = app.base_dir.join("pcsx2_installed");
        std::fs::write(&iso, vec![0u8; 1024 * 1024 + 10]).unwrap();
        std::fs::write(&emu, b"emu").unwrap();
        {
            let gc1 = app.config.games.get_mut("gow1").unwrap();
            gc1.game_path = iso.to_string_lossy().to_string();
            gc1.emulator_bin = emu.to_string_lossy().to_string();
        }
        crate::scanner::invalidate_link_status_cache();
        app.open_library();
        let gow1_pos = app.all_games.iter().position(|g| g.id == "gow1").unwrap();
        app.library_selected_item = gow1_pos;
        app.handle_library_hub_nav(0, 0, true, false);
        assert!(app.library_card_anim.is_animating());
        app.library_card_anim.update(1.12);
        assert!(app.library_card_anim.should_open_modal_now());
        let icidx = app.library_card_anim.card_idx;
        app.library_card_anim.mark_revealed();
        app.activate_library_game_card(icidx);
        assert!(app.library_setup_game_id.is_none());
        let installed_pop = app.popup_modal.as_ref().expect("Must notify user when clicking an already installed game");
        assert_eq!(installed_pop.title, "Oyun Zaten Yüklü");
        assert_eq!(installed_pop.manage_library_game_id.as_deref(), Some("gow1"));

        // Stepping Right focuses "Dosyayı Değiştir" (focus_col == 1) and Confirm opens Setup Modal!
        app.handle_gamepad_inputs(&[
            crate::gamepad::GamepadNavAction::Right,
            crate::gamepad::GamepadNavAction::Confirm,
        ]);
        assert!(app.popup_modal.is_none());
        assert_eq!(app.library_setup_game_id.as_deref(), Some("gow1"));
        app.library_setup_game_id = None;

        // 5. Verify bulk directory scan helper links games and adds ready ones to Home Shelf
        let bulk_root = app.base_dir.join("bulk_folder");
        std::fs::create_dir_all(bulk_root.join("CUSA01715/sce_sys")).unwrap();
        std::fs::write(bulk_root.join("CUSA01715/sce_sys/param.sfo"), b"PARAM_SFO_DATA").unwrap();
        let bulk_eboot = bulk_root.join("CUSA01715/eboot.bin");
        std::fs::write(&bulk_eboot, vec![0u8; 600_000]).unwrap();
        let gow3_bin = app.base_dir.join("gow3-launcher");
        std::fs::write(&gow3_bin, b"#!/bin/sh\n").unwrap();
        app.config.games.get_mut("gow3").unwrap().emulator_bin = gow3_bin.to_string_lossy().to_string();
        let matches = crate::scanner::scan_directory_for_all_games(&bulk_root);
        assert_eq!(matches.len(), 1);
        app.apply_bulk_scan_matches(bulk_root, matches);
        assert!(app.games.iter().any(|g| g.id == "gow3"));
        let bulk_pop = app.popup_modal.as_ref().expect("Must summarize bulk scan results");
        assert_eq!(bulk_pop.title, "Toplu Tarama Tamamlandı");

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }

    #[test]
    fn test_factory_reset_choreography_and_initial_setup_restart_persistence() {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut app = create_test_app(&ctx);
        app.config.first_run_completed = true;
        app.config.user_profile_name = "CustomSpartan".to_string();
        app.config.save(&app.base_dir).unwrap();
        std::fs::write(app.base_dir.join("trophies.json"), b"{}").unwrap();

        // 1. Trigger two-step confirmation -> Step 1 -> Step 2 -> Execute Factory Reset
        app.request_factory_reset_modal();
        assert!(matches!(
            app.factory_reset_confirm,
            crate::ps4_ui::FactoryResetModalStep::Step1Checklist { focus_col: 1 }
        ));
        // Move Left to "Devam Et" (focus_col = 0) and Confirm -> Step 2
        app.handle_gamepad_inputs(&[
            crate::gamepad::GamepadNavAction::Left,
            crate::gamepad::GamepadNavAction::Confirm,
        ]);
        assert!(matches!(
            app.factory_reset_confirm,
            crate::ps4_ui::FactoryResetModalStep::Step2FinalConfirm { focus_col: 1 }
        ));
        // Move Left to "Sıfırla" (focus_col = 0) and Confirm -> starts FactoryResetAnim!
        app.handle_gamepad_inputs(&[
            crate::gamepad::GamepadNavAction::Left,
            crate::gamepad::GamepadNavAction::Confirm,
        ]);
        assert!(matches!(
            app.factory_reset_confirm,
            crate::ps4_ui::FactoryResetModalStep::None
        ));
        assert!(app.factory_reset_anim.is_active());
        assert_eq!(app.factory_reset_anim.phase, crate::ps4_ui::FactoryResetPhase::Wiping);
        assert!(!app.base_dir.join("trophies.json").exists());
        assert!(!app.config.first_run_completed);
        assert_eq!(app.config.user_profile_name, "ScreamAngel");
        assert!(app.games.is_empty());

        // 2. Step through all animation stages (Wiping -> Restarting -> PreLineBlack -> LightBarLine -> PostLineBlack -> BootIntro + OOBE)
        for _ in 0..80 {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
                crate::ps4_ui::Ps4Dashboard::render_factory_reset_sequence(ctx, &app.factory_reset_anim);
            });
            out.textures_delta.clear();
            if app.factory_reset_anim.update(0.15) {
                app.startup_intro = crate::ps4_ui::StartupIntroAnim::new(true);
                app.initial_setup = crate::ps4_ui::InitialSetupWizardState {
                    active: true,
                    step: 0,
                    focus_idx: 0,
                    focus_col: 0,
                };
                break;
            }
        }
        assert!(!app.factory_reset_anim.is_active());
        assert!(app.startup_intro.is_active());
        assert!(app.initial_setup.active);

        // 3. Reloading config BEFORE completing setup must still keep first_run_completed == false!
        let reloaded_incomplete = LauncherConfig::load(&app.base_dir);
        assert!(
            !reloaded_incomplete.first_run_completed,
            "Incomplete OOBE must restart from Step 0 on next launch"
        );

        // 4. Verify blank username during wizard is NOT overwritten mid-typing, and all anim_* floats are 0.0 after reset!
        assert_eq!(app.anim_launcher_settings_progress, 0.0);
        assert_eq!(app.anim_hub_progress, 0.0);
        app.startup_intro = crate::ps4_ui::StartupIntroAnim::done();
        app.config.user_profile_name.clear();
        let mut out_w = ctx.run_ui(egui::RawInput::default(), |ctx| {
            let mut act = crate::ps4_ui::InitialSetupAction::None;
            crate::ps4_ui::Ps4Dashboard::render_initial_setup_wizard(
                ctx,
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0)),
                &mut app.initial_setup,
                &mut app.config,
                &app.hardware,
                &app.textures,
                &mut app.audio,
                &app.theme,
                &crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::Keyboard),
                &mut act,
            );
        });
        out_w.textures_delta.clear();
        assert!(
            app.config.user_profile_name.is_empty(),
            "Blank profile name must stay empty while user is typing"
        );
        app.config.user_profile_name = "HeroTest".to_string();

        // 5. Verify BGM off/on resets current_track so turning BGM back on restarts immediately on any card
        app.audio.current_track = Some("calm_menu.ogg".to_string());
        app.audio.set_music_enabled(false);
        assert!(app.audio.current_track.is_none());

        app.complete_initial_setup();
        assert!(!app.initial_setup.active);
        assert!(app.config.first_run_completed);
        assert!(app.home_tour.active);
        let reloaded_done = LauncherConfig::load(&app.base_dir);
        assert!(reloaded_done.first_run_completed);
        assert_eq!(reloaded_done.user_profile_name, "HeroTest");

        // Render & skip Home Tour via Cancel
        let mut out_t = ctx.run_ui(egui::RawInput::default(), |ctx| {
            crate::ps4_ui::Ps4Dashboard::render_home_tour_overlay(
                ctx,
                Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 720.0)),
                &mut app.home_tour,
                &mut app.audio,
                &app.theme,
                &crate::gamepad::PromptGlyphs::for_device(crate::gamepad::InputDeviceType::Keyboard),
            );
        });
        out_t.textures_delta.clear();
        app.handle_home_tour_nav(0, false, true);
        assert!(!app.home_tour.active);

        // 6. Verify Requirements Hub RightContent horizontal column traversal reaches Terminal/Pick/Reset buttons
        app.requirements_hub_open = true;
        app.requirements_selected_item = 0;
        app.requirements_focus_pane = HubFocusPane::LeftTabs;
        app.requirements_content_focus_col = 0;
        app.handle_gamepad_inputs(&[
            crate::gamepad::GamepadNavAction::Right,
            crate::gamepad::GamepadNavAction::Right,
        ]);
        assert_eq!(app.requirements_focus_pane, HubFocusPane::RightContent);
        assert_eq!(app.requirements_content_focus_col, 1);
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Left]);
        assert_eq!(app.requirements_content_focus_col, 0);
        assert_eq!(app.requirements_focus_pane, HubFocusPane::RightContent);
        app.handle_gamepad_inputs(&[crate::gamepad::GamepadNavAction::Left]);
        assert_eq!(app.requirements_focus_pane, HubFocusPane::LeftTabs);
        app.requirements_hub_open = false;

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }

    #[test]
    fn test_avatar_crop_modal_workflow_nonsquare_to_circle() {
        let ctx = egui::Context::default();
        let mut app = create_test_app(&ctx);

        let src_img = app.base_dir.join("wide_portrait.png");
        let mut img = image::RgbaImage::new(600, 300);
        for y in 0..300 {
            for x in 0..600 {
                let px = if x < 300 {
                    image::Rgba([40, 200, 90, 255])
                } else {
                    image::Rgba([230, 175, 45, 255])
                };
                img.put_pixel(x, y, px);
            }
        }
        img.save(&src_img).unwrap();

        assert!(app.textures.reload_avatar_preview(&ctx, &src_img));
        app.avatar_crop_modal.image_path = src_img.clone();
        app.avatar_crop_modal.crop_zoom = 1.0;
        app.avatar_crop_modal.crop_offset_x = 0.0;
        app.avatar_crop_modal.crop_offset_y = 0.0;
        app.avatar_crop_modal.focus_idx = 0; // Zoom row
        app.avatar_crop_modal.open = true;

        // Keyboard/gamepad zoom + right pan to select right-hand gold square
        app.handle_avatar_crop_modal_nav(Some(&ctx), 0, 5, false, false);
        assert!((app.avatar_crop_modal.crop_zoom - 1.5).abs() < 1e-4);
        app.handle_avatar_crop_modal_nav(Some(&ctx), 1, 0, false, false); // Focus Offset X
        app.handle_avatar_crop_modal_nav(Some(&ctx), 0, 12, false, false); // Offset X = +0.96

        let mut fonts = egui::FontDefinitions::default();
        let prop = fonts
            .families
            .get(&egui::FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        fonts
            .families
            .insert(egui::FontFamily::Name("GodOfWar".into()), prop);
        ctx.set_fonts(fonts);

        let mut act = crate::ps4_ui::AvatarCropModalAction::None;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            crate::ps4_ui::Ps4Dashboard::render_avatar_crop_modal(
                ui.ctx(),
                &mut app.avatar_crop_modal,
                &app.textures,
                &mut app.audio,
                &app.theme,
                &app.gamepad.glyphs(),
                &mut act,
            );
        });
        out.textures_delta.clear();

        // Confirm crop
        app.handle_avatar_crop_modal_nav(Some(&ctx), 0, 0, true, false);
        assert!(!app.avatar_crop_modal.open);
        let saved = std::path::PathBuf::from(&app.config.user_avatar_path);
        assert!(saved.is_file());
        let cropped = image::open(&saved).unwrap();
        assert_eq!(cropped.width(), 512);
        assert_eq!(cropped.height(), 512);
        let px = cropped.to_rgba8().get_pixel(256, 256).0;
        assert!(px[0] > 200 && px[1] > 140 && px[2] < 80);

        let _ = std::fs::remove_dir_all(&app.base_dir);
    }
}

