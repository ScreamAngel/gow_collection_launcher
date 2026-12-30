use crate::audio::AudioEngine;
use crate::config::{GameConfig, LauncherConfig};
use crate::game::GameItem;
use crate::gow3_config::Gow3Config;
use crate::hardware::HardwareProfile;
use crate::mod_manager::{open_mods_folder, scan_installed_mods, InstalledMod, ModsConfig};
use crate::scanner::{scan_for_gow3, GameLinkStatus};
use crate::textures::TextureStore;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub struct Ps4Theme {
    pub ps_cyan: Color32,
    pub gold: Color32,
    pub crimson: Color32,
    pub white: Color32,
    pub text_muted: Color32,
}

impl Default for Ps4Theme {
    fn default() -> Self {
        Self {
            ps_cyan: Color32::from_rgb(0, 225, 255),
            gold: Color32::from_rgb(245, 195, 75),
            crimson: Color32::from_rgb(215, 40, 55),
            white: Color32::from_rgb(248, 250, 255),
            text_muted: Color32::from_rgb(180, 195, 220),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum BiosFirmwareAction {
    None,
    SelectPcsx2Bios(String),
    TogglePcsx2FastBoot(bool),
    ApplyPcsx2SpeedProfile(crate::bios_firmware_manager::Pcsx2SpeedProfile),
    ChangePcsx2BiosDir,
    ResetPcsx2BiosDirToDefault,
    ImportPcsx2BiosFile,
    PickLocalPs3Pup,
    InstallSelectedPs3Pup,
    ClearSelectedPs3Pup,
    #[allow(dead_code)]
    DownloadOfficialPs3Pup,
    LaunchVirtualPs3Vsh,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AscensionHubAction {
    None,
    CheckUpdates,
    DownloadPkg { url: String, ver: String, size_bytes: u64 },
    TogglePatch { key: &'static str, enabled: bool },
    SaveConfig,
}

#[derive(Debug, Clone)]
pub struct BackgroundThemeModalState {
    pub open: bool,
    pub draft: crate::config::BackgroundThemeConfig,
    /// false = Normal (Ana Sistem) Arka Planı önizlemesi, true = Gereksinimler arka planı önizlemesi
    pub preview_discovery: bool,
    pub has_unsaved_preview_tex: bool,
    pub focus_idx: usize,
    pub focus_col: usize,
}

impl Default for BackgroundThemeModalState {
    fn default() -> Self {
        Self {
            open: false,
            draft: crate::config::BackgroundThemeConfig::default(),
            preview_discovery: false,
            has_unsaved_preview_tex: false,
            focus_idx: 0,
            focus_col: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackgroundThemeModalAction {
    None,
    PickImage,
    OpenCrop,
    ClearImage,
    SaveAndApply,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryFilterMode {
    #[default]
    All,
    Installed,
    Missing,
}

impl LibraryFilterMode {
    pub fn next(&self) -> Self {
        match self {
            Self::All => Self::Installed,
            Self::Installed => Self::Missing,
            Self::Missing => Self::All,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::All => "Tümü",
            Self::Installed => "Yüklü",
            Self::Missing => "Yüklü Değil",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryHubAction {
    None,
    SelectGameCard(usize),
    CycleFilter,
    ResetFilter,
    CycleSort,
    BulkScanLibrary,
    BrowseGame(String),
    AutoScanGow3,
    ResetGame(String),
    OpenRequirements(usize),
    CloseModal,
    CloseLibrary,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactoryResetModalStep {
    None,
    Step1Checklist { focus_col: usize },
    Step2FinalConfirm { focus_col: usize },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactoryResetPhase {
    Inactive,
    Wiping,
    Restarting,
    PreLineBlack,
    LightBarLine,
    PostLineBlack,
}

#[derive(Debug, Clone)]
pub struct FactoryResetAnim {
    pub phase: FactoryResetPhase,
    pub timer: f32,
}

impl FactoryResetAnim {
    pub const WIPING_SEC: f32 = 1.85;
    pub const RESTARTING_SEC: f32 = 0.95;
    pub const PRE_LINE_BLACK_SEC: f32 = 0.55;
    pub const LINE_DOT_END_SEC: f32 = 0.42;
    pub const LINE_EXPAND_END_SEC: f32 = 1.05;
    pub const SWEEP_COUNT: usize = 5;
    pub const SWEEP_EACH_SEC: f32 = 0.68;
    pub const LINE_SWEEPS_END_SEC: f32 = 1.05 + (5.0 * 0.68);
    pub const LINE_FADE_END_SEC: f32 = 4.95;
    pub const POST_LINE_BLACK_SEC: f32 = 0.70;

    pub fn new() -> Self {
        Self {
            phase: FactoryResetPhase::Inactive,
            timer: 0.0,
        }
    }

    pub fn is_active(&self) -> bool {
        self.phase != FactoryResetPhase::Inactive
    }

    pub fn start(&mut self) {
        self.phase = FactoryResetPhase::Wiping;
        self.timer = 0.0;
    }

    /// Advances the reset/reboot sequence; returns `true` on the frame it finishes cleanly.
    pub fn update(&mut self, dt: f32) -> bool {
        if self.phase == FactoryResetPhase::Inactive {
            return false;
        }
        self.timer += dt;
        match self.phase {
            FactoryResetPhase::Inactive => false,
            FactoryResetPhase::Wiping => {
                if self.timer >= Self::WIPING_SEC {
                    self.phase = FactoryResetPhase::Restarting;
                    self.timer = 0.0;
                }
                false
            }
            FactoryResetPhase::Restarting => {
                if self.timer >= Self::RESTARTING_SEC {
                    self.phase = FactoryResetPhase::PreLineBlack;
                    self.timer = 0.0;
                }
                false
            }
            FactoryResetPhase::PreLineBlack => {
                if self.timer >= Self::PRE_LINE_BLACK_SEC {
                    self.phase = FactoryResetPhase::LightBarLine;
                    self.timer = 0.0;
                }
                false
            }
            FactoryResetPhase::LightBarLine => {
                if self.timer >= Self::LINE_FADE_END_SEC {
                    self.phase = FactoryResetPhase::PostLineBlack;
                    self.timer = 0.0;
                }
                false
            }
            FactoryResetPhase::PostLineBlack => {
                if self.timer >= Self::POST_LINE_BLACK_SEC {
                    self.phase = FactoryResetPhase::Inactive;
                    self.timer = 0.0;
                    return true;
                }
                false
            }
        }
    }

    pub fn wiping_percent(&self) -> u8 {
        if self.phase != FactoryResetPhase::Wiping {
            return 100;
        }
        let u = (self.timer / Self::WIPING_SEC).clamp(0.0, 1.0);
        let smooth = u * u * (3.0 - 2.0 * u);
        (smooth * 100.0).round().clamp(0.0, 100.0) as u8
    }
}

#[derive(Debug, Clone)]
pub struct InitialSetupWizardState {
    pub active: bool,
    /// 0: Hesap Oluşturma, 1: Tema & Efektler, 2: Ekran & Hz, 3: Temel Ayarlar & Tamamla
    pub step: usize,
    pub focus_idx: usize,
    pub focus_col: usize,
}

impl Default for InitialSetupWizardState {
    fn default() -> Self {
        Self {
            active: false,
            step: 0,
            focus_idx: 0,
            focus_col: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InitialSetupAction {
    None,
    PickAvatar,
    ResetAvatar,
    SetDisplayMode(String),
    Complete,
}

#[derive(Debug, Clone)]
pub struct HomeTourState {
    pub active: bool,
    /// 0..4 fast onboarding steps over Home Screen
    pub step: usize,
    /// 0: Geri, 1: Eğitimi Atla, 2: İleri / Başlayalım
    pub focus_col: usize,
}

impl Default for HomeTourState {
    fn default() -> Self {
        Self {
            active: false,
            step: 0,
            focus_col: 2,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ImageCropModalState {
    pub open: bool,
    pub image_path: PathBuf,
    pub crop_zoom: f32,
    pub crop_offset_x: f32,
    pub crop_offset_y: f32,
    /// 0: Zoom, 1: Offset X, 2: Offset Y, 3: Action buttons (0=Confirm, 1=Reset, 2=Cancel)
    pub focus_idx: usize,
    pub focus_col: usize,
    pub reopen_preview_on_cancel: bool,
}

impl Default for ImageCropModalState {
    fn default() -> Self {
        Self {
            open: false,
            image_path: PathBuf::new(),
            crop_zoom: 1.0,
            crop_offset_x: 0.0,
            crop_offset_y: 0.0,
            focus_idx: 3,
            focus_col: 0,
            reopen_preview_on_cancel: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageCropModalAction {
    None,
    ConfirmAndOpenPreview,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct AvatarCropModalState {
    pub open: bool,
    pub image_path: PathBuf,
    pub crop_zoom: f32,
    pub crop_offset_x: f32,
    pub crop_offset_y: f32,
    /// 0: Zoom, 1: Offset X, 2: Offset Y, 3: Action buttons (0=Confirm, 1=Reset, 2=Cancel)
    pub focus_idx: usize,
    pub focus_col: usize,
}

impl Default for AvatarCropModalState {
    fn default() -> Self {
        Self {
            open: false,
            image_path: PathBuf::new(),
            crop_zoom: 1.0,
            crop_offset_x: 0.0,
            crop_offset_y: 0.0,
            focus_idx: 3,
            focus_col: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvatarCropModalAction {
    None,
    ConfirmAndApply,
    Cancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupKind {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone)]
pub struct PopupModal {
    pub title: String,
    pub message: String,
    pub kind: PopupKind,
    pub copy_command: Option<String>,
    pub open_requirements_item: Option<usize>,
    pub open_url: Option<String>,
    pub copied_feedback: bool,
    /// Two-option success prompt ("Tamam" + "Ana Menüye Dön") shown after linking a game in Library.
    pub show_return_to_home: bool,
    pub return_to_home_game_id: Option<String>,
    /// Optional 3rd action ("Dosyayı Değiştir") when notifying that a clicked game is already installed.
    pub manage_library_game_id: Option<String>,
    pub focus_col: usize,
}

impl PopupModal {
    pub fn info(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            kind: PopupKind::Info,
            copy_command: None,
            open_requirements_item: None,
            open_url: None,
            copied_feedback: false,
            show_return_to_home: false,
            return_to_home_game_id: None,
            manage_library_game_id: None,
            focus_col: 0,
        }
    }

    pub fn success(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            kind: PopupKind::Success,
            copy_command: None,
            open_requirements_item: None,
            open_url: None,
            copied_feedback: false,
            show_return_to_home: false,
            return_to_home_game_id: None,
            manage_library_game_id: None,
            focus_col: 0,
        }
    }

    pub fn warning(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            kind: PopupKind::Warning,
            copy_command: None,
            open_requirements_item: None,
            open_url: None,
            copied_feedback: false,
            show_return_to_home: false,
            return_to_home_game_id: None,
            manage_library_game_id: None,
            focus_col: 0,
        }
    }

    pub fn error(title: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            message: message.into(),
            kind: PopupKind::Error,
            copy_command: None,
            open_requirements_item: None,
            open_url: None,
            copied_feedback: false,
            show_return_to_home: false,
            return_to_home_game_id: None,
            manage_library_game_id: None,
            focus_col: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequirementsHubAction {
    None,
    InstallOrDownload(usize),
    PickCustomBinary(usize),
    ResetCustomBinary(usize),
    ShowInstallCommands(usize),
}

#[allow(dead_code)]
pub fn format_playtime_tr(secs: u64) -> String {
    if secs == 0 {
        return "Henüz oynanmadı".to_string();
    }
    let hours = secs / 3600;
    let mins = (secs % 3600) / 60;
    if hours > 0 {
        format!("{} sa {} dk", hours, mins)
    } else if mins > 0 {
        format!("{} dk", mins)
    } else {
        format!("{} sn", secs)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameLaunchKind {
    #[default]
    None,
    Game,
    Library,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameTransitionPhase {
    Idle,
    /// Selected card shrinks slightly, grows to peak with a glowing cyan flash + expanding shockwave ripples,
    /// then all cards & HUD fade out to completely invisible before spawning the game.
    Launching,
    /// Game is actively running: all cards are invisible; only the clean game backdrop and an animated
    /// "Zorla Kapat" button remain on screen.
    Running,
    /// Game exited: cards reappear slightly smaller and smoothly grow back to their normal sizes.
    Returning,
}

fn launch_card_scale_curve(t: f32, is_target: bool) -> f32 {
    if is_target {
        if t < 0.16 {
            let u = (t / 0.16).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - u).powi(2);
            1.0 - 0.10 * eased
        } else if t < 0.46 {
            let u = ((t - 0.16) / 0.30).clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - u).powi(3);
            0.90 + 0.23 * eased
        } else {
            let u = ((t - 0.46) / 0.40).clamp(0.0, 1.0);
            1.13 + 0.02 * u
        }
    } else if t >= 0.42 {
        let u = ((t - 0.42) / 0.42).clamp(0.0, 1.0);
        1.0 - 0.06 * u
    } else {
        1.0
    }
}

fn launch_fade_out_alpha(t: f32) -> f32 {
    if t < 0.48 {
        1.0
    } else {
        let u = ((t - 0.48) / 0.36).clamp(0.0, 1.0);
        1.0 - (u * u * (3.0 - 2.0 * u))
    }
}

fn launch_flash_curve(t: f32) -> f32 {
    if t < 0.30 || t > 0.78 {
        0.0
    } else if t < 0.43 {
        let u = (t - 0.30) / 0.13;
        u * u
    } else {
        let u = (t - 0.43) / 0.35;
        (1.0 - u).powi(2)
    }
}

fn launch_shockwave_rings(t: f32) -> [(f32, f32, f32); 3] {
    let specs = [
        (0.36_f32, 0.48_f32, 78.0_f32, 0.92_f32, 4.2_f32),
        (0.43_f32, 0.44_f32, 62.0_f32, 0.74_f32, 3.2_f32),
        (0.50_f32, 0.38_f32, 46.0_f32, 0.56_f32, 2.4_f32),
    ];
    let mut out = [(0.0, 0.0, 0.0); 3];
    for (idx, (start, dur, max_expand, max_alpha, max_stroke)) in specs.iter().enumerate() {
        if t >= *start && t <= *start + *dur {
            let u = ((t - *start) / *dur).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - u).powi(3);
            let expand = max_expand * ease;
            let alpha = max_alpha * (1.0 - u).powi(2);
            let stroke = (max_stroke * (1.0 - 0.65 * ease)).max(1.0);
            out[idx] = (expand, alpha, stroke);
        }
    }
    out
}

#[derive(Debug, Clone)]
pub struct GameTransitionAnim {
    pub phase: GameTransitionPhase,
    pub timer: f32,
    pub launched_game_idx: Option<usize>,
    pub launched_card_index: usize,
    pub launch_kind: GameLaunchKind,
    pub process_spawned: bool,
}

impl Default for GameTransitionAnim {
    fn default() -> Self {
        Self::new()
    }
}

impl GameTransitionAnim {
    /// Cards finish fading out at 0.84s, leaving ~2.26s of pure game wallpaper before spawning
    /// the emulator process and gliding in the "Zorla Kapat" button.
    pub const SPAWN_TRIGGER_SEC: f32 = 3.10;
    /// Library card launch finishes fading out Home cards at 0.84s and pauses briefly before revealing 2x3 Library.
    pub const LIBRARY_OPEN_TRIGGER_SEC: f32 = 1.18;
    pub const LAUNCH_TOTAL_SEC: f32 = 3.12;
    pub const BUTTON_ENTER_SEC: f32 = 0.44;
    pub const RETURN_TOTAL_SEC: f32 = 0.58;

    pub fn new() -> Self {
        Self {
            phase: GameTransitionPhase::Idle,
            timer: 0.0,
            launched_game_idx: None,
            launched_card_index: crate::app::SYSTEM_CARD_COUNT,
            launch_kind: GameLaunchKind::None,
            process_spawned: false,
        }
    }

    pub fn start_launch(&mut self, game_idx: usize) {
        self.phase = GameTransitionPhase::Launching;
        self.timer = 0.0;
        self.launched_game_idx = Some(game_idx);
        self.launched_card_index = game_idx + crate::app::SYSTEM_CARD_COUNT;
        self.launch_kind = GameLaunchKind::Game;
        self.process_spawned = false;
    }

    pub fn start_library_launch(&mut self, card_idx: usize) {
        self.phase = GameTransitionPhase::Launching;
        self.timer = 0.0;
        self.launched_game_idx = None;
        self.launched_card_index = card_idx;
        self.launch_kind = GameLaunchKind::Library;
        self.process_spawned = false;
    }

    pub fn enter_running(&mut self) {
        self.phase = GameTransitionPhase::Running;
        self.timer = 0.0;
        self.process_spawned = true;
    }

    pub fn start_return(&mut self) {
        self.phase = GameTransitionPhase::Returning;
        self.timer = 0.0;
        self.launched_game_idx = None;
        self.launch_kind = GameLaunchKind::None;
        self.process_spawned = false;
    }

    pub fn reset_idle(&mut self) {
        self.phase = GameTransitionPhase::Idle;
        self.timer = 0.0;
        self.launched_game_idx = None;
        self.launch_kind = GameLaunchKind::None;
        self.process_spawned = false;
    }

    pub fn is_launching(&self) -> bool {
        self.phase == GameTransitionPhase::Launching
    }

    pub fn is_launching_or_running(&self) -> bool {
        matches!(self.phase, GameTransitionPhase::Launching | GameTransitionPhase::Running)
    }

    pub fn should_spawn_now(&self) -> bool {
        self.phase == GameTransitionPhase::Launching
            && self.launch_kind == GameLaunchKind::Game
            && !self.process_spawned
            && self.timer >= Self::SPAWN_TRIGGER_SEC
    }

    pub fn should_open_library_now(&self) -> bool {
        self.phase == GameTransitionPhase::Launching
            && self.launch_kind == GameLaunchKind::Library
            && !self.process_spawned
            && self.timer >= Self::LIBRARY_OPEN_TRIGGER_SEC
    }

    pub fn update(&mut self, dt: f32) {
        match self.phase {
            GameTransitionPhase::Idle => {}
            GameTransitionPhase::Launching => {
                self.timer += dt;
                if self.launch_kind == GameLaunchKind::Game
                    && self.process_spawned
                    && self.timer >= Self::LAUNCH_TOTAL_SEC
                {
                    self.phase = GameTransitionPhase::Running;
                    self.timer = 0.0;
                }
            }
            GameTransitionPhase::Running => {
                self.timer = (self.timer + dt).min(10.0);
            }
            GameTransitionPhase::Returning => {
                self.timer += dt;
                if self.timer >= Self::RETURN_TOTAL_SEC {
                    self.phase = GameTransitionPhase::Idle;
                    self.timer = 0.0;
                }
            }
        }
    }

    /// Per-card scale multiplier applied around each card's own center.
    pub fn card_scale_multiplier(&self, card_idx: usize, selected_index: usize) -> f32 {
        match self.phase {
            GameTransitionPhase::Idle => 1.0,
            GameTransitionPhase::Launching => {
                launch_card_scale_curve(self.timer, card_idx == self.launched_card_index)
            }
            GameTransitionPhase::Running => 0.0,
            GameTransitionPhase::Returning => {
                // Reappear slightly small (0.74x) and smoothly grow back to 1.00x with subtle ripple stagger
                let dist = (card_idx as isize - selected_index as isize).unsigned_abs().min(4) as f32;
                let delay = dist * 0.028;
                let dur = 0.44;
                let u = ((self.timer - delay) / dur).clamp(0.0, 1.0);
                let eased = 1.0 - (1.0 - u).powi(3);
                0.74 + 0.26 * eased
            }
        }
    }

    /// Global opacity of all dashboard cards, top bar, details HUD, and footer.
    pub fn dashboard_alpha(&self) -> f32 {
        match self.phase {
            GameTransitionPhase::Idle => 1.0,
            GameTransitionPhase::Launching => launch_fade_out_alpha(self.timer),
            GameTransitionPhase::Running => 0.0,
            GameTransitionPhase::Returning => {
                let u = (self.timer / 0.36).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }
        }
    }

    /// Peak glow flash intensity (0.0 .. 1.0) on the launched card's blue frame right as growth peaks.
    pub fn launch_flash_intensity(&self) -> f32 {
        if self.phase != GameTransitionPhase::Launching {
            return 0.0;
        }
        launch_flash_curve(self.timer)
    }

    /// Returns up to 3 staggered launch shockwave rings: (expand_px, alpha_0_to_1, stroke_width).
    pub fn launch_shockwaves(&self) -> [(f32, f32, f32); 3] {
        if self.phase != GameTransitionPhase::Launching {
            return [(0.0, 0.0, 0.0); 3];
        }
        launch_shockwave_rings(self.timer)
    }

    /// Entrance progress (0.0 -> 1.0) of the minimalist "Zorla Kapat" button once in Running phase.
    pub fn force_close_button_progress(&self) -> f32 {
        if self.phase != GameTransitionPhase::Running {
            return 0.0;
        }
        let u = (self.timer / Self::BUTTON_ENTER_SEC).clamp(0.0, 1.0);
        1.0 - (1.0 - u).powi(3)
    }
}

/// Launch-style transition played when selecting a game inside the 2x3 Library Grid:
/// selected card pops + emits shockwaves -> all 2x3 cards vanish -> brief pause -> setup modal appears.
#[derive(Debug, Clone, Default)]
pub struct LibraryCardLaunchAnim {
    pub active: bool,
    pub timer: f32,
    pub card_idx: usize,
    pub game_id: String,
    pub revealed: bool,
}

impl LibraryCardLaunchAnim {
    pub const MODAL_OPEN_TRIGGER_SEC: f32 = 1.08;

    pub fn start(&mut self, card_idx: usize, game_id: &str) {
        self.active = true;
        self.timer = 0.0;
        self.card_idx = card_idx;
        self.game_id = game_id.to_string();
        self.revealed = false;
    }

    pub fn reset(&mut self) {
        self.active = false;
        self.timer = 0.0;
        self.revealed = false;
        self.game_id.clear();
    }

    pub fn is_animating(&self) -> bool {
        self.active && !self.revealed
    }

    pub fn should_open_modal_now(&self) -> bool {
        self.active && !self.revealed && self.timer >= Self::MODAL_OPEN_TRIGGER_SEC
    }

    pub fn mark_revealed(&mut self) {
        self.revealed = true;
    }

    pub fn update(&mut self, dt: f32) {
        if self.active && !self.revealed {
            self.timer += dt;
        }
    }

    pub fn grid_alpha(&self) -> f32 {
        if !self.active {
            1.0
        } else if self.revealed {
            0.0
        } else {
            launch_fade_out_alpha(self.timer)
        }
    }

    pub fn card_scale(&self, idx: usize) -> f32 {
        if !self.active {
            1.0
        } else if self.revealed {
            0.0
        } else {
            launch_card_scale_curve(self.timer, idx == self.card_idx)
        }
    }

    pub fn flash_intensity(&self, idx: usize) -> f32 {
        if !self.active || self.revealed || idx != self.card_idx {
            return 0.0;
        }
        launch_flash_curve(self.timer)
    }

    pub fn shockwaves(&self) -> [(f32, f32, f32); 3] {
        if !self.active || self.revealed {
            return [(0.0, 0.0, 0.0); 3];
        }
        launch_shockwave_rings(self.timer)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupIntroPhase {
    /// Pitch-black screen with centered SCREAMANGEL brand reveal
    BrandSplash,
    /// Pitch-black screen with PS4-style open-source, MIT license & Sony/Santa Monica copyright notice
    LegalNotice,
    /// Smooth crossfade from pitch black into our PS4 Royal Blue gradient
    FadeToBlue,
    /// Flowing silk ribbons & PlayStation symbols smoothly emerge over the blue gradient
    WavesReveal,
    /// PS4 Home Screen card entrance (runs on every cold launch, even when logo/legal intro is disabled):
    /// small cards slide right-to-left and proportion themselves, then grow to normal size,
    /// then the selected card focus & blue frame appear.
    CardIntro,
    /// Normal interactive launcher
    Done,
}

#[derive(Debug, Clone)]
pub struct StartupIntroAnim {
    pub phase: StartupIntroPhase,
    pub timer: f32,
    pub full_boot_mode: bool,
    pub bgm_released: bool,
    pub chime_played: bool,
    pub target_bg_synced: bool,
}

impl StartupIntroAnim {
    pub const BRAND_DURATION_SEC: f32 = 2.70;
    pub const LEGAL_DURATION_SEC: f32 = 5.00;
    pub const FADE_TO_BLUE_SEC: f32 = 1.15;
    pub const WAVES_REVEAL_SEC: f32 = 1.05;
    pub const CARD_SLIDE_END_SEC: f32 = 0.64;
    pub const CARD_GROW_END_SEC: f32 = 1.10;
    pub const CARD_INTRO_TOTAL_SEC: f32 = 1.56;

    pub fn new(full_boot_enabled: bool) -> Self {
        if full_boot_enabled {
            Self {
                phase: StartupIntroPhase::BrandSplash,
                timer: 0.0,
                full_boot_mode: true,
                bgm_released: false,
                chime_played: false,
                target_bg_synced: false,
            }
        } else {
            Self {
                phase: StartupIntroPhase::CardIntro,
                timer: 0.0,
                full_boot_mode: false,
                bgm_released: true,
                chime_played: false,
                target_bg_synced: true,
            }
        }
    }

    #[allow(dead_code)]
    pub fn done() -> Self {
        Self {
            phase: StartupIntroPhase::Done,
            timer: 0.0,
            full_boot_mode: false,
            bgm_released: true,
            chime_played: true,
            target_bg_synced: true,
        }
    }

    pub fn is_active(&self) -> bool {
        self.phase != StartupIntroPhase::Done
    }

    pub fn is_fullscreen_boot_stage(&self) -> bool {
        matches!(
            self.phase,
            StartupIntroPhase::BrandSplash
                | StartupIntroPhase::LegalNotice
                | StartupIntroPhase::FadeToBlue
                | StartupIntroPhase::WavesReveal
        )
    }

    /// Allows the user to advance past the BrandSplash or LegalNotice cleanly with Enter/Space/Confirm.
    pub fn skip_notice_stage(&mut self) {
        match self.phase {
            StartupIntroPhase::BrandSplash if self.timer >= 0.45 => {
                self.phase = StartupIntroPhase::LegalNotice;
                self.timer = 0.0;
            }
            StartupIntroPhase::LegalNotice if self.timer >= 0.45 => {
                self.phase = StartupIntroPhase::FadeToBlue;
                self.timer = 0.0;
            }
            _ => {}
        }
    }

    pub fn update(&mut self, dt: f32) {
        if self.phase == StartupIntroPhase::Done {
            return;
        }
        self.timer += dt;
        match self.phase {
            StartupIntroPhase::BrandSplash => {
                if self.timer >= Self::BRAND_DURATION_SEC {
                    self.phase = StartupIntroPhase::LegalNotice;
                    self.timer = 0.0;
                }
            }
            StartupIntroPhase::LegalNotice => {
                if self.timer >= Self::LEGAL_DURATION_SEC {
                    self.phase = StartupIntroPhase::FadeToBlue;
                    self.timer = 0.0;
                }
            }
            StartupIntroPhase::FadeToBlue => {
                if self.timer >= Self::FADE_TO_BLUE_SEC {
                    self.phase = StartupIntroPhase::WavesReveal;
                    self.timer = 0.0;
                }
            }
            StartupIntroPhase::WavesReveal => {
                if self.timer >= Self::WAVES_REVEAL_SEC {
                    self.phase = StartupIntroPhase::CardIntro;
                    self.timer = 0.0;
                }
            }
            StartupIntroPhase::CardIntro => {
                if self.timer >= Self::CARD_INTRO_TOTAL_SEC {
                    self.phase = StartupIntroPhase::Done;
                    self.timer = 0.0;
                }
            }
            StartupIntroPhase::Done => {}
        }
    }

    /// Smooth fade-in/hold/fade-out envelope for BrandSplash and LegalNotice stages.
    pub fn notice_alpha(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::BrandSplash => {
                let fade_in = 0.65_f32;
                let fade_out_start = Self::BRAND_DURATION_SEC - 0.65;
                if self.timer < fade_in {
                    let u = (self.timer / fade_in).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                } else if self.timer > fade_out_start {
                    let u = ((self.timer - fade_out_start) / 0.65).clamp(0.0, 1.0);
                    1.0 - (u * u * (3.0 - 2.0 * u))
                } else {
                    1.0
                }
            }
            StartupIntroPhase::LegalNotice => {
                let fade_in = 0.70_f32;
                let fade_out_start = Self::LEGAL_DURATION_SEC - 0.75;
                if self.timer < fade_in {
                    let u = (self.timer / fade_in).clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                } else if self.timer > fade_out_start {
                    let u = ((self.timer - fade_out_start) / 0.75).clamp(0.0, 1.0);
                    1.0 - (u * u * (3.0 - 2.0 * u))
                } else {
                    1.0
                }
            }
            _ => 0.0,
        }
    }

    /// Smooth black -> PS4 blue gradient alpha during FadeToBlue / WavesReveal.
    pub fn blue_bg_alpha(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::BrandSplash | StartupIntroPhase::LegalNotice => 0.0,
            StartupIntroPhase::FadeToBlue => {
                let u = (self.timer / Self::FADE_TO_BLUE_SEC).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }
            StartupIntroPhase::WavesReveal | StartupIntroPhase::CardIntro | StartupIntroPhase::Done => 1.0,
        }
    }

    /// Smooth wave ribbons & PS symbols alpha during WavesReveal.
    pub fn waves_alpha(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::BrandSplash
            | StartupIntroPhase::LegalNotice
            | StartupIntroPhase::FadeToBlue => 0.0,
            StartupIntroPhase::WavesReveal => {
                let u = (self.timer / Self::WAVES_REVEAL_SEC).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }
            StartupIntroPhase::CardIntro | StartupIntroPhase::Done => 1.0,
        }
    }

    /// Opacity of the carousel cards during CardIntro.
    pub fn card_intro_alpha(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::Done => 1.0,
            StartupIntroPhase::CardIntro => {
                let u = (self.timer / 0.30).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }
            _ => 0.0,
        }
    }

    /// Right-to-left horizontal slide offset (in px) while cards enter small and proportion themselves.
    pub fn card_intro_slide_offset_x(&self, card_idx: usize) -> f32 {
        if self.phase != StartupIntroPhase::CardIntro {
            return 0.0;
        }
        let u = (self.timer / Self::CARD_SLIDE_END_SEC).clamp(0.0, 1.0);
        let remain = (1.0 - u).powi(4); // Quintic-like silky deceleration
        // Base rightward start + subtle per-card spacing expansion so cards proportion themselves as they glide left
        let per_card_spread = (card_idx as f32).min(9.0) * 38.0;
        (340.0 + per_card_spread) * remain
    }

    /// Uniform scale multiplier during CardIntro: starts small (0.62x) while sliding right-to-left,
    /// then smoothly grows to full resting size (1.00x).
    pub fn card_intro_scale_mult(&self) -> f32 {
        if self.phase != StartupIntroPhase::CardIntro {
            return 1.0;
        }
        if self.timer < Self::CARD_SLIDE_END_SEC {
            0.62
        } else {
            let u = ((self.timer - Self::CARD_SLIDE_END_SEC)
                / (Self::CARD_GROW_END_SEC - Self::CARD_SLIDE_END_SEC))
                .clamp(0.0, 1.0);
            let eased = 1.0 - (1.0 - u).powi(3);
            0.62 + 0.38 * eased
        }
    }

    /// Reveal factor (0.0 -> 1.0) for the selected card's focal boost, blue border, cyan ripples,
    /// Start bar, and details HUD — stays 0.0 until ALL cards have finished growing to normal size!
    pub fn card_intro_selection_reveal(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::Done => 1.0,
            StartupIntroPhase::CardIntro => {
                if self.timer <= Self::CARD_GROW_END_SEC {
                    0.0
                } else {
                    let u = ((self.timer - Self::CARD_GROW_END_SEC)
                        / (Self::CARD_INTRO_TOTAL_SEC - Self::CARD_GROW_END_SEC))
                        .clamp(0.0, 1.0);
                    u * u * (3.0 - 2.0 * u)
                }
            }
            _ => 0.0,
        }
    }

    /// Top bar & footer reveal alpha during CardIntro.
    pub fn chrome_alpha(&self) -> f32 {
        match self.phase {
            StartupIntroPhase::Done => 1.0,
            StartupIntroPhase::CardIntro => {
                let u = ((self.timer - 0.78) / 0.40).clamp(0.0, 1.0);
                u * u * (3.0 - 2.0 * u)
            }
            _ => 0.0,
        }
    }
}

pub struct Ps4Dashboard;

impl Ps4Dashboard {
    /// Computes an aspect-preserving ("cover") floating-point UV rectangle with smooth sub-pixel zoom and optional crop panning.
    /// `offset_x` and `offset_y` in `-1.0..=1.0` pan across any excess texture dimension and zoomed viewport.
    pub fn compute_cover_crop_uv(
        tex_size: Vec2,
        screen_size: Vec2,
        zoom: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> Rect {
        let safe_zoom = zoom.clamp(1.0, 4.0);
        let (base_uv_w, base_uv_h) = if tex_size.x > 0.0
            && tex_size.y > 0.0
            && screen_size.x > 0.0
            && screen_size.y > 0.0
        {
            let tex_aspect = tex_size.x / tex_size.y;
            let screen_aspect = screen_size.x / screen_size.y;
            if tex_aspect > screen_aspect {
                (screen_aspect / tex_aspect, 1.0)
            } else {
                (1.0, tex_aspect / screen_aspect)
            }
        } else {
            (1.0, 1.0)
        };

        let uv_w = (base_uv_w / safe_zoom).clamp(0.01, 1.0);
        let uv_h = (base_uv_h / safe_zoom).clamp(0.01, 1.0);
        let max_shift_x = ((1.0 - uv_w) * 0.5).max(0.0);
        let max_shift_y = ((1.0 - uv_h) * 0.5).max(0.0);
        let cx = (0.5 + offset_x.clamp(-1.0, 1.0) * max_shift_x)
            .clamp(uv_w * 0.5, 1.0 - uv_w * 0.5);
        let cy = (0.5 + offset_y.clamp(-1.0, 1.0) * max_shift_y)
            .clamp(uv_h * 0.5, 1.0 - uv_h * 0.5);
        Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(uv_w, uv_h))
    }

    /// Computes a centered aspect-preserving ("cover") floating-point UV rectangle with smooth sub-pixel zoom.
    /// Painting a fixed `screen_rect` mesh with animated UVs bypasses egui's integer-pixel rect rounding,
    /// eliminating the 1px stair-step stutter during slow Ken Burns background breathing animations.
    pub fn compute_cover_zoom_uv(tex_size: Vec2, screen_size: Vec2, zoom: f32) -> Rect {
        Self::compute_cover_crop_uv(tex_size, screen_size, zoom, 0.0, 0.0)
    }

    /// Paints a cropped & zoomed texture over `screen_rect` using GPU sub-pixel UV interpolation.
    pub fn paint_smooth_cropped_background(
        painter: &egui::Painter,
        screen_rect: Rect,
        tex: &egui::TextureHandle,
        zoom: f32,
        offset_x: f32,
        offset_y: f32,
        tint: Color32,
    ) {
        let uv = Self::compute_cover_crop_uv(tex.size_vec2(), screen_rect.size(), zoom, offset_x, offset_y);
        let mut mesh = egui::Mesh::with_texture(tex.id());
        mesh.add_rect_with_uv(screen_rect, uv, tint);
        painter.add(egui::Shape::mesh(mesh));
    }

    /// Paints a texture over `screen_rect` using GPU sub-pixel UV interpolation (zero pixel-snapping jitter).
    pub fn paint_smooth_zoomed_background(
        painter: &egui::Painter,
        screen_rect: Rect,
        tex: &egui::TextureHandle,
        zoom: f32,
        tint: Color32,
    ) {
        Self::paint_smooth_cropped_background(painter, screen_rect, tex, zoom, 0.0, 0.0, tint);
    }

    /// Render dynamic background:
    /// - If on Güncellemeleri Denetle or BIOS & Firmware: 100% Procedural real-time PlayStation 4 dynamic background!
    /// - If on a game: That game's picture FULLY covers the background with ambient PS4 particle overlay!
    /// - Smooth Fade Through Black: Controlled via black_overlay_opacity (cubic ease-in-out dual layer)
    pub fn render_dynamic_background(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        current_game: Option<&GameItem>,
        is_discovery: bool,
        black_overlay_opacity: f32,
        textures: &TextureStore,
        _theme: &Ps4Theme,
        bg_cfg: &crate::config::BackgroundThemeConfig,
    ) {
        let painter = ui.painter_at(screen_rect);

        if let Some(game) = current_game {
            // GAME IS SELECTED: Game photo FULLY covers background!
            let bg_key = format!("{}_bg", game.id);
            if let Some(tex) = textures.get(&bg_key) {
                // Smooth sub-pixel Ken Burns breathing zoom via GPU UV interpolation (1.000 -> 1.045)
                let period = 20.0_f32;
                let phase = (elapsed_sec % period) * (std::f32::consts::TAU / period);
                let breathing_scale = 1.000 + 0.045 * (0.5 - 0.5 * phase.cos());

                Self::paint_smooth_zoomed_background(
                    &painter,
                    screen_rect,
                    tex,
                    breathing_scale,
                    Color32::WHITE,
                );

                // Subtle dynamic PS4 atmospheric overlay over wallpaper
                if bg_cfg.normal_ps_symbols_enabled {
                    Self::draw_floating_ps_particles(&painter, screen_rect, elapsed_sec, 0.40);
                }
            } else {
                Self::render_themed_system_background(
                    ui,
                    screen_rect,
                    elapsed_sec,
                    false,
                    1.0,
                    textures,
                    bg_cfg,
                    "custom_user_bg",
                );
            }
        } else {
            Self::render_themed_system_background(
                ui,
                screen_rect,
                elapsed_sec,
                is_discovery,
                1.0,
                textures,
                bg_cfg,
                "custom_user_bg",
            );
        }

        // SMOOTH FADE THROUGH BLACK OVERLAY LAYER (Dual layer opacity transition - zero flicker)
        if black_overlay_opacity > 0.001 {
            let alpha = (black_overlay_opacity * 255.0).clamp(0.0, 255.0) as u8;
            painter.rect_filled(
                screen_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(0, 0, 0, alpha),
            );
        }
    }

    /// Renders either the Normal System background or the Discovery (Gereksinimler) background
    /// honoring user color presets/custom RGB, optional custom image, wave toggles, and PS symbol toggles.
    /// Used identically by both the full-screen launcher and the live preview pop-up!
    pub fn render_themed_system_background(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        is_discovery: bool,
        alpha_factor: f32,
        textures: &TextureStore,
        bg_cfg: &crate::config::BackgroundThemeConfig,
        custom_bg_key: &str,
    ) {
        let painter = ui.painter_at(screen_rect);
        let alpha_factor = alpha_factor.clamp(0.0, 1.0);
        let (base_rgb, accent_rgb) = bg_cfg.resolved_base_and_accent();

        if is_discovery {
            let waves_on = bg_cfg.discovery_waves_enabled;
            let ps_on = bg_cfg.discovery_ps_symbols_enabled;
            let use_user_img = bg_cfg.apply_image_to_discovery && !bg_cfg.custom_image_path.trim().is_empty();
            if use_user_img {
                if let Some(tex) = textures.get(custom_bg_key) {
                    let period = 24.0_f32;
                    let phase = (elapsed_sec % period) * (std::f32::consts::TAU / period);
                    let crop_zoom = bg_cfg.custom_image_crop_zoom.clamp(1.0, 3.0);
                    let breathing_scale = crop_zoom * (1.000 + 0.020 * (0.5 - 0.5 * phase.cos()));
                    Self::paint_smooth_cropped_background(
                        &painter,
                        screen_rect,
                        tex,
                        breathing_scale,
                        bg_cfg.custom_image_crop_offset_x,
                        bg_cfg.custom_image_crop_offset_y,
                        Color32::WHITE,
                    );
                    painter.rect_filled(
                        screen_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(6, 12, 24, (72.0 * alpha_factor) as u8),
                    );
                    if waves_on {
                        Self::draw_discovery_ribbons(&painter, screen_rect, elapsed_sec, alpha_factor * 0.72);
                    }
                    if ps_on {
                        Self::draw_floating_ps_particles(&painter, screen_rect, elapsed_sec, 0.55 * alpha_factor);
                    }
                    return;
                }
            }
            Self::render_discovery_procedural_background_opts(
                ui,
                screen_rect,
                elapsed_sec,
                alpha_factor,
                waves_on,
                ps_on,
            );
        } else {
            let waves_on = bg_cfg.normal_waves_enabled;
            let ps_on = bg_cfg.normal_ps_symbols_enabled;
            let use_user_img = !bg_cfg.custom_image_path.trim().is_empty();
            if use_user_img {
                if let Some(tex) = textures.get(custom_bg_key) {
                    let period = 24.0_f32;
                    let phase = (elapsed_sec % period) * (std::f32::consts::TAU / period);
                    let crop_zoom = bg_cfg.custom_image_crop_zoom.clamp(1.0, 3.0);
                    let breathing_scale = crop_zoom * (1.000 + 0.020 * (0.5 - 0.5 * phase.cos()));
                    Self::paint_smooth_cropped_background(
                        &painter,
                        screen_rect,
                        tex,
                        breathing_scale,
                        bg_cfg.custom_image_crop_offset_x,
                        bg_cfg.custom_image_crop_offset_y,
                        Color32::WHITE,
                    );
                    painter.rect_filled(
                        screen_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(6, 10, 20, (56.0 * alpha_factor) as u8),
                    );
                    if waves_on {
                        Self::draw_ps4_ribbons(
                            &painter,
                            screen_rect,
                            elapsed_sec,
                            alpha_factor * 0.65,
                            base_rgb,
                            accent_rgb,
                        );
                    }
                    if ps_on {
                        Self::draw_floating_ps_particles(&painter, screen_rect, elapsed_sec, 0.55 * alpha_factor);
                    }
                    return;
                }
            }
            Self::render_ps4_procedural_background_themed(
                ui,
                screen_rect,
                elapsed_sec,
                alpha_factor,
                if waves_on { alpha_factor } else { 0.0 },
                if ps_on { alpha_factor } else { 0.0 },
                base_rgb,
                accent_rgb,
            );
        }
    }

    fn draw_discovery_ribbons(
        painter: &egui::Painter,
        screen_rect: Rect,
        elapsed_sec: f32,
        alpha_factor: f32,
    ) {
        Self::draw_flowing_ribbon(
            painter,
            screen_rect,
            elapsed_sec,
            alpha_factor,
            0.46,
            45.0,
            3.5,
            0.45,
            24.0,
            6.5,
            -0.35,
            75.0,
            Color32::from_rgba_unmultiplied(0, 215, 255, (90.0 * alpha_factor) as u8),
            Color32::from_rgba_unmultiplied(10, 30, 80, (12.0 * alpha_factor) as u8),
            Color32::from_rgba_unmultiplied(140, 240, 255, (160.0 * alpha_factor) as u8),
            2.0,
        );
        Self::draw_flowing_ribbon(
            painter,
            screen_rect,
            elapsed_sec + 2.5,
            alpha_factor,
            0.62,
            40.0,
            2.8,
            -0.32,
            20.0,
            5.8,
            0.28,
            90.0,
            Color32::from_rgba_unmultiplied(255, 180, 30, (80.0 * alpha_factor) as u8),
            Color32::from_rgba_unmultiplied(80, 40, 5, (10.0 * alpha_factor) as u8),
            Color32::from_rgba_unmultiplied(255, 220, 120, (150.0 * alpha_factor) as u8),
            1.8,
        );
    }

    /// Render 100% Procedural PlayStation Discovery Dynamic Background (Warm Amber + Electric Cyan Accent)
    pub fn render_discovery_procedural_background(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        alpha_factor: f32,
    ) {
        Self::render_discovery_procedural_background_opts(ui, screen_rect, elapsed_sec, alpha_factor, true, true);
    }

    pub fn render_discovery_procedural_background_opts(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        alpha_factor: f32,
        show_waves: bool,
        show_ps_symbols: bool,
    ) {
        let painter = ui.painter_at(screen_rect);
        let alpha_factor = alpha_factor.clamp(0.0, 1.0);

        // Deep obsidian navy to warm amber/cyan radial gradient
        let top_color = Color32::from_rgba_unmultiplied(10, 16, 32, (255.0 * alpha_factor) as u8);
        let mid_color = Color32::from_rgba_unmultiplied(14, 28, 56, (255.0 * alpha_factor) as u8);
        let bottom_color = Color32::from_rgba_unmultiplied(6, 10, 20, (255.0 * alpha_factor) as u8);

        painter.rect_filled(screen_rect, CornerRadius::ZERO, top_color);

        let center_x = screen_rect.width() * 0.42;
        let center_y = screen_rect.height() * 0.50;
        let max_r = screen_rect.width().max(screen_rect.height()) * 0.70;
        let rings = 12;

        for r_idx in (0..rings).rev() {
            let frac = r_idx as f32 / rings as f32;
            let current_r = max_r * frac;
            let col = if frac < 0.35 {
                let t = frac / 0.35;
                Self::lerp_color(mid_color, Color32::from_rgb(18, 50, 95), t)
            } else {
                let t = (frac - 0.35) / 0.65;
                Self::lerp_color(Color32::from_rgb(18, 50, 95), bottom_color, t)
            };
            painter.circle_filled(Pos2::new(screen_rect.min.x + center_x, screen_rect.min.y + center_y), current_r, col);
        }

        if show_waves {
            Self::draw_discovery_ribbons(&painter, screen_rect, elapsed_sec, alpha_factor);
        }
        if show_ps_symbols {
            Self::draw_floating_ps_particles(&painter, screen_rect, elapsed_sec, 0.55 * alpha_factor);
        }
    }

    fn draw_ps4_ribbons(
        painter: &egui::Painter,
        screen_rect: Rect,
        t: f32,
        waves_alpha: f32,
        base_rgb: [u8; 3],
        accent_rgb: [u8; 3],
    ) {
        if waves_alpha <= 0.002 {
            return;
        }
        let accent = Color32::from_rgb(accent_rgb[0], accent_rgb[1], accent_rgb[2]);
        let base = Color32::from_rgb(base_rgb[0], base_rgb[1], base_rgb[2]);
        let deep_bot = Self::lerp_color(base, Color32::BLACK, 0.68);
        let mid_col = Self::lerp_color(base, accent, 0.55);
        let bright_edge = Self::lerp_color(accent, Color32::WHITE, 0.55);

        Self::draw_flowing_ribbon(
            painter,
            screen_rect,
            t,
            waves_alpha,
            0.58,
            38.0,
            2.4,
            0.28,
            22.0,
            5.2,
            0.22,
            120.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (46.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(deep_bot.r(), deep_bot.g(), deep_bot.b(), (6.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(mid_col.r(), mid_col.g(), mid_col.b(), (65.0 * waves_alpha) as u8),
            1.4,
        );

        Self::draw_flowing_ribbon(
            painter,
            screen_rect,
            t,
            waves_alpha,
            0.36,
            42.0,
            3.2,
            -0.42,
            25.0,
            6.5,
            0.50,
            80.0,
            Color32::from_rgba_unmultiplied(mid_col.r(), mid_col.g(), mid_col.b(), (75.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(deep_bot.r(), deep_bot.g(), deep_bot.b(), (10.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(bright_edge.r(), bright_edge.g(), bright_edge.b(), (125.0 * waves_alpha) as u8),
            1.8,
        );

        Self::draw_flowing_ribbon(
            painter,
            screen_rect,
            t,
            waves_alpha,
            0.46,
            48.0,
            3.8,
            0.52,
            28.0,
            7.2,
            -0.38,
            65.0,
            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), (100.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(base.r(), base.g(), base.b(), (18.0 * waves_alpha) as u8),
            Color32::from_rgba_unmultiplied(bright_edge.r(), bright_edge.g(), bright_edge.b(), (175.0 * waves_alpha) as u8),
            2.2,
        );
    }

    /// Render 100% Procedural PlayStation 4 Dynamic Background:
    /// - Dynamic breathing mesh gradient
    /// - Multi-layered harmonic undulating silk ribbons
    /// - Floating PlayStation symbols (✕, ○, △, □) and glowing ambient particles
    pub fn render_ps4_procedural_background(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        alpha_factor: f32,
    ) {
        Self::render_ps4_procedural_background_themed(
            ui,
            screen_rect,
            elapsed_sec,
            alpha_factor,
            alpha_factor,
            alpha_factor,
            [10, 48, 130],
            [0, 220, 255],
        );
    }

    /// Layered PS4 background renderer supporting independent blue-gradient fade and waves/symbols fade
    /// for the PlayStation cold-boot startup sequence.
    pub fn render_ps4_procedural_background_layered(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        bg_alpha: f32,
        waves_alpha: f32,
    ) {
        Self::render_ps4_procedural_background_themed(
            ui,
            screen_rect,
            elapsed_sec,
            bg_alpha,
            waves_alpha,
            waves_alpha,
            [10, 48, 130],
            [0, 220, 255],
        );
    }

    pub fn render_ps4_procedural_background_themed(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        bg_alpha: f32,
        waves_alpha: f32,
        ps_symbols_alpha: f32,
        base_rgb: [u8; 3],
        accent_rgb: [u8; 3],
    ) {
        let painter = ui.painter_at(screen_rect);
        let bg_alpha = bg_alpha.clamp(0.0, 1.0);
        let waves_alpha = waves_alpha.clamp(0.0, 1.0);
        let ps_symbols_alpha = ps_symbols_alpha.clamp(0.0, 1.0);

        if bg_alpha < 0.999 {
            painter.rect_filled(screen_rect, CornerRadius::ZERO, Color32::BLACK);
        }

        if bg_alpha <= 0.002 {
            return;
        }

        let w = screen_rect.width();
        let h = screen_rect.height();
        let t = elapsed_sec;

        // 1. Dynamic Breathing Theme Mesh Gradient
        let nx = 20;
        let ny = 12;
        let mut mesh = egui::Mesh::default();
        mesh.reserve_vertices((nx + 1) * (ny + 1));
        mesh.reserve_triangles(nx * ny * 2);

        let cx = screen_rect.min.x + w * (0.42 + 0.08 * (t * 0.28).sin());
        let cy = screen_rect.min.y + h * (0.35 + 0.05 * (t * 0.22).cos());

        let dark_r = (base_rgb[0] as f32 * 0.16).clamp(1.0, 255.0);
        let dark_g = (base_rgb[1] as f32 * 0.16).clamp(2.0, 255.0);
        let dark_b = (base_rgb[2] as f32 * 0.18).clamp(4.0, 255.0);
        let peak_r = (base_rgb[0] as f32 * 1.45).clamp(18.0, 245.0);
        let peak_g = (base_rgb[1] as f32 * 1.45).clamp(18.0, 245.0);
        let peak_b = (base_rgb[2] as f32 * 1.45).clamp(26.0, 245.0);

        for j in 0..=ny {
            let y_pct = j as f32 / ny as f32;
            let y = screen_rect.min.y + y_pct * h;
            for i in 0..=nx {
                let x_pct = i as f32 / nx as f32;
                let x = screen_rect.min.x + x_pct * w;

                let dx = (x - cx) / w;
                let dy = (y - cy) / h;
                let dist = (dx * dx * 1.4 + dy * dy * 2.4).sqrt();
                let intensity = (1.0 - dist * 1.12).clamp(0.0, 1.0);
                let intensity_sq = intensity * intensity;

                let r = (dark_r + intensity_sq * (peak_r - dark_r)).clamp(0.0, 255.0) as u8;
                let g = (dark_g + intensity_sq * (peak_g - dark_g)).clamp(0.0, 255.0) as u8;
                let b = (dark_b + intensity_sq * (peak_b - dark_b)).clamp(0.0, 255.0) as u8;
                let a = (255.0 * bg_alpha).clamp(0.0, 255.0) as u8;

                mesh.colored_vertex(Pos2::new(x, y), Color32::from_rgba_unmultiplied(r, g, b, a));
            }
        }

        for j in 0..ny {
            for i in 0..nx {
                let i0 = (j * (nx + 1) + i) as u32;
                let i1 = i0 + 1;
                let i2 = ((j + 1) * (nx + 1) + i) as u32;
                let i3 = i2 + 1;

                mesh.add_triangle(i0, i1, i2);
                mesh.add_triangle(i1, i3, i2);
            }
        }
        painter.add(mesh);

        // 2-4. Harmonic silk ribbons
        Self::draw_ps4_ribbons(&painter, screen_rect, t, waves_alpha, base_rgb, accent_rgb);

        // 5. Floating PlayStation Geometric Shapes & Ambient Bokeh Orbs
        if ps_symbols_alpha > 0.002 {
            Self::draw_floating_ps_particles(&painter, screen_rect, t, ps_symbols_alpha);
        }
    }

    /// Renders Stages 1–4 of the optional PS4-style cold-boot sequence:
    /// BrandSplash (SCREAMANGEL) -> LegalNotice (MIT & Sony/Santa Monica) -> FadeToBlue -> WavesReveal.
    pub fn render_startup_boot_stage(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        elapsed_sec: f32,
        intro: &StartupIntroAnim,
        bg_cfg: &crate::config::BackgroundThemeConfig,
    ) {
        let painter = ui.painter_at(screen_rect);

        match intro.phase {
            StartupIntroPhase::BrandSplash => {
                painter.rect_filled(screen_rect, CornerRadius::ZERO, Color32::BLACK);
                let alpha = intro.notice_alpha();
                if alpha <= 0.005 {
                    return;
                }

                let progress = (intro.timer / StartupIntroAnim::BRAND_DURATION_SEC).clamp(0.0, 1.0);
                let scale = 0.94 + 0.07 * progress;
                let center = screen_rect.center();

                // Soft subtle cyan-blue backglow behind the brand wordmark
                let halo_a = (28.0 * alpha).clamp(0.0, 255.0) as u8;
                painter.circle_filled(
                    Pos2::new(center.x, center.y - 6.0),
                    (screen_rect.width() * 0.16).clamp(150.0, 260.0),
                    Color32::from_rgba_unmultiplied(0, 165, 255, halo_a),
                );

                // Outer luminous cyan shadow behind SCREAMANGEL
                let glow_a = (115.0 * alpha).clamp(0.0, 255.0) as u8;
                painter.text(
                    Pos2::new(center.x, center.y - 14.0),
                    egui::Align2::CENTER_CENTER,
                    "S C R E A M A N G E L",
                    egui::FontId::new(46.0 * scale, egui::FontFamily::Name("GodOfWar".into())),
                    Color32::from_rgba_unmultiplied(0, 215, 255, glow_a),
                );

                // Crisp main white wordmark
                let text_a = (255.0 * alpha).clamp(0.0, 255.0) as u8;
                painter.text(
                    Pos2::new(center.x, center.y - 16.0),
                    egui::Align2::CENTER_CENTER,
                    "S C R E A M A N G E L",
                    egui::FontId::new(45.5 * scale, egui::FontFamily::Name("GodOfWar".into())),
                    Color32::from_rgba_unmultiplied(245, 250, 255, text_a),
                );

                // Expanding minimalist hairline rule
                let line_eased = 1.0 - (1.0 - (intro.timer / 0.95).clamp(0.0, 1.0)).powi(3);
                let half_line = 145.0 * line_eased;
                let line_a = (145.0 * alpha).clamp(0.0, 255.0) as u8;
                painter.line_segment(
                    [
                        Pos2::new(center.x - half_line, center.y + 24.0),
                        Pos2::new(center.x + half_line, center.y + 24.0),
                    ],
                    Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 220, 255, line_a)),
                );

                let sub_a = (180.0 * alpha).clamp(0.0, 255.0) as u8;
                painter.text(
                    Pos2::new(center.x, center.y + 46.0),
                    egui::Align2::CENTER_CENTER,
                    "github.com/ScreamAngel",
                    egui::FontId::proportional(13.5),
                    Color32::from_rgba_unmultiplied(175, 195, 220, sub_a),
                );
            }
            StartupIntroPhase::LegalNotice => {
                painter.rect_filled(screen_rect, CornerRadius::ZERO, Color32::BLACK);
                let alpha = intro.notice_alpha();
                if alpha <= 0.005 {
                    return;
                }

                let box_w = (screen_rect.width() * 0.62).clamp(520.0, 780.0);
                let box_h = 370.0;
                let box_rect = Rect::from_center_size(screen_rect.center(), Vec2::new(box_w, box_h));

                ui.scope_builder(egui::UiBuilder::new().max_rect(box_rect), |ui| {
                    ui.multiply_opacity(alpha);
                    ui.vertical_centered(|ui| {
                        ui.add_space(10.0);
                        ui.label(
                            egui::RichText::new("BİLGİLENDİRME VE LİSANS")
                                .font(egui::FontId::proportional(17.0))
                                .color(Color32::from_rgb(0, 220, 255))
                                .strong(),
                        );
                        ui.add_space(12.0);
                        let sep_rect = ui.allocate_exact_size(Vec2::new(box_w * 0.72, 1.0), egui::Sense::hover()).0;
                        ui.painter().line_segment(
                            [sep_rect.left_center(), sep_rect.right_center()],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 45)),
                        );
                        ui.add_space(22.0);

                        ui.label(
                            egui::RichText::new(
                                "Bu proje tamamen açık kaynaklıdır ve hiçbir ticari kazanç amacı gütmemektedir. \
                                 Bu kaynak kodu üzerinden veya benzer yapıda kendi projesini geliştiren geliştiricilerin, \
                                 çalışmalarında geliştirici kullanıcı adını (ScreamAngel) belirtmeleri rica olunur.",
                            )
                            .font(egui::FontId::proportional(14.5))
                            .color(Color32::from_rgb(232, 238, 248)),
                        );

                        ui.add_space(18.0);

                        ui.label(
                            egui::RichText::new("Bu yazılım MIT Lisansı ile korunmakta ve dağıtılmaktadır.")
                                .font(egui::FontId::proportional(14.5))
                                .color(Color32::from_rgb(210, 228, 248))
                                .strong(),
                        );

                        ui.add_space(18.0);

                        ui.label(
                            egui::RichText::new(
                                "Uygulama içerisinde yer alan tüm oyun adları, kapak görselleri, arkaplan fotoğrafları, \
                                 oyun dosyaları ve oyun içi müziklerin tüm telif ve fikri mülkiyet hakları \
                                 Sony Interactive Entertainment ve Santa Monica Studio'ya aittir.",
                            )
                            .font(egui::FontId::proportional(13.5))
                            .color(Color32::from_rgb(175, 188, 208)),
                        );

                        ui.add_space(26.0);
                        let bot_sep = ui.allocate_exact_size(Vec2::new(box_w * 0.45, 1.0), egui::Sense::hover()).0;
                        ui.painter().line_segment(
                            [bot_sep.left_center(), bot_sep.right_center()],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)),
                        );
                        ui.add_space(14.0);
                        ui.label(
                            egui::RichText::new("Launcher Ayarlarından tek tuşla kapatılabilir  •  Geçmek için Enter / ✕")
                                .font(egui::FontId::proportional(11.5))
                                .color(Color32::from_rgb(120, 136, 160)),
                        );
                    });
                });
            }
            StartupIntroPhase::FadeToBlue | StartupIntroPhase::WavesReveal => {
                let (base_rgb, accent_rgb) = bg_cfg.resolved_base_and_accent();
                let w_alpha = if bg_cfg.normal_waves_enabled { intro.waves_alpha() } else { 0.0 };
                let ps_alpha = if bg_cfg.normal_ps_symbols_enabled { intro.waves_alpha() } else { 0.0 };
                Self::render_ps4_procedural_background_themed(
                    ui,
                    screen_rect,
                    elapsed_sec,
                    intro.blue_bg_alpha(),
                    w_alpha,
                    ps_alpha,
                    base_rgb,
                    accent_rgb,
                );
            }
            StartupIntroPhase::CardIntro | StartupIntroPhase::Done => {}
        }
    }

    fn draw_flowing_ribbon(
        painter: &egui::Painter,
        screen_rect: Rect,
        t: f32,
        _alpha_factor: f32,
        y_center_pct: f32,
        wave_amp1: f32,
        freq1: f32,
        speed1: f32,
        wave_amp2: f32,
        freq2: f32,
        speed2: f32,
        base_thickness: f32,
        color_top: Color32,
        color_bot: Color32,
        edge_glow_col: Color32,
        edge_width: f32,
    ) {
        let w = screen_rect.width();
        let h = screen_rect.height();
        let segments = 70;
        let mut mesh = egui::Mesh::default();
        mesh.reserve_vertices((segments + 1) * 2);
        mesh.reserve_triangles(segments * 2);

        let mut top_points = Vec::with_capacity(segments + 1);

        for k in 0..=segments {
            let x = screen_rect.min.x - 20.0 + k as f32 * ((w + 40.0) / segments as f32);
            let nx = (x - screen_rect.min.x) / w;

            let yc = screen_rect.min.y + h * y_center_pct
                + wave_amp1 * (nx * freq1 + t * speed1).sin()
                + wave_amp2 * (nx * freq2 + t * speed2).cos();

            let th = base_thickness + (base_thickness * 0.35) * (nx * 3.6 + t * 0.32).sin();
            let p_top = Pos2::new(x, yc - th * 0.45);
            let p_bot = Pos2::new(x, yc + th * 0.55);

            top_points.push(p_top);

            mesh.colored_vertex(p_top, color_top);
            mesh.colored_vertex(p_bot, color_bot);
        }

        for k in 0..segments {
            let i0 = (k * 2) as u32;
            let i1 = i0 + 1;
            let i2 = i0 + 2;
            let i3 = i0 + 3;

            mesh.add_triangle(i0, i1, i2);
            mesh.add_triangle(i1, i3, i2);
        }
        painter.add(mesh);

        // Glowing top edge line
        let outer_glow = Color32::from_rgba_unmultiplied(
            edge_glow_col.r(),
            edge_glow_col.g(),
            edge_glow_col.b(),
            (edge_glow_col.a() as f32 * 0.35) as u8,
        );

        for w_idx in 0..top_points.len().saturating_sub(1) {
            let p1 = top_points[w_idx];
            let p2 = top_points[w_idx + 1];
            painter.line_segment([p1, p2], Stroke::new(edge_width * 2.6, outer_glow));
            painter.line_segment([p1, p2], Stroke::new(edge_width, edge_glow_col));
        }
    }

    fn draw_floating_ps_particles(
        painter: &egui::Painter,
        screen_rect: Rect,
        t: f32,
        alpha_factor: f32,
    ) {
        let w = screen_rect.width();
        let h = screen_rect.height();
        let total_particles = 36;

        for i in 0..total_particles {
            let x_pct = ((i * 47 + 19) % 100) as f32 / 100.0;
            let speed_y = 16.0 + ((i * 17) % 20) as f32;
            let sway_amp = 12.0 + ((i * 29) % 15) as f32;
            let sway_freq = 0.35 + ((i * 7) % 9) as f32 * 0.08;
            let size = 4.5 + ((i * 11) % 6) as f32;
            let shape_type = i % 5;

            let y_range = h + 80.0;
            let y = screen_rect.max.y + 40.0 - ((t * speed_y + (i as f32 * 36.0)) % y_range);
            let x = screen_rect.min.x + x_pct * w + (t * sway_freq + i as f32 * 1.5).sin() * sway_amp;
            let center = Pos2::new(x, y);

            let edge_fade = ((y - screen_rect.min.y) / 90.0)
                .min(1.0)
                .min((screen_rect.max.y - y) / 90.0)
                .max(0.0);
            let alpha = (edge_fade * 165.0 * alpha_factor) as u8;
            if alpha < 5 {
                continue;
            }

            let theta = t * 0.35 + i as f32 * 0.8;
            let cos_t = theta.cos();
            let sin_t = theta.sin();

            match shape_type {
                0 => {
                    // PlayStation Cross (✕)
                    let d = size * 0.75;
                    let p1 = center + Vec2::new(-d * cos_t + d * sin_t, -d * sin_t - d * cos_t);
                    let p2 = center + Vec2::new(d * cos_t - d * sin_t, d * sin_t + d * cos_t);
                    let p3 = center + Vec2::new(-d * cos_t - d * sin_t, -d * sin_t + d * cos_t);
                    let p4 = center + Vec2::new(d * cos_t + d * sin_t, d * sin_t - d * cos_t);
                    let stroke = Stroke::new(1.2, Color32::from_rgba_unmultiplied(160, 235, 255, alpha));
                    painter.line_segment([p1, p2], stroke);
                    painter.line_segment([p3, p4], stroke);
                }
                1 => {
                    // PlayStation Circle (○)
                    painter.circle_stroke(
                        center,
                        size,
                        Stroke::new(1.2, Color32::from_rgba_unmultiplied(180, 240, 255, alpha)),
                    );
                }
                2 => {
                    // PlayStation Triangle (△)
                    let stroke = Stroke::new(1.2, Color32::from_rgba_unmultiplied(100, 245, 205, alpha));
                    let mut pts = [Pos2::ZERO; 3];
                    for k in 0..3 {
                        let ang = theta + k as f32 * (std::f32::consts::TAU / 3.0);
                        pts[k] = center + Vec2::new(ang.cos() * size, ang.sin() * size);
                    }
                    painter.line_segment([pts[0], pts[1]], stroke);
                    painter.line_segment([pts[1], pts[2]], stroke);
                    painter.line_segment([pts[2], pts[0]], stroke);
                }
                3 => {
                    // PlayStation Square (□)
                    let stroke = Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 170, 220, alpha));
                    let d = size * 0.72;
                    let corners = [
                        center + Vec2::new(-d * cos_t + d * sin_t, -d * sin_t - d * cos_t),
                        center + Vec2::new(d * cos_t + d * sin_t, d * sin_t - d * cos_t),
                        center + Vec2::new(d * cos_t - d * sin_t, d * sin_t + d * cos_t),
                        center + Vec2::new(-d * cos_t - d * sin_t, -d * sin_t + d * cos_t),
                    ];
                    painter.line_segment([corners[0], corners[1]], stroke);
                    painter.line_segment([corners[1], corners[2]], stroke);
                    painter.line_segment([corners[2], corners[3]], stroke);
                    painter.line_segment([corners[3], corners[0]], stroke);
                }
                _ => {
                    // Soft Glowing Bokeh Orb
                    let halo_col = Color32::from_rgba_unmultiplied(0, 190, 255, (alpha as f32 * 0.25) as u8);
                    painter.circle_filled(center, size * 2.2, halo_col);
                    painter.circle_filled(center, size * 0.9, Color32::from_rgba_unmultiplied(225, 248, 255, alpha));
                }
            }
        }
    }

    /// Render Exact PS4 Top Function Bar (Responsive across 1024px+ windowed & Fullscreen)
    pub fn render_ps4_top_bar(
        ui: &mut egui::Ui,
        top_rect: Rect,
        config: &LauncherConfig,
        audio: &mut AudioEngine,
        textures: &TextureStore,
        theme: &Ps4Theme,
        top_hub_open: &mut bool,
        open_bios_firmware: &mut bool,
        request_exit: &mut bool,
        cycle_sort: &mut bool,
        trophy_count: usize,
    ) {
        let compact = top_rect.width() < 1260.0;
        let very_compact = top_rect.width() < 1080.0;
        let pad_x = if compact { 14.0 } else { 32.0 };
        let gap = if compact { 6.0 } else { 12.0 };

        ui.scope_builder(egui::UiBuilder::new().max_rect(top_rect), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(top_rect));
            ui.add_space(10.0);
            ui.horizontal_centered(|ui| {
                ui.add_space(pad_x);

                // Collection Header in Spartan Font (No PS logo)
                let title_text = if very_compact {
                    "GOW COLLECTION v0.6"
                } else {
                    "GOD OF WAR COLLECTION  v0.6"
                };
                ui.label(
                    egui::RichText::new(title_text)
                        .font(egui::FontId::new(if compact { 14.0 } else { 16.0 }, egui::FontFamily::Name("GodOfWar".into())))
                        .color(theme.gold),
                );

                // Right-aligned responsive utility strip (never overflows screen!)
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(pad_x);

                    // Power Exit (respects Exit Confirmation setting)
                    if ui.button(egui::RichText::new("✕ Çıkış").font(egui::FontId::proportional(12.0)).color(theme.crimson)).clicked() {
                        audio.play_back();
                        *request_exit = true;
                    }

                    ui.add_space(gap);

                    // Music Toggle
                    let bgm_label = if audio.music_enabled {
                        if compact { "🔊" } else { "🔊 Müzik" }
                    } else {
                        if compact { "🔇" } else { "🔇 Sessiz" }
                    };
                    if ui.button(egui::RichText::new(bgm_label).font(egui::FontId::proportional(12.0))).on_hover_text("Müziği Aç / Kapat").clicked() {
                        audio.toggle_music();
                    }

                    if !very_compact {
                        ui.add_space(gap);
                        let now = chrono::Local::now();
                        let time_str = now.format("%I:%M %p").to_string();
                        ui.label(
                            egui::RichText::new(&time_str)
                                .font(egui::FontId::proportional(13.0))
                                .color(theme.white),
                        );
                    }

                    ui.add_space(gap);

                    // Global Trophy Icon & Real-time Count
                    ui.label(
                        egui::RichText::new(format!("★{}", trophy_count))
                            .font(egui::FontId::proportional(12.5))
                            .color(theme.gold),
                    );
                    ui.label(
                        egui::RichText::new("🏆")
                            .font(egui::FontId::proportional(14.0))
                            .color(theme.gold),
                    );

                    ui.add_space(gap);

                    // Profile Name & Avatar (Clickable -> opens Top Hub)
                    if !compact {
                        let name_label = ui.add(
                            egui::Label::new(
                                egui::RichText::new(&config.user_profile_name)
                                    .font(egui::FontId::proportional(13.0))
                                    .color(theme.white),
                            )
                            .sense(egui::Sense::click()),
                        );
                        if name_label.clicked() {
                            audio.play_confirm();
                            *top_hub_open = true;
                        }
                        ui.add_space(6.0);
                    }

                    if let Some(avatar_tex) = textures.get("kratos_avatar") {
                        let (avatar_rect, avatar_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::click());
                        egui::Image::new(avatar_tex)
                            .corner_radius(CornerRadius::same(4))
                            .paint_at(ui, avatar_rect);
                        if avatar_resp.clicked() {
                            audio.play_confirm();
                            *top_hub_open = true;
                        }
                    }

                    ui.add_space(gap);

                    // Top Hub quick button
                    let hub_btn = egui::Button::new(
                        egui::RichText::new(if compact { "↑ Profil" } else { " ↑ Profil & Ayarlar " })
                            .font(egui::FontId::proportional(12.0))
                            .color(theme.ps_cyan),
                    )
                    .fill(Color32::from_rgba_unmultiplied(20, 25, 40, 180))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add(hub_btn).clicked() {
                        audio.play_confirm();
                        *top_hub_open = !*top_hub_open;
                    }

                    ui.add_space(gap * 0.7);

                    // Firmware & BIOS quick button
                    let fw_btn = egui::Button::new(
                        egui::RichText::new(if compact { "⚡ BIOS" } else { " ⚡ Firmware & BIOS " })
                            .font(egui::FontId::proportional(12.0))
                            .color(Color32::from_rgb(0, 240, 180)),
                    )
                    .fill(Color32::from_rgba_unmultiplied(16, 36, 38, 190))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 240, 180, 100)))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add(fw_btn).clicked() {
                        audio.play_confirm();
                        *open_bios_firmware = true;
                    }

                    ui.add_space(gap * 0.7);

                    // Sort Mode Cycle Button right in top bar for instant visibility
                    let sort_btn = egui::Button::new(
                        egui::RichText::new(if compact {
                            format!("🔀 {}", config.game_sort_mode.label())
                        } else {
                            format!(" 🔀 Sırala: {} ", config.game_sort_mode.label())
                        })
                        .font(egui::FontId::proportional(12.0))
                        .color(theme.gold),
                    )
                    .fill(Color32::from_rgba_unmultiplied(30, 24, 14, 190))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(245, 195, 75, 105)))
                    .corner_radius(CornerRadius::same(5));
                    if ui.add(sort_btn).on_hover_text("Oyun sıralamasını değiştir (Çıkış Yılı / Hikaye Yolu / Son Oynanan)").clicked() {
                        audio.play_nav();
                        *cycle_sort = true;
                    }
                });
            });
        });
    }

    /// Paints expanding full-opacity cyan shockwave ripples emitted at the peak of a card launch pop.
    pub fn paint_shockwave_rings(
        painter: &egui::Painter,
        card_rect: Rect,
        waves: [(f32, f32, f32); 3],
    ) {
        for (idx, (expand, alpha, stroke_w)) in waves.iter().enumerate() {
            if *alpha <= 0.01 {
                continue;
            }
            let wave_rect = card_rect.expand(*expand);
            let corner_r = (16.0 + expand * 0.42).round().min(48.0) as u8;
            let a = (*alpha * 255.0).clamp(0.0, 255.0) as u8;
            let color = if idx == 0 {
                Color32::from_rgba_unmultiplied(190, 248, 255, a)
            } else {
                Color32::from_rgba_unmultiplied(0, 225, 255, a)
            };
            painter.rect_stroke(
                wave_rect,
                CornerRadius::same(corner_r),
                Stroke::new(*stroke_w, color),
                StrokeKind::Outside,
            );
        }
    }

    pub fn paint_launch_shockwaves(
        painter: &egui::Painter,
        card_rect: Rect,
        transition: &GameTransitionAnim,
    ) {
        Self::paint_shockwave_rings(painter, card_rect, transition.launch_shockwaves());
    }

    /// Minimalist running-game view: clean game artwork backdrop + ONLY the animated "Zorla Kapat" button.
    /// Returns `(clicked_force_close, is_hovered)`.
    pub fn render_running_game_overlay(
        ui: &mut egui::Ui,
        screen_rect: Rect,
        bg_tex: Option<&egui::TextureHandle>,
        elapsed_sec: f32,
        transition: &GameTransitionAnim,
    ) -> (bool, bool) {
        let painter = ui.painter_at(screen_rect);

        if let Some(tex) = bg_tex {
            Self::paint_smooth_zoomed_background(
                &painter,
                screen_rect,
                tex,
                1.025,
                Color32::WHITE,
            );
        } else {
            Self::render_ps4_procedural_background(ui, screen_rect, elapsed_sec, 1.0);
        }

        // Subtle dark atmospheric tint so the Force Close button pops cleanly
        painter.rect_filled(
            screen_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(6, 10, 18, 125),
        );

        let p = transition.force_close_button_progress();
        if p <= 0.005 {
            return (false, false);
        }

        let scale = 0.84 + 0.16 * p;
        let offset_y = 34.0 * (1.0 - p);
        let btn_size = Vec2::new(236.0 * scale, 52.0 * scale);
        let btn_center = Pos2::new(screen_rect.center().x, screen_rect.center().y + offset_y);
        let btn_rect = Rect::from_center_size(btn_center, btn_size);

        let response = ui.allocate_rect(btn_rect, egui::Sense::click());
        let hovered = response.hovered();
        let active_rect = if hovered {
            Rect::from_center_size(Pos2::new(btn_center.x, btn_center.y - 1.5), btn_size * 1.03)
        } else {
            btn_rect
        };
        let corner_r = (active_rect.height() * 0.5).round().min(32.0) as u8;

        // Soft crimson glow halo
        let glow_alpha = ((if hovered { 95.0 } else { 48.0 }) * p).clamp(0.0, 255.0) as u8;
        painter.rect_filled(
            active_rect.expand(if hovered { 9.0 } else { 5.0 }),
            CornerRadius::same(corner_r.saturating_add(6)),
            Color32::from_rgba_unmultiplied(230, 42, 56, glow_alpha),
        );

        // Glassmorphic crimson pill body
        let fill_alpha = ((if hovered { 242.0 } else { 215.0 }) * p).clamp(0.0, 255.0) as u8;
        let fill_col = if hovered {
            Color32::from_rgba_unmultiplied(212, 38, 52, fill_alpha)
        } else {
            Color32::from_rgba_unmultiplied(168, 28, 40, fill_alpha)
        };
        painter.rect_filled(active_rect, CornerRadius::same(corner_r), fill_col);

        // Crisp rim border
        let stroke_alpha = ((if hovered { 245.0 } else { 185.0 }) * p).clamp(0.0, 255.0) as u8;
        painter.rect_stroke(
            active_rect,
            CornerRadius::same(corner_r),
            Stroke::new(
                if hovered { 2.0 } else { 1.4 },
                Color32::from_rgba_unmultiplied(255, 135, 145, stroke_alpha),
            ),
            StrokeKind::Inside,
        );

        // Crisp label
        let text_alpha = (255.0 * p).clamp(0.0, 255.0) as u8;
        painter.text(
            active_rect.center(),
            egui::Align2::CENTER_CENTER,
            "⏹  Zorla Kapat",
            egui::FontId::proportional(15.5 * scale),
            Color32::from_rgba_unmultiplied(255, 255, 255, text_alpha),
        );

        (response.clicked(), hovered)
    }

    /// Shared responsive hero card dimensions matching both 1024x576 windowed and 1080p/4K fullscreen.
    pub fn compute_hero_card_size(screen_rect: Rect) -> (f32, f32, f32) {
        let top_h = 54.0;
        let footer_h = 30.0;
        let avail_h = (screen_rect.height() - top_h - footer_h - 18.0).max(240.0);
        // Reserve ~43% of vertical body height for carousel + selected bloom so Details HUD always breathes cleanly
        let max_card_h_from_height = ((avail_h * 0.43) - 46.0) / 1.15;
        let base_w = (screen_rect.width() * 0.215)
            .min(max_card_h_from_height / 1.04)
            .clamp(155.0, 280.0);
        let base_h = base_w * 1.04;
        let gap = (base_w * 0.095).clamp(16.0, 26.0);
        (base_w, base_h, gap)
    }

    /// Render Hero Focus Carousel (Responsive 10-Foot Format with Focal Zoom)
    pub fn render_ps4_carousel(
        ui: &mut egui::Ui,
        carousel_rect: Rect,
        base_card_w: f32,
        card_gap: f32,
        games: &[GameItem],
        selected_index: usize,
        out_selected_index: &mut usize,
        anim_scroll_x: f32,
        scales: &[f32],
        elapsed_sec: f32,
        transition: &GameTransitionAnim,
        startup_intro: &StartupIntroAnim,
        textures: &TextureStore,
        audio: &AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        clicked_start: &mut bool,
        config: &LauncherConfig,
        base_dir: &Path,
        out_browse_game: &mut Option<String>,
        out_launched_card_rect: &mut Option<Rect>,
    ) {
        let library_card_idx = crate::app::SYSTEM_CARD_COUNT + games.len();
        let total_items = library_card_idx + 1; // Card 0..3 System + Visible Games + Last Card: Kütüphane
        let base_card_h = base_card_w * 1.04;

        let focus_screen_x = carousel_rect.min.x + (carousel_rect.width() * 0.055).clamp(32.0, 85.0);

        // Cumulative horizontal positions so cards never collide!
        let mut card_xs = Vec::with_capacity(total_items);
        let mut cur_x = focus_screen_x - anim_scroll_x;
        for i in 0..total_items {
            card_xs.push(cur_x);
            let s = scales.get(i).copied().unwrap_or(1.0);
            let w = base_card_w * s;
            cur_x += w + card_gap;
        }

        // Draw selected card last so its cyan waves & launch growth pop cleanly above neighbors
        let mut draw_order: Vec<usize> = (0..total_items).filter(|&idx| idx != selected_index).collect();
        if selected_index < total_items {
            draw_order.push(selected_index);
        }

        let interactive = !transition.is_launching_or_running() && !startup_intro.is_active();
        let ui_alpha = transition.dashboard_alpha() * startup_intro.card_intro_alpha();
        let selection_reveal = startup_intro.card_intro_selection_reveal();
        let intro_scale_mult = startup_intro.card_intro_scale_mult();

        ui.scope_builder(egui::UiBuilder::new().max_rect(carousel_rect), |ui| {
            for i in draw_order {
                let is_selected = i == selected_index;
                let base_scale = scales.get(i).copied().unwrap_or(1.0);
                let base_w = base_card_w * base_scale;
                let base_h = base_card_h * base_scale;

                let card_x = card_xs[i] + startup_intro.card_intro_slide_offset_x(i);
                // Center vertically within the carousel shelf
                let card_y = carousel_rect.min.y + 12.0 + (base_card_h * 1.15 - base_h) * 0.5;
                let rest_rect = Rect::from_min_size(Pos2::new(card_x, card_y), Vec2::new(base_w, base_h));

                let scale_mult = transition.card_scale_multiplier(i, selected_index) * intro_scale_mult;
                if scale_mult <= 0.01 {
                    continue;
                }
                let item_rect = Rect::from_center_size(rest_rect.center(), rest_rect.size() * scale_mult);
                let w = item_rect.width();
                let h = item_rect.height();

                if item_rect.max.x < carousel_rect.min.x - 120.0 || item_rect.min.x > carousel_rect.max.x + 260.0 {
                    continue;
                }

                if transition.is_launching() && i == transition.launched_card_index {
                    *out_launched_card_rect = Some(item_rect);
                }

                let painter = ui.painter_at(item_rect.expand(44.0));

                let response = ui.allocate_rect(
                    item_rect,
                    if interactive { egui::Sense::click() } else { egui::Sense::hover() },
                );
                if interactive && response.clicked() && !is_selected {
                    *out_selected_index = i;
                    audio.play_nav();
                }

                // Selected Card: Continuous Ambient Cyan Wave Ripples + Glowing Accent Border
                // (During startup CardIntro, only appears AFTER all cards finish growing to normal size!)
                if is_selected && selection_reveal > 0.01 {
                    let sel_alpha = ui_alpha * selection_reveal;
                    let is_launch_target = transition.is_launching() && i == transition.launched_card_index;
                    let flash = if is_launch_target {
                        transition.launch_flash_intensity()
                    } else {
                        0.0
                    };

                    // Gentle continuous outward cyan ripple rings on the selected card's blue frame
                    if !is_launch_target {
                        let ripple_period = 2.4_f32;
                        for wave_i in 0..2 {
                            let p = ((elapsed_sec / ripple_period) + wave_i as f32 * 0.5) % 1.0;
                            let ease = 1.0 - (1.0 - p).powi(2);
                            let expand = 3.0 + 24.0 * ease;
                            let wave_alpha = ((1.0 - p).powi(2) * 0.52 * sel_alpha * 255.0).clamp(0.0, 255.0) as u8;
                            if wave_alpha > 2 {
                                let wave_rect = item_rect.expand(expand);
                                let wave_r = (16.0 + expand * 0.45).round().min(36.0) as u8;
                                let wave_w = 2.2 - 1.2 * ease;
                                painter.rect_stroke(
                                    wave_rect,
                                    CornerRadius::same(wave_r),
                                    Stroke::new(wave_w, Color32::from_rgba_unmultiplied(0, 222, 255, wave_alpha)),
                                    StrokeKind::Outside,
                                );
                            }
                        }
                    }

                    // Breathing aura + launch peak flash halo
                    let breath = 0.5 + 0.5 * (elapsed_sec * 2.4).sin();
                    let glow_expand = 7.0 + 2.0 * breath + 12.0 * flash;
                    let glow_rect = item_rect.expand(glow_expand);
                    let glow_alpha = ((56.0 + 18.0 * breath + 145.0 * flash) * sel_alpha).clamp(0.0, 255.0) as u8;
                    let glow_col = if flash > 0.05 {
                        Self::lerp_color(
                            Color32::from_rgba_unmultiplied(0, 215, 255, glow_alpha),
                            Color32::from_rgba_unmultiplied(210, 250, 255, glow_alpha),
                            flash * 0.75,
                        )
                    } else {
                        Color32::from_rgba_unmultiplied(0, 215, 255, glow_alpha)
                    };
                    painter.rect_filled(
                        glow_rect,
                        CornerRadius::same((20.0 + 6.0 * flash).round() as u8),
                        glow_col,
                    );

                    // Crisp blue border (flashes white-cyan at launch peak)
                    let base_border_col = if flash > 0.02 {
                        Self::lerp_color(theme.ps_cyan, Color32::from_rgb(235, 252, 255), flash)
                    } else {
                        Self::lerp_color(theme.ps_cyan, Color32::from_rgb(95, 240, 255), breath * 0.25)
                    };
                    let border_col = Color32::from_rgba_unmultiplied(
                        base_border_col.r(),
                        base_border_col.g(),
                        base_border_col.b(),
                        (255.0 * selection_reveal).clamp(0.0, 255.0) as u8,
                    );
                    let border_width = 2.8 + 2.4 * flash;
                    painter.rect_stroke(
                        item_rect,
                        CornerRadius::same(16),
                        Stroke::new(border_width, border_col),
                        StrokeKind::Outside,
                    );
                } else if interactive && response.hovered() {
                    painter.rect_stroke(
                        item_rect,
                        CornerRadius::same(16),
                        Stroke::new(1.8, Color32::from_rgba_unmultiplied(255, 255, 255, 140)),
                        StrokeKind::Outside,
                    );
                }

                // Render Card Content from GPU Textures
                if i == 0 {
                    // "GÜNCELLEMELERİ DENETLE" HERO CARD
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165) // 65% opacity for depth
                    };

                    if let Some(tex) = textures.get("update_card") {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        painter.rect_filled(item_rect, CornerRadius::same(16), Color32::from_rgb(15, 65, 160));
                    }

                    // Badge on update card
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(64.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), Color32::from_rgb(0, 150, 255));
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "SİSTEM",
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );
                } else if i == 1 {
                    // "BİOS & FİRMWARE" HERO CARD
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165)
                    };

                    if let Some(tex) = textures.get("bios_card") {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        painter.rect_filled(item_rect, CornerRadius::same(16), Color32::from_rgb(18, 30, 56));
                    }

                    // Badge on BIOS card
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(120.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), Color32::from_rgb(220, 160, 20));
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "BİOS & FİRMWARE",
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                } else if i == 2 {
                    // "LAUNCHER AYARLARI" HERO CARD
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165)
                    };

                    if let Some(tex) = textures.get("settings_card") {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        let card_bg = if is_selected {
                            Color32::from_rgb(18, 42, 82)
                        } else {
                            Color32::from_rgb(14, 28, 52)
                        };
                        painter.rect_filled(item_rect, CornerRadius::same(16), card_bg);
                        painter.text(
                            Pos2::new(item_rect.center().x, item_rect.center().y - 8.0),
                            egui::Align2::CENTER_CENTER,
                            "⚙",
                            egui::FontId::proportional((h * 0.28).clamp(32.0, 62.0)),
                            if is_selected { theme.ps_cyan } else { Color32::from_rgba_unmultiplied(150, 210, 255, 175) },
                        );
                        painter.text(
                            Pos2::new(item_rect.center().x, item_rect.max.y - 26.0),
                            egui::Align2::CENTER_CENTER,
                            "LAUNCHER AYARLARI",
                            egui::FontId::proportional((w * 0.068).clamp(11.0, 15.0)),
                            if is_selected { Color32::WHITE } else { Color32::from_rgb(190, 205, 225) },
                        );
                    }

                    // Badge on launcher settings card
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(76.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), Color32::from_rgb(0, 145, 225));
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "AYARLAR",
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                } else if i == 3 {
                    // "GEREKSİNİMLER" HERO CARD
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165)
                    };

                    if let Some(tex) = textures.get("requirements_card") {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        painter.rect_filled(item_rect, CornerRadius::same(16), Color32::from_rgb(20, 45, 90));
                    }

                    // Badge on requirements card
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(104.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), Color32::from_rgb(0, 200, 240));
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "GEREKSİNİMLER",
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );
                } else if i == library_card_idx {
                    // "KÜTÜPHANE" HERO CARD (Always the last card on Home Shelf)
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165)
                    };

                    if let Some(tex) = textures.get("library_card") {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        painter.rect_filled(item_rect, CornerRadius::same(16), Color32::from_rgb(16, 36, 72));
                        painter.text(
                            item_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "📚 KÜTÜPHANE",
                            egui::FontId::proportional(18.0),
                            Color32::WHITE,
                        );
                    }

                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(92.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), Color32::from_rgb(205, 145, 25));
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "KÜTÜPHANE",
                        egui::FontId::proportional(11.5),
                        Color32::WHITE,
                    );

                    if games.is_empty() {
                        let start_badge = Rect::from_min_size(
                            Pos2::new(item_rect.max.x - 108.0, item_rect.min.y + 10.0),
                            Vec2::new(98.0, 22.0),
                        );
                        painter.rect_filled(start_badge, CornerRadius::same(4), Color32::from_rgba_unmultiplied(8, 34, 58, 230));
                        painter.rect_stroke(start_badge, CornerRadius::same(4), Stroke::new(1.0, theme.ps_cyan), StrokeKind::Outside);
                        painter.text(
                            start_badge.center(),
                            egui::Align2::CENTER_CENTER,
                            "✨ BAŞLANGIÇ",
                            egui::FontId::proportional(10.5),
                            theme.ps_cyan,
                        );
                    }
                } else {
                    // God of War Game Hero Poster Card
                    let game = &games[i - crate::app::SYSTEM_CARD_COUNT];
                    let cover_key = format!("{}_cover", game.id);
                    let tint = if is_selected {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(165, 175, 195, 165) // 65% opacity & depth
                    };

                    if let Some(tex) = textures.get(&cover_key) {
                        egui::Image::new(tex)
                            .fit_to_exact_size(Vec2::new(w, h))
                            .corner_radius(CornerRadius::same(16))
                            .tint(tint)
                            .paint_at(ui, item_rect);
                    } else {
                        painter.rect_filled(item_rect, CornerRadius::same(16), Color32::from_rgb(20, 25, 40));
                    }

                    // Platform badge
                    let badge_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                        Vec2::new(48.0, 22.0),
                    );
                    painter.rect_filled(badge_rect, CornerRadius::same(4), game.platform.badge_color());
                    painter.text(
                        badge_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        game.platform.badge_text(),
                        egui::FontId::proportional(12.0),
                        Color32::WHITE,
                    );

                    // Dynamic Linking Status Badge on Top-Right of Card
                    let default_cfg = GameConfig::default();
                    let game_cfg = config.games.get(game.id).unwrap_or(&default_cfg);
                    let link_status = game.link_status(game_cfg, base_dir);

                    let compact_badge = w < 215.0;
                    let (status_label, status_w) = if compact_badge {
                        (link_status.icon().to_string(), 26.0)
                    } else {
                        let sw = match link_status {
                            GameLinkStatus::Ready => 68.0,
                            GameLinkStatus::NeedsLinking => 126.0,
                            GameLinkStatus::NotFound => 130.0,
                        };
                        (format!("{} {}", link_status.icon(), link_status.text()), sw)
                    };
                    let status_rect = Rect::from_min_size(
                        Pos2::new(item_rect.max.x - status_w - 10.0, item_rect.min.y + 10.0),
                        Vec2::new(status_w, 22.0),
                    );
                    painter.rect_filled(status_rect, CornerRadius::same(4), link_status.bg_color());
                    painter.rect_stroke(
                        status_rect,
                        CornerRadius::same(4),
                        Stroke::new(1.0, link_status.color()),
                        StrokeKind::Outside,
                    );
                    painter.text(
                        status_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        status_label,
                        egui::FontId::proportional(11.0),
                        link_status.color(),
                    );
                }

                // EXACT PS4 START BAR (Right below selected card — appears only once selection reveals!)
                if is_selected && selection_reveal > 0.02 {
                    ui.scope(|ui| {
                    if selection_reveal < 0.999 {
                        ui.multiply_opacity(selection_reveal);
                    }
                    let start_bar_h = 36.0;
                    let start_bar_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 6.0, item_rect.max.y + 10.0),
                        Vec2::new(item_rect.width() - 12.0, start_bar_h),
                    );

                    let glyph_col = if glyphs.confirm_icon == "A" {
                        Color32::from_rgb(16, 210, 80)
                    } else if glyphs.confirm_icon == "✕" {
                        theme.ps_cyan
                    } else {
                        Color32::WHITE
                    };

                    if i == 0 {
                        // Card 0: Güncellemeleri Denetle
                        let bar_painter = ui.painter_at(start_bar_rect);
                        bar_painter.rect_filled(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(8, 16, 32, 235),
                        );
                        bar_painter.rect_stroke(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 225, 255, 140)),
                            StrokeKind::Inside,
                        );

                        let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                        if bar_resp.clicked() {
                            *clicked_start = true;
                        }

                        if let Some(disc_tex) = textures.get("disc") {
                            let disc_rect = Rect::from_min_size(
                                Pos2::new(start_bar_rect.min.x + 10.0, start_bar_rect.center().y - 10.0),
                                Vec2::new(20.0, 20.0),
                            );
                            egui::Image::new(disc_tex).paint_at(ui, disc_rect);
                        }

                        bar_painter.text(
                            start_bar_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Denetle",
                            egui::FontId::proportional(14.5),
                            Color32::WHITE,
                        );

                        let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                        bar_painter.text(
                            btn_glyph_pos,
                            egui::Align2::CENTER_CENTER,
                            glyphs.confirm_icon,
                            egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                            glyph_col,
                        );
                    } else if i == 1 {
                        // Card 1: BİOS & Firmware
                        let bar_painter = ui.painter_at(start_bar_rect);
                        bar_painter.rect_filled(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(24, 18, 12, 235),
                        );
                        bar_painter.rect_stroke(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, Color32::from_rgba_unmultiplied(245, 195, 75, 150)),
                            StrokeKind::Inside,
                        );

                        let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                        if bar_resp.clicked() {
                            *clicked_start = true;
                        }

                        if let Some(disc_tex) = textures.get("disc") {
                            let disc_rect = Rect::from_min_size(
                                Pos2::new(start_bar_rect.min.x + 10.0, start_bar_rect.center().y - 10.0),
                                Vec2::new(20.0, 20.0),
                            );
                            egui::Image::new(disc_tex).paint_at(ui, disc_rect);
                        }

                        bar_painter.text(
                            start_bar_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "BİOS & Firmware",
                            egui::FontId::proportional(14.5),
                            Color32::WHITE,
                        );

                        let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                        bar_painter.text(
                            btn_glyph_pos,
                            egui::Align2::CENTER_CENTER,
                            glyphs.confirm_icon,
                            egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                            glyph_col,
                        );
                    } else if i == 2 {
                        // Card 2: Launcher Ayarları
                        let bar_painter = ui.painter_at(start_bar_rect);
                        bar_painter.rect_filled(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(8, 18, 36, 235),
                        );
                        bar_painter.rect_stroke(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 200, 255, 150)),
                            StrokeKind::Inside,
                        );

                        let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                        if bar_resp.clicked() {
                            *clicked_start = true;
                        }

                        bar_painter.text(
                            Pos2::new(start_bar_rect.min.x + 18.0, start_bar_rect.center().y),
                            egui::Align2::CENTER_CENTER,
                            "⚙",
                            egui::FontId::proportional(16.0),
                            theme.ps_cyan,
                        );

                        bar_painter.text(
                            start_bar_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Ayarlar",
                            egui::FontId::proportional(14.5),
                            Color32::WHITE,
                        );

                        let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                        bar_painter.text(
                            btn_glyph_pos,
                            egui::Align2::CENTER_CENTER,
                            glyphs.confirm_icon,
                            egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                            glyph_col,
                        );
                    } else if i == 3 {
                        // Card 3: Gereksinimler
                        let bar_painter = ui.painter_at(start_bar_rect);
                        bar_painter.rect_filled(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(8, 16, 32, 235),
                        );
                        bar_painter.rect_stroke(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 225, 255, 140)),
                            StrokeKind::Inside,
                        );

                        let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                        if bar_resp.clicked() {
                            *clicked_start = true;
                        }

                        if let Some(disc_tex) = textures.get("disc") {
                            let disc_rect = Rect::from_min_size(
                                Pos2::new(start_bar_rect.min.x + 10.0, start_bar_rect.center().y - 10.0),
                                Vec2::new(20.0, 20.0),
                            );
                            egui::Image::new(disc_tex).paint_at(ui, disc_rect);
                        }

                        bar_painter.text(
                            start_bar_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Gereksinimler",
                            egui::FontId::proportional(14.5),
                            Color32::WHITE,
                        );

                        let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                        bar_painter.text(
                            btn_glyph_pos,
                            egui::Align2::CENTER_CENTER,
                            glyphs.confirm_icon,
                            egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                            glyph_col,
                        );
                    } else if i == library_card_idx {
                        // Last Card: Kütüphane
                        let bar_painter = ui.painter_at(start_bar_rect);
                        bar_painter.rect_filled(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Color32::from_rgba_unmultiplied(18, 22, 34, 238),
                        );
                        bar_painter.rect_stroke(
                            start_bar_rect,
                            CornerRadius::same(8),
                            Stroke::new(1.2, Color32::from_rgba_unmultiplied(245, 195, 75, 155)),
                            StrokeKind::Inside,
                        );

                        let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                        if bar_resp.clicked() {
                            *clicked_start = true;
                        }

                        bar_painter.text(
                            Pos2::new(start_bar_rect.min.x + 18.0, start_bar_rect.center().y),
                            egui::Align2::CENTER_CENTER,
                            "📚",
                            egui::FontId::proportional(15.0),
                            theme.gold,
                        );

                        bar_painter.text(
                            start_bar_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            if games.is_empty() { "İlk Oyunları Ekle" } else { "Kütüphaneyi Aç" },
                            egui::FontId::proportional(14.0),
                            Color32::WHITE,
                        );

                        let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                        bar_painter.text(
                            btn_glyph_pos,
                            egui::Align2::CENTER_CENTER,
                            glyphs.confirm_icon,
                            egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                            glyph_col,
                        );
                    } else {
                        // Game Items (i >= SYSTEM_CARD_COUNT)
                        let game = &games[i - crate::app::SYSTEM_CARD_COUNT];
                        let default_cfg = GameConfig::default();
                        let game_cfg = config.games.get(game.id).unwrap_or(&default_cfg);
                        let link_status = game.link_status(game_cfg, base_dir);

                        if link_status == GameLinkStatus::Ready {
                            // Primary Action: "Başlat" (Play) + Companion "📂" (Change Path)
                            let main_w = (start_bar_rect.width() - 44.0).max(100.0);
                            let main_rect = Rect::from_min_size(start_bar_rect.min, Vec2::new(main_w, start_bar_h));
                            let comp_rect = Rect::from_min_size(
                                Pos2::new(start_bar_rect.max.x - 38.0, start_bar_rect.min.y),
                                Vec2::new(38.0, start_bar_h),
                            );

                            let main_painter = ui.painter_at(main_rect);
                            main_painter.rect_filled(
                                main_rect,
                                CornerRadius::same(8),
                                Color32::from_rgba_unmultiplied(8, 16, 32, 235),
                            );
                            main_painter.rect_stroke(
                                main_rect,
                                CornerRadius::same(8),
                                Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 225, 255, 140)),
                                StrokeKind::Inside,
                            );

                            let main_resp = ui.allocate_rect(main_rect, egui::Sense::click());
                            if main_resp.clicked() {
                                *clicked_start = true;
                            }

                            if let Some(disc_tex) = textures.get("disc") {
                                let disc_rect = Rect::from_min_size(
                                    Pos2::new(main_rect.min.x + 10.0, main_rect.center().y - 10.0),
                                    Vec2::new(20.0, 20.0),
                                );
                                egui::Image::new(disc_tex).paint_at(ui, disc_rect);
                            }

                            main_painter.text(
                                main_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "Başlat",
                                egui::FontId::proportional(14.5),
                                Color32::WHITE,
                            );

                            let btn_glyph_pos = Pos2::new(main_rect.max.x - 20.0, main_rect.center().y);
                            main_painter.text(
                                btn_glyph_pos,
                                egui::Align2::CENTER_CENTER,
                                glyphs.confirm_icon,
                                egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                                glyph_col,
                            );

                            // Companion change path button
                            let comp_painter = ui.painter_at(comp_rect);
                            comp_painter.rect_filled(
                                comp_rect,
                                CornerRadius::same(8),
                                Color32::from_rgba_unmultiplied(12, 24, 46, 235),
                            );
                            comp_painter.rect_stroke(
                                comp_rect,
                                CornerRadius::same(8),
                                Stroke::new(1.2, Color32::from_rgba_unmultiplied(0, 200, 240, 160)),
                                StrokeKind::Inside,
                            );

                            let comp_resp = ui.allocate_rect(comp_rect, egui::Sense::click());
                            if comp_resp.clicked() {
                                *out_browse_game = Some(game.id.to_string());
                                audio.play_confirm();
                            }
                            comp_painter.text(
                                comp_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "📂",
                                egui::FontId::proportional(14.0),
                                Color32::WHITE,
                            );
                        } else {
                            // Primary Action: "Oyunu Tanımla" (Browse Game)
                            let bar_painter = ui.painter_at(start_bar_rect);
                            bar_painter.rect_filled(
                                start_bar_rect,
                                CornerRadius::same(8),
                                link_status.bg_color(),
                            );
                            bar_painter.rect_stroke(
                                start_bar_rect,
                                CornerRadius::same(8),
                                Stroke::new(1.3, link_status.color()),
                                StrokeKind::Inside,
                            );

                            let bar_resp = ui.allocate_rect(start_bar_rect, egui::Sense::click());
                            if bar_resp.clicked() {
                                *out_browse_game = Some(game.id.to_string());
                                audio.play_confirm();
                            }

                            bar_painter.text(
                                Pos2::new(start_bar_rect.min.x + 18.0, start_bar_rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                "📂",
                                egui::FontId::proportional(14.0),
                                Color32::WHITE,
                            );

                            let label = if link_status == GameLinkStatus::NeedsLinking {
                                "Oyunu Tanımla"
                            } else {
                                "Dosyayı Bul / Tanımla"
                            };

                            bar_painter.text(
                                start_bar_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                label,
                                egui::FontId::proportional(14.5),
                                Color32::WHITE,
                            );

                            let btn_glyph_pos = Pos2::new(start_bar_rect.max.x - 22.0, start_bar_rect.center().y);
                            bar_painter.text(
                                btn_glyph_pos,
                                egui::Align2::CENTER_CENTER,
                                glyphs.confirm_icon,
                                egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 12.0 } else { 15.0 }),
                                glyph_col,
                            );
                        }
                    }
                    });
                }
            }
        });
    }

    /// Render Minimalist HUD & Progressive Disclosure Information (Classic Clean Home Layout)
    pub fn render_ps4_details(
        ui: &mut egui::Ui,
        details_rect: Rect,
        selected_index: usize,
        current_game: Option<&GameItem>,
        game_cfg: Option<&GameConfig>,
        config: &LauncherConfig,
        base_dir: &Path,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        top_hub_open: &mut bool,
        hub_open: &mut bool,
        requirements_hub_open: &mut bool,
        bios_hub_open: &mut bool,
        launcher_settings_open: &mut bool,
        library_hub_open: &mut bool,
        visible_game_count: usize,
        total_game_count: usize,
        status_msg: &mut Option<(String, bool)>,
        cycle_sort: &mut bool,
    ) {
        if details_rect.height() < 40.0 || details_rect.width() < 200.0 {
            return;
        }
        let compact = details_rect.width() < 1180.0 || details_rect.height() < 185.0;
        let pad_x = (details_rect.width() * 0.055).clamp(28.0, 85.0);
        let title_sz = if compact { 22.0 } else { 28.0 };
        let safe_clip = ui.clip_rect().intersect(details_rect);
        if !safe_clip.is_positive() {
            return;
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(details_rect), |ui| {
            ui.set_clip_rect(safe_clip);
            ui.add_space(if compact { 4.0 } else { 8.0 });

            ui.horizontal(|ui| {
                ui.add_space(pad_x);

                if let Some(game) = current_game {
                    ui.vertical(|ui| {
                        // Title in God of War Spartan font
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(game.title)
                                    .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                    .color(theme.white),
                            );

                            ui.label(
                                egui::RichText::new("™")
                                    .font(egui::FontId::proportional(14.0))
                                    .color(theme.text_muted),
                            );
                        });

                        ui.add_space(2.0);

                        // Studio & Platform subtext
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(game.developer)
                                    .font(egui::FontId::proportional(13.5))
                                    .color(theme.ps_cyan),
                            );
                            ui.label(egui::RichText::new("•").font(egui::FontId::proportional(13.5)).color(theme.text_muted));
                            ui.label(
                                egui::RichText::new(game.platform.name())
                                    .font(egui::FontId::proportional(13.5))
                                    .color(theme.text_muted),
                            );
                            ui.label(egui::RichText::new("•").font(egui::FontId::proportional(13.5)).color(theme.text_muted));
                            ui.label(
                                egui::RichText::new(game.release_year)
                                    .font(egui::FontId::proportional(13.5))
                                    .color(theme.gold),
                            );

                            ui.add_space(12.0);

                            if let Some(cfg) = game_cfg {
                                if game.is_ready(cfg, base_dir) {
                                    ui.label(
                                        egui::RichText::new("● Oynamaya Hazır")
                                            .font(egui::FontId::proportional(12.5))
                                            .color(Color32::from_rgb(0, 230, 140))
                                            .strong(),
                                    );
                                    if game.id == "gow_a" {
                                        let hdd_sfo = crate::platform::locate_rpcs3_config_dir().join("dev_hdd0/game/BCES01741/PARAM.SFO");
                                        if hdd_sfo.is_file() {
                                            if let Ok(sfo) = crate::param_sfo::ParamSfo::parse_file(&hdd_sfo) {
                                                ui.label(
                                                    egui::RichText::new(format!("• v{} (RPCS3 dev_hdd0)", sfo.effective_version()))
                                                        .font(egui::FontId::proportional(12.0))
                                                        .color(Color32::from_rgb(0, 230, 140))
                                                        .strong(),
                                                );
                                            }
                                        }
                                    }
                                    #[cfg(not(windows))]
                                    if cfg.gamemode_enabled {
                                        ui.add_space(8.0);
                                        ui.label(
                                            egui::RichText::new("⚡ GameMode")
                                                .font(egui::FontId::proportional(12.0))
                                                .color(Color32::from_rgb(0, 245, 255))
                                                .strong(),
                                        );
                                    }
                                } else {
                                    ui.label(
                                        egui::RichText::new("⚠ ISO / Dosya Yolu Bekleniyor")
                                            .font(egui::FontId::proportional(12.5))
                                            .color(Color32::from_rgb(255, 170, 0)),
                                    );
                                }
                            }
                        });

                        ui.add_space(if compact { 6.0 } else { 10.0 });

                        // Progressive Disclosure Navigation Hints Bar
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            ui.label(egui::RichText::new("•").color(theme.text_muted));

                            let bottom_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Game Hub, Ayarlar & Modlar  ", glyphs.hub_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold),
                            )
                            .fill(Color32::from_rgba_unmultiplied(28, 24, 18, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 215, 0, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(bottom_hint).clicked() {
                                audio.play_confirm();
                                *hub_open = true;
                            }

                            ui.label(egui::RichText::new("•").color(theme.text_muted));

                            let sort_hint = egui::Button::new(
                                egui::RichText::new(format!("  🔀 Sırala: {}  ", config.game_sort_mode.label()))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(Color32::from_rgb(215, 228, 245)),
                            )
                            .fill(Color32::from_rgba_unmultiplied(20, 26, 40, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(140, 175, 230, 80)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(sort_hint).clicked() {
                                audio.play_nav();
                                *cycle_sort = true;
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                } else if selected_index == 1 {
                    // "BİOS & FİRMWARE" Details
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("BİOS VE FIRMWARE")
                                .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.gold),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("PCSX2 & RPCS3 Çekirdek ve Sistem Dosyaları Yönetim Merkezi • Harici Penceresiz Entegrasyon")
                                .color(theme.ps_cyan)
                                .font(egui::FontId::proportional(13.5)),
                        );

                        ui.add_space(if compact { 6.0 } else { 10.0 });
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            let open_bios_btn = egui::Button::new(
                                egui::RichText::new(format!(" ⚡ BİOS PANELİNİ AÇ ({}) ", glyphs.confirm_icon))
                                    .color(Color32::WHITE)
                                    .strong()
                                    .font(egui::FontId::proportional(12.5)),
                            )
                            .fill(Color32::from_rgb(180, 110, 20))
                            .stroke(Stroke::new(1.0, theme.gold))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(260.0, 32.0));

                            if ui.add(open_bios_btn).clicked() {
                                audio.play_confirm();
                                *bios_hub_open = true;
                            }

                            let down_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} BİOS & Firmware Paneli  ", glyphs.hub_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold),
                            )
                            .fill(Color32::from_rgba_unmultiplied(28, 24, 18, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 215, 0, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(down_hint).clicked() {
                                audio.play_confirm();
                                *bios_hub_open = true;
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                } else if selected_index == 2 {
                    // "LAUNCHER AYARLARI" Details
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("LAUNCHER AYARLARI")
                                .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.white),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("Ekran Modu, Yenileme Hızı (Hz), Ses, Kontrolcü İkonları & Giriş Animasyonu")
                                .color(Color32::from_rgb(0, 215, 255))
                                .font(egui::FontId::proportional(13.5)),
                        );

                        ui.add_space(if compact { 6.0 } else { 10.0 });
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            let open_settings_btn = egui::Button::new(
                                egui::RichText::new(format!(" ⚙ LAUNCHER AYARLARINI AÇ ({}) ", glyphs.confirm_icon))
                                    .color(Color32::WHITE)
                                    .strong()
                                    .font(egui::FontId::proportional(12.5)),
                            )
                            .fill(Color32::from_rgb(0, 120, 215))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(0, 230, 255)))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(270.0, 32.0));

                            if ui.add(open_settings_btn).clicked() {
                                audio.play_confirm();
                                *launcher_settings_open = true;
                            }

                            let sort_hint = egui::Button::new(
                                egui::RichText::new(format!("  🔀 Sırala: {}  ", config.game_sort_mode.label()))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(Color32::from_rgb(215, 228, 245)),
                            )
                            .fill(Color32::from_rgba_unmultiplied(20, 26, 40, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(150, 185, 235, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(sort_hint).clicked() {
                                audio.play_confirm();
                                *cycle_sort = true;
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                } else if selected_index == 3 {
                    // "GEREKSİNİMLER" Details
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("GEREKSİNİMLER")
                                .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.white),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("Emülatörler, Oyun Motorları, Bağımlılıklar & Shader Paketleri • İndirme Merkezi")
                                .color(Color32::from_rgb(0, 215, 255))
                                .font(egui::FontId::proportional(13.5)),
                        );

                        ui.add_space(if compact { 6.0 } else { 10.0 });
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            let open_hub_btn = egui::Button::new(
                                egui::RichText::new(format!(" 📦 GEREKSİNİMLER PANELİNİ AÇ ({}) ", glyphs.confirm_icon))
                                    .color(Color32::WHITE)
                                    .strong()
                                    .font(egui::FontId::proportional(12.5)),
                            )
                            .fill(Color32::from_rgb(0, 140, 200))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(0, 230, 255)))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(260.0, 32.0));

                            if ui.add(open_hub_btn).clicked() {
                                audio.play_confirm();
                                *requirements_hub_open = true;
                            }

                            let down_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Gereksinimler Paneli  ", glyphs.hub_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold),
                            )
                            .fill(Color32::from_rgba_unmultiplied(28, 24, 18, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 215, 0, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(down_hint).clicked() {
                                audio.play_confirm();
                                *requirements_hub_open = true;
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                } else if selected_index >= crate::app::SYSTEM_CARD_COUNT {
                    // "KÜTÜPHANE" Details (Last card)
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("OYUN KÜTÜPHANESİ")
                                .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.gold),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "Tüm God of War Oyunları • {} / {} Oyun Ana Menüde Kurulu ve Hazır (Yüklü olmayan oyunlar gizlenir)",
                                visible_game_count, total_game_count
                            ))
                            .color(theme.ps_cyan)
                            .font(egui::FontId::proportional(13.0)),
                        );

                        ui.add_space(if compact { 6.0 } else { 10.0 });
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            let open_lib_btn = egui::Button::new(
                                egui::RichText::new(format!(" 📚 KÜTÜPHANEYİ AÇ VE OYUN EKLE ({}) ", glyphs.confirm_icon))
                                    .color(Color32::WHITE)
                                    .strong()
                                    .font(egui::FontId::proportional(12.5)),
                            )
                            .fill(Color32::from_rgb(175, 110, 18))
                            .stroke(Stroke::new(1.0, theme.gold))
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(285.0, 32.0));

                            if ui.add(open_lib_btn).clicked() {
                                audio.play_confirm();
                                *library_hub_open = true;
                            }

                            let down_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Kütüphane Paneli  ", glyphs.hub_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold),
                            )
                            .fill(Color32::from_rgba_unmultiplied(28, 24, 18, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 215, 0, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(down_hint).clicked() {
                                audio.play_confirm();
                                *library_hub_open = true;
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                } else {
                    // "GÜNCELLEMELERİ DENETLE" Details
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("GÜNCELLEMELERİ DENETLE")
                                .font(egui::FontId::new(title_sz, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.white),
                        );
                        ui.add_space(2.0);
                        ui.label(
                            egui::RichText::new("Sistem & Sürüm Denetimi • God of War Collection • v0.6")
                                .color(theme.ps_cyan)
                                .font(egui::FontId::proportional(13.5)),
                        );

                        ui.add_space(if compact { 6.0 } else { 10.0 });
                        ui.horizontal_wrapped(|ui| {
                            let top_hint = egui::Button::new(
                                egui::RichText::new(format!("  {} Profil & Sistem Paneli  ", glyphs.top_icon))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.ps_cyan),
                            )
                            .fill(Color32::from_rgba_unmultiplied(16, 22, 36, 190))
                            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 90)))
                            .corner_radius(CornerRadius::same(6));

                            if ui.add(top_hint).clicked() {
                                audio.play_confirm();
                                *top_hub_open = true;
                            }

                            if ui
                                .add(
                                    egui::Button::new(
                                        egui::RichText::new(format!(" ⟳ GÜNCELLEMELERİ ŞİMDİ KONTROL ET ({}) ", glyphs.confirm_icon))
                                            .color(Color32::WHITE)
                                            .strong()
                                            .font(egui::FontId::proportional(12.5)),
                                    )
                                    .fill(Color32::from_rgb(0, 110, 220))
                                    .stroke(Stroke::new(1.0, theme.ps_cyan))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(235.0, 32.0)),
                                )
                                .clicked()
                            {
                                audio.play_confirm();
                                *status_msg = Some((
                                    "Tüm God of War oyunları ve launcher en güncel sürümde! (v0.6)".to_string(),
                                    false,
                                ));
                            }
                        });

                        if let Some((msg, is_err)) = status_msg {
                            ui.add_space(6.0);
                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                        }
                    });
                }

                // Clean-Install (0 Games) Friendly Onboarding Hint
                if visible_game_count == 0 && selected_index < crate::app::SYSTEM_CARD_COUNT {
                    ui.add_space(if compact { 6.0 } else { 10.0 });
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(12, 26, 48, 215))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 215, 255, 120)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new("👋 Hoş Geldiniz! Ana Menüde henüz kurulu oyun yok — oynamak için önce Gereksinimler'den emülatörünüzü hazırlayıp Kütüphane'den oyun dosyalarınızı ekleyin.")
                                        .font(egui::FontId::proportional(if compact { 11.5 } else { 12.5 }))
                                        .color(Color32::from_rgb(225, 238, 255)),
                                );
                                ui.add_space(8.0);
                                let quick_lib = egui::Button::new(
                                    egui::RichText::new("📚 Kütüphaneyi Aç")
                                        .font(egui::FontId::proportional(12.0))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(Color32::from_rgb(175, 110, 18))
                                .stroke(Stroke::new(1.0, theme.gold))
                                .corner_radius(CornerRadius::same(6));
                                if ui.add(quick_lib).clicked() {
                                    audio.play_confirm();
                                    *library_hub_open = true;
                                }
                            });
                        });
                }
            });
        });
    }

    /// Render PS4 Bottom Navigation Guide Footer (Responsive)
    pub fn render_footer(ui: &mut egui::Ui, footer_rect: Rect, theme: &Ps4Theme, glyphs: &crate::gamepad::PromptGlyphs) {
        let painter = ui.painter_at(footer_rect);
        painter.rect_filled(footer_rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(1, 4, 12, 190));

        let compact = footer_rect.width() < 1180.0;
        let pad_x = if compact { 16.0 } else { 36.0 };
        let gap = if compact { 10.0 } else { 18.0 };

        ui.scope_builder(egui::UiBuilder::new().max_rect(footer_rect), |ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(footer_rect));
            ui.horizontal_centered(|ui| {
                ui.add_space(pad_x);

                let confirm_col = if glyphs.confirm_icon == "A" {
                    Color32::from_rgb(16, 210, 80) // Xbox Green
                } else if glyphs.confirm_icon == "✕" {
                    theme.ps_cyan
                } else {
                    theme.white
                };

                let cancel_col = if glyphs.cancel_icon == "B" {
                    Color32::from_rgb(230, 40, 50) // Xbox Red
                } else if glyphs.cancel_icon == "○" {
                    Color32::from_rgb(255, 100, 110)
                } else {
                    theme.crimson
                };

                let settings_col = Color32::from_rgb(0, 230, 140);

                let guides = [
                    (glyphs.confirm_icon, glyphs.confirm_label, confirm_col),
                    (glyphs.hub_icon, glyphs.hub_label, Color32::from_rgb(0, 230, 140)),
                    (glyphs.nav_icon, glyphs.nav_label, theme.white),
                    (glyphs.cancel_icon, glyphs.cancel_label, cancel_col),
                    (glyphs.settings_icon, glyphs.settings_label, settings_col),
                ];

                for (key, desc, col) in guides {
                    ui.label(
                        egui::RichText::new(key)
                            .font(egui::FontId::proportional(if compact { 11.5 } else { 13.0 }))
                            .color(col)
                            .strong(),
                    );
                    ui.add_space(3.0);
                    ui.label(
                        egui::RichText::new(desc)
                            .font(egui::FontId::proportional(if compact { 11.0 } else { 12.0 }))
                            .color(theme.text_muted),
                    );
                    ui.add_space(gap);
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(pad_x);
                    ui.label(
                        egui::RichText::new("God of War Collection • v0.6")
                            .font(egui::FontId::proportional(11.0))
                            .color(Color32::from_rgba_unmultiplied(255, 255, 255, 95)),
                    );
                });
            });
        });
    }

    /// OS-aware viewport display mode command helper (prevents Windows borderless-vs-fullscreen black/white bottom bar).
    pub fn apply_window_display_mode(ctx: &egui::Context, want_fullscreen: bool) {
        #[cfg(target_os = "windows")]
        {
            if want_fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1280.0, 720.0)));
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            if want_fullscreen {
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(1280.0, 720.0)));
            }
        }
    }

    /// Renders a centered PS4-glass notification / warning / error pop-up dialog with optional copyable commands.
    pub fn render_popup_modal(
        ctx: &egui::Context,
        popup_opt: &mut Option<PopupModal>,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_open_requirements_item: &mut Option<usize>,
        out_return_to_home: &mut Option<Option<String>>,
        out_manage_library_game: &mut Option<String>,
    ) {
        let Some(popup) = popup_opt.as_mut() else {
            return;
        };

        let mut close = false;
        let (icon, accent) = match popup.kind {
            PopupKind::Info => ("ℹ️", theme.ps_cyan),
            PopupKind::Success => ("✅", Color32::from_rgb(0, 230, 140)),
            PopupKind::Warning => ("⚠️", theme.gold),
            PopupKind::Error => ("⛔", Color32::from_rgb(245, 75, 85)),
        };

        let content_rect = ctx.content_rect();
        egui::Area::new(egui::Id::new("gow_popup_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    content_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 8, 16, 175),
                );
                let _ = ui.allocate_rect(content_rect, egui::Sense::click());
            });

        egui::Window::new("gow_central_popup")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([(content_rect.width() - 48.0).clamp(280.0, 560.0), 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(15, 20, 32, 250))
                    .stroke(Stroke::new(1.8, accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new(icon).font(egui::FontId::proportional(24.0)));
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(&popup.title)
                            .font(egui::FontId::proportional(17.5))
                            .color(accent)
                            .strong(),
                    );
                });

                ui.add_space(10.0);
                ui.label(
                    egui::RichText::new(&popup.message)
                        .font(egui::FontId::proportional(13.5))
                        .color(Color32::from_rgb(235, 240, 248)),
                );

                if let Some(ref cmds) = popup.copy_command {
                    ui.add_space(12.0);
                    egui::Frame::new()
                        .fill(Color32::from_rgb(10, 12, 18))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 35)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(cmds)
                                    .font(egui::FontId::monospace(12.0))
                                    .color(Color32::from_rgb(130, 240, 255)),
                            );
                        });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let copy_label = if popup.copied_feedback {
                            "✓ Kopyalandı!"
                        } else {
                            "📋 Komutları Kopyala"
                        };
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new(copy_label).color(Color32::WHITE).strong())
                                    .fill(Color32::from_rgb(24, 90, 160))
                                    .corner_radius(CornerRadius::same(5)),
                            )
                            .clicked()
                        {
                            ctx.copy_text(cmds.clone());
                            popup.copied_feedback = true;
                            audio.play_confirm();
                        }
                    });
                }

                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    if let Some(req_idx) = popup.open_requirements_item {
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("📦 Gereksinimler Merkezini Aç")
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(Color32::from_rgb(0, 125, 215))
                                .stroke(Stroke::new(1.0, theme.ps_cyan))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(210.0, 34.0)),
                            )
                            .clicked()
                        {
                            audio.play_confirm();
                            *out_open_requirements_item = Some(req_idx);
                            close = true;
                        }
                    }

                    if let Some(ref url) = popup.open_url {
                        if ui
                            .add(
                                egui::Button::new(egui::RichText::new("🌐 İndirme Sayfasını Aç").color(Color32::WHITE))
                                    .fill(Color32::from_rgb(38, 46, 64))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(170.0, 34.0)),
                            )
                            .clicked()
                        {
                            let _ = crate::platform::open_url_in_browser(url);
                            audio.play_confirm();
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let has_manage = popup.manage_library_game_id.is_some();
                        let home_col_idx = if has_manage { 2 } else { 1 };

                        if popup.show_return_to_home {
                            let home_focused = popup.focus_col == home_col_idx;
                            let home_btn = egui::Button::new(
                                egui::RichText::new("🏠 Ana Menüye Dön")
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(if home_focused { Color32::from_rgb(16, 155, 115) } else { Color32::from_rgb(24, 96, 78) })
                            .stroke(if home_focused { Stroke::new(2.0, theme.ps_cyan) } else { Stroke::new(1.0, Color32::from_rgb(40, 210, 160)) })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(155.0, 34.0));
                            if ui.add(home_btn).clicked() {
                                audio.play_confirm();
                                *out_return_to_home = Some(popup.return_to_home_game_id.clone());
                                close = true;
                            }
                            ui.add_space(8.0);
                        }

                        if let Some(ref manage_gid) = popup.manage_library_game_id {
                            let manage_focused = popup.focus_col == 1;
                            let manage_btn = egui::Button::new(
                                egui::RichText::new("📂 Dosyayı Değiştir")
                                    .color(Color32::WHITE)
                                    .strong(),
                            )
                            .fill(if manage_focused { Color32::from_rgb(185, 112, 18) } else { Color32::from_rgb(88, 60, 22) })
                            .stroke(if manage_focused { Stroke::new(2.0, theme.gold) } else { Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 205, 65, 130)) })
                            .corner_radius(CornerRadius::same(6))
                            .min_size(Vec2::new(150.0, 34.0));
                            if ui.add(manage_btn).clicked() {
                                audio.play_confirm();
                                *out_manage_library_game = Some(manage_gid.clone());
                                close = true;
                            }
                            ui.add_space(8.0);
                        }

                        let ok_focused = (!popup.show_return_to_home && !has_manage) || popup.focus_col == 0;
                        let ok_label = if !popup.show_return_to_home || popup.focus_col == 0 {
                            format!("Tamam ({})", glyphs.confirm_icon)
                        } else {
                            "Tamam".to_string()
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(ok_label)
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(if ok_focused { Color32::from_rgb(0, 115, 210) } else { Color32::from_rgb(38, 46, 62) })
                                .stroke(Stroke::new(if ok_focused { 1.8 } else { 1.0 }, if ok_focused { accent } else { Color32::from_rgba_unmultiplied(255, 255, 255, 35) }))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(115.0, 34.0)),
                            )
                            .clicked()
                        {
                            audio.play_confirm();
                            close = true;
                        }
                    });
                });
            });

        if close {
            *popup_opt = None;
        }
    }

    /// Renders "Launcher kapatılsın mı?" Exit Confirmation Modal with keyboard/gamepad focus support.
    pub fn render_exit_confirm_modal(
        ctx: &egui::Context,
        open: &mut bool,
        focus_yes: usize,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_confirm_exit: &mut bool,
    ) {
        if !*open {
            return;
        }

        let mut close_stay = false;
        let content_rect = ctx.content_rect();
        egui::Area::new(egui::Id::new("gow_exit_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    content_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 8, 16, 185),
                );
                let _ = ui.allocate_rect(content_rect, egui::Sense::click());
            });

        egui::Window::new("gow_exit_confirm_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([(content_rect.width() - 48.0).clamp(280.0, 440.0), 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(15, 20, 32, 252))
                    .stroke(Stroke::new(1.8, theme.ps_cyan))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new("⏻  Launcher Kapatılsın mı?")
                        .font(egui::FontId::proportional(19.0))
                        .color(Color32::WHITE)
                        .strong(),
                );
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new("God of War Collection Launcher'dan çıkış yapmak istediğinize emin misiniz?")
                        .font(egui::FontId::proportional(13.0))
                        .color(theme.text_muted),
                );
                ui.add_space(18.0);

                ui.horizontal(|ui| {
                    let yes_focused = focus_yes == 0;
                    let yes_btn = Self::render_focus_button(
                        ui,
                        "✓ Evet, Kapat",
                        Color32::from_rgb(175, 35, 45),
                        yes_focused,
                        false,
                        Vec2::new(180.0, 38.0),
                        theme,
                    );
                    if yes_btn.clicked() {
                        audio.play_back();
                        *out_confirm_exit = true;
                        *open = false;
                    }

                    ui.add_space(12.0);
                    let no_focused = focus_yes == 1;
                    let no_btn = Self::render_focus_button(
                        ui,
                        &format!("✕ Hayır, Devam Et ({})", glyphs.cancel_icon),
                        Color32::from_rgb(24, 95, 165),
                        no_focused,
                        false,
                        Vec2::new(190.0, 38.0),
                        theme,
                    );
                    if no_btn.clicked() {
                        audio.play_back();
                        close_stay = true;
                    }
                });
            });

        if close_stay {
            *open = false;
        }
    }

    /// Render Settings Modal (with full direct editing & two-way sync for God of War 3)
    // =========================================================================
    // =========================================================================
    // =========================================================================
    // =========================================================================
    // MODERN CHATGPT-INSPIRED MINIMALIST DARK SETTINGS UI (EYE-FRIENDLY ZINC THEME)
    // =========================================================================

    fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
        let t = t.clamp(0.0, 1.0);
        Color32::from_rgb(
            (a.r() as f32 + (b.r() as f32 - a.r() as f32) * t) as u8,
            (a.g() as f32 + (b.g() as f32 - a.g() as f32) * t) as u8,
            (a.b() as f32 + (b.b() as f32 - a.b() as f32) * t) as u8,
        )
    }

    /// Modern Animated Pill Toggle Switch (ChatGPT / iOS / macOS style)
    pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
        let desired_size = Vec2::new(38.0, 20.0);
        let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, ""));

        if ui.is_rect_visible(rect) {
            let how_on = ui.ctx().animate_bool(response.id, *on);

            // ChatGPT style: Zinc-700 (#383842) when off, Emerald-600 (#10a37f) when on
            let off_bg = Color32::from_rgb(52, 52, 60);
            let on_bg = Color32::from_rgb(16, 163, 127); // ChatGPT emerald accent
            let bg_color = Self::lerp_color(off_bg, on_bg, how_on);

            let stroke_color = if response.hovered() {
                Color32::from_rgba_unmultiplied(255, 255, 255, 45)
            } else {
                Color32::from_rgba_unmultiplied(255, 255, 255, 18)
            };

            let painter = ui.painter();
            let radius = rect.height() * 0.5;
            painter.rect_filled(rect, CornerRadius::same(radius as u8), bg_color);
            painter.rect_stroke(rect, CornerRadius::same(radius as u8), Stroke::new(1.0, stroke_color), StrokeKind::Inside);

            // Sliding circular thumb
            let circle_radius = radius - 2.5;
            let left_center = rect.min.x + radius;
            let right_center = rect.max.x - radius;
            let center_x = left_center + (right_center - left_center) * how_on;
            let center = Pos2::new(center_x, rect.center().y);

            painter.circle_filled(center, circle_radius, Color32::WHITE);
        }
        response
    }

    /// Group Card Container (ChatGPT zinc-900 surface with subtle border)
    pub fn render_group_card<R>(ui: &mut egui::Ui, title: Option<&str>, add_contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
        if let Some(t) = title {
            ui.label(
                egui::RichText::new(t)
                    .color(Color32::from_rgb(165, 165, 178))
                    .font(egui::FontId::proportional(11.0))
                    .strong(),
            );
            ui.add_space(2.0);
        }
        let card_frame = egui::Frame::new()
            .fill(Color32::from_rgb(32, 32, 37)) // Zinc-900 surface #202025
            .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)))
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::symmetric(12, 9));

        let res = card_frame.show(ui, add_contents).inner;
        ui.add_space(7.0);
        res
    }

    /// Modern console-grade focusable button with cyan glow, icon indicator and auto-scrolling
    pub fn render_focus_button(
        ui: &mut egui::Ui,
        label: &str,
        default_color: Color32,
        is_focused: bool,
        is_selected: bool,
        min_size: Vec2,
        theme: &Ps4Theme,
    ) -> egui::Response {
        let fill = if is_focused {
            Color32::from_rgb(0, 130, 240)
        } else if is_selected {
            Color32::from_rgb(0, 100, 200)
        } else {
            default_color
        };

        let stroke = if is_focused {
            Stroke::new(2.5, Color32::from_rgb(0, 245, 255))
        } else if is_selected {
            Stroke::new(1.5, theme.ps_cyan)
        } else {
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30))
        };

        let display_text = if is_focused {
            format!("▶ {}", label)
        } else {
            label.to_string()
        };

        let btn = egui::Button::new(
            egui::RichText::new(display_text)
                .color(Color32::WHITE)
                .strong()
                .font(egui::FontId::proportional(13.0)),
        )
        .fill(fill)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(5))
        .min_size(min_size);

        let resp = ui.add(btn);
        if is_focused {
            resp.scroll_to_me(Some(egui::Align::Center));
        }
        resp
    }

    pub fn render_focus_toggle_row(
        ui: &mut egui::Ui,
        title: &str,
        description: &str,
        value: &mut bool,
        is_focused: bool,
    ) -> bool {
        let frame = if is_focused {
            egui::Frame::canvas(ui.style())
                .fill(Color32::from_rgba_unmultiplied(16, 50, 90, 180))
                .stroke(Stroke::new(2.0, Color32::from_rgb(0, 245, 255)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(8, 4))
        } else {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4))
        };

        let mut changed = false;
        let resp = frame.show(ui, |ui| {
            let prefix = if is_focused { "▶ " } else { "" };
            let title_text = format!("{}{}", prefix, title);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let available_w = (ui.available_width() - 48.0).max(120.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(available_w, 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(title_text)
                                    .color(if is_focused { Color32::WHITE } else { Color32::from_rgb(238, 238, 240) })
                                    .font(egui::FontId::proportional(12.0))
                                    .strong(),
                            );
                            if !description.is_empty() {
                                ui.label(
                                    egui::RichText::new(description)
                                        .color(if is_focused { Color32::from_rgb(200, 225, 255) } else { Color32::from_rgb(148, 148, 158) })
                                        .font(egui::FontId::proportional(10.5)),
                                );
                            }
                        });
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if Self::toggle_switch(ui, value).changed() {
                        changed = true;
                    }
                });
            });
        });

        if is_focused {
            resp.response.scroll_to_me(Some(egui::Align::Center));
        }
        changed
    }

    pub fn render_focus_slider_row(
        ui: &mut egui::Ui,
        title: &str,
        description: &str,
        val_label: &str,
        slider: egui::Slider,
        is_focused: bool,
    ) -> bool {
        let frame = if is_focused {
            egui::Frame::canvas(ui.style())
                .fill(Color32::from_rgba_unmultiplied(16, 50, 90, 180))
                .stroke(Stroke::new(2.0, Color32::from_rgb(0, 245, 255)))
                .corner_radius(CornerRadius::same(5))
                .inner_margin(egui::Margin::symmetric(8, 4))
        } else {
            egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4))
        };

        let mut changed = false;
        let resp = frame.show(ui, |ui| {
            let prefix = if is_focused { "▶ " } else { "" };
            let title_text = format!("{}{}", prefix, title);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let available_w = (ui.available_width() - 240.0).max(100.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(available_w, 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                egui::RichText::new(title_text)
                                    .color(if is_focused { Color32::WHITE } else { Color32::from_rgb(238, 238, 240) })
                                    .font(egui::FontId::proportional(12.0))
                                    .strong(),
                            );
                            if !description.is_empty() {
                                ui.label(
                                    egui::RichText::new(description)
                                        .color(if is_focused { Color32::from_rgb(200, 225, 255) } else { Color32::from_rgb(148, 148, 158) })
                                        .font(egui::FontId::proportional(10.5)),
                                );
                            }
                        });
                    },
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        egui::RichText::new(val_label)
                            .color(if is_focused { Color32::from_rgb(0, 245, 255) } else { Color32::from_rgb(170, 180, 200) })
                            .font(egui::FontId::monospace(12.0))
                            .strong(),
                    );
                    ui.add_space(8.0);
                    if ui.add(slider).changed() {
                        changed = true;
                    }
                });
            });
        });

        if is_focused {
            resp.response.scroll_to_me(Some(egui::Align::Center));
        }
        changed
    }

    pub fn get_hub_focus_name(
        game_id: &str,
        tab: usize,
        row: usize,
        col: usize,
        _gow3_cfg: &Option<(PathBuf, Gow3Config)>,
        _pcsx2_configs: &HashMap<String, crate::pcsx2_config::Pcsx2Config>,
        _ppsspp_configs: &HashMap<String, crate::ppsspp_config::PpssppConfig>,
        patches: &[crate::rpcs3_config::Rpcs3PatchItem],
        update_info: &Option<crate::rpcs3_config::GameUpdateInfo>,
    ) -> String {
        match tab {
            0 => match row {
                0 => "Oyunu Başlat / Dosya Seç (Ana Eylem)".into(),
                1 => {
                    if game_id == "gow3" {
                        match col {
                            0 => "Manuel EBOOT.BIN Seç".into(),
                            1 => "Otomatik Tara (CUSA01715)".into(),
                            2 => "Konumu Aç".into(),
                            3 => "Bağlantıyı Sıfırla".into(),
                            _ => "Dosya Eşleştirme".into(),
                        }
                    } else {
                        match col {
                            0 => "Oyunu Seç / Değiştir".into(),
                            1 => "Konumu Aç".into(),
                            2 => "Bağlantıyı Sıfırla".into(),
                            _ => "Dosya Eşleştirme".into(),
                        }
                    }
                }
                2 => {
                    if game_id == "gow3" {
                        match col {
                            0 => "GOW3 Launcher Seç (gow3-launcher)".into(),
                            1 => "Launcher Yolunu Sıfırla".into(),
                            _ => "GOW3 Launcher Seçimi".into(),
                        }
                    } else {
                        "⚡ Otomatik Donanım Profilini Uygula".into()
                    }
                }
                3 => "⚡ Otomatik Donanım Profilini Uygula".into(),
                _ => "Genel Ayar".into(),
            },
            1 => {
                if game_id == "gow3" {
                    match row {
                        0 => {
                            let res_list = ["480p", "720p", "800p", "1080p", "1440p", "4K"];
                            let cur = res_list.get(col).copied().unwrap_or("1080p");
                            format!("Çözünürlük: {} (◄ / ► ile Değiştir)", cur)
                        }
                        1 => {
                            let fps_list = ["30", "60", "120", "144", "165", "240"];
                            let cur = fps_list.get(col).copied().unwrap_or("60");
                            format!("Hedef FPS: {} FPS (◄ / ► ile Değiştir)", cur)
                        }
                        2 => {
                            let pre_list = ["Düşük", "Dengeli", "Yüksek", "Ultra"];
                            let cur = pre_list.get(col).copied().unwrap_or("Dengeli");
                            format!("Grafik Ön Ayarı: {} (◄ / ► ile Değiştir)", cur)
                        }
                        3 => "Dikey Senkronizasyon (V-Sync) [Enter ile Aç/Kapat]".into(),
                        4 => "AMD FidelityFX Super Resolution (FSR) [Enter ile Aç/Kapat]".into(),
                        5 => "Tam Ekran Modu [Enter ile Aç/Kapat]".into(),
                        6 => {
                            if col == 0 {
                                "Save ve Shader'ları İçe Aktar (Standalone Senkronizasyon)".into()
                            } else {
                                "Farklı Klasör Seç...".into()
                            }
                        }
                        7 => "Ses Efektleri (SFX) [Enter ile Aç/Kapat]".into(),
                        8 => "SFX Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        9 => "Müzik Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        _ => "Ayar".into(),
                    }
                } else if game_id == "gow1" || game_id == "gow2" {
                    match row {
                        0 => {
                            let mult = ["1x (Native PS2)", "2x (720p)", "3x (1080p FHD)", "4x (2K)", "5x (4K UHD)"];
                            let cur = mult.get(col).copied().unwrap_or("3x");
                            format!("Dahili Çözünürlük: {}", cur)
                        }
                        1 => {
                            let r = ["16:9", "4:3", "Auto 4:3/16:9"];
                            let cur = r.get(col).copied().unwrap_or("16:9");
                            format!("En-Boy Oranı: {}", cur)
                        }
                        2 => {
                            let r = ["Vulkan", "DirectX 11/12", "OpenGL"];
                            let cur = r.get(col).copied().unwrap_or("Vulkan");
                            format!("Grafik İşleyici: {}", cur)
                        }
                        3 => "FXAA Kenar Yumuşatma [Enter ile Aç/Kapat]".into(),
                        4 => {
                            let a = ["Kapalı", "2x", "4x", "8x", "16x"];
                            let cur = a.get(col).copied().unwrap_or("16x");
                            format!("Eşyönsüz Filtreleme: {}", cur)
                        }
                        5 => "Dikey Senkronizasyon (V-Sync) [Enter ile Aç/Kapat]".into(),
                        6 => "Tam Ekran Modu [Enter ile Aç/Kapat]".into(),
                        7 => "Ses Efektleri (SFX) [Enter ile Aç/Kapat]".into(),
                        8 => "SFX Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        9 => "Müzik Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        _ => "PCSX2 Ayarı".into(),
                    }
                } else if game_id == "gow_coo" || game_id == "gow_gos" {
                    match row {
                        0 => format!("Dahili Çözünürlük: {}x PSP (◄ / ►)", col + 1),
                        1 => if col == 0 { "Grafik Backend: Vulkan".into() } else { "Grafik Backend: OpenGL".into() },
                        2 => "Dikey Senkronizasyon (V-Sync) [Enter ile Aç/Kapat]".into(),
                        3 => "Düşük Gecikmeli Sunum [Enter ile Aç/Kapat]".into(),
                        4 => "16:9 Ekran Kırpma [Enter ile Aç/Kapat]".into(),
                        5 => "Tam Ekran Modu [Enter ile Aç/Kapat]".into(),
                        6 => "Ses Efektleri (SFX) [Enter ile Aç/Kapat]".into(),
                        7 => "SFX Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        8 => "Müzik Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        _ => "PPSSPP Ayarı".into(),
                    }
                } else if game_id == "gow_a" {
                    match row {
                        0 => "Tam Ekran Modu [Enter ile Aç/Kapat]".into(),
                        1 => "Ses Efektleri (SFX) [Enter ile Aç/Kapat]".into(),
                        2 => "SFX Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        3 => "Müzik Ses Düzeyi (◄ / ► ile %5 Ayarla)".into(),
                        _ => "Ayar".into(),
                    }
                } else {
                    "Ayar".into()
                }
            }
            2 => {
                if game_id == "gow_a" {
                    match row {
                        0 => if col == 0 { "SPU Blok Boyutu: Mega (Önerilen)".into() } else { "SPU Blok Boyutu: Safe".into() },
                        1 => format!("SPU Threads: {} (◄ / ►)", if col == 0 { "Auto".into() } else { col.to_string() }),
                        2 => "SPU Döngü Algılama (Loop Detection) [Enter]".into(),
                        3 => {
                            let s = ["100% (720p)", "150% (1080p)", "200% (2K)", "300% (4K)"];
                            let cur = s.get(col).copied().unwrap_or("150%");
                            format!("Çözünürlük Ölçeği: {}", cur)
                        }
                        4 => {
                            let th = ["16x16", "128x128", "512x512"];
                            let cur = th.get(col).copied().unwrap_or("16x16");
                            format!("Ölçek Eşiği: {}", cur)
                        }
                        5 => {
                            let m = ["Adaptive", "On", "Off"];
                            let cur = m.get(col).copied().unwrap_or("On");
                            format!("VSync Modu: {}", cur)
                        }
                        6 => {
                            let z = ["Relaxed", "Approximate", "Precise"];
                            let cur = z.get(col).copied().unwrap_or("Relaxed");
                            format!("ZCULL Doğruluğu: {}", cur)
                        }
                        7 => "Çok İş Parçacıklı RSX (Multithreaded) [Enter]".into(),
                        8 => "Write Color Buffers (WCB) [Enter]".into(),
                        9 => {
                            let d = ["20 µs", "120 µs", "200 µs"];
                            let cur = d.get(col).copied().unwrap_or("20 µs");
                            format!("Sürücü Uyandırma Gecikmesi: {}", cur)
                        }
                        10 => if col == 0 { "VBlank Frekansı: 60 Hz".into() } else { "VBlank Frekansı: 120 Hz".into() },
                        11 => "💾 RPCS3 Yapılandırmasını Kaydet [Enter / ✕]".into(),
                        _ => "RPCS3 Ayarı".into(),
                    }
                } else {
                    "Ayar".into()
                }
            }
            3 => {
                if game_id == "gow_a" {
                    if let Some(p) = patches.get(row) {
                        format!("Yama: {} ({}) [Enter ile Aç/Kapat]", p.title, if p.enabled { "Açık" } else { "Kapalı" })
                    } else {
                        "Yama Seçimi".into()
                    }
                } else {
                    "Ayar".into()
                }
            }
            4 => {
                if game_id == "gow_a" {
                    if row == 0 {
                        "⟳ PlayStation Resmi Sunucularından Güncellemeleri Denetle".into()
                    } else if let Some(info) = update_info {
                        if let Some(pkg) = info.packages.get(row.saturating_sub(1)) {
                            format!("Güncelleme Paketi: v{} ({:.1} MB) [Enter ile İndir & Kur]", pkg.version, pkg.size_mb)
                        } else {
                            "Güncelleme Paketi".into()
                        }
                    } else {
                        "Güncellemeler".into()
                    }
                } else {
                    "Ayar".into()
                }
            }
            _ => "Ayar".into(),
        }
    }

    /// Row with setting title, helper description on the left, and toggle switch on the right
    pub fn render_toggle_row(
        ui: &mut egui::Ui,
        title: &str,
        description: &str,
        value: &mut bool,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let available_w = (ui.available_width() - 48.0).max(120.0);
            ui.allocate_ui_with_layout(
                Vec2::new(available_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(title)
                                .color(Color32::from_rgb(238, 238, 240))
                                .font(egui::FontId::proportional(12.0))
                                .strong(),
                        );
                        if !description.is_empty() {
                            ui.label(
                                egui::RichText::new(description)
                                    .color(Color32::from_rgb(148, 148, 158))
                                    .font(egui::FontId::proportional(10.5)),
                            );
                        }
                    });
                },
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if Self::toggle_switch(ui, value).changed() {
                    changed = true;
                }
            });
        });
        changed
    }

    /// Row with slider and current value badge
    pub fn render_slider_row(
        ui: &mut egui::Ui,
        title: &str,
        description: &str,
        val_label: &str,
        slider: egui::Slider,
    ) -> bool {
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let available_w = (ui.available_width() - 190.0).max(120.0);
            ui.allocate_ui_with_layout(
                Vec2::new(available_w, 20.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(title)
                                .color(Color32::from_rgb(238, 238, 240))
                                .font(egui::FontId::proportional(12.0))
                                .strong(),
                        );
                        if !description.is_empty() {
                            ui.label(
                                egui::RichText::new(description)
                                    .color(Color32::from_rgb(148, 148, 158))
                                    .font(egui::FontId::proportional(10.5)),
                            );
                        }
                    });
                },
            );

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let badge_bg = Color32::from_rgb(46, 46, 54);
                let badge_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20));
                egui::Frame::new()
                    .fill(badge_bg)
                    .stroke(badge_stroke)
                    .corner_radius(CornerRadius::same(5))
                    .inner_margin(egui::Margin::symmetric(7, 2))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(val_label)
                                .color(Color32::from_rgb(220, 220, 230))
                                .font(egui::FontId::proportional(10.5))
                                .strong(),
                        );
                    });

                ui.add_space(4.0);
                if ui.add(slider.show_value(false)).changed() {
                    changed = true;
                }
            });
        });
        changed
    }

    /// Separator line inside group cards
    pub fn render_card_separator(ui: &mut egui::Ui) {
        ui.add_space(4.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
        ui.painter().line_segment(
            [rect.left_center(), rect.right_center()],
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
        );
        ui.add_space(4.0);
    }

    /// Gamepad and controller prompt selector group
    pub fn render_gamepad_settings_group(
        ui: &mut egui::Ui,
        config: &mut LauncherConfig,
        gamepad: &mut crate::gamepad::GamepadManager,
    ) {
        Self::render_group_card(ui, Some("GİRDİ VE GAMEPAD AYARLARI (CONTROLLER PROMPTS)"), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Bağlı Gamepad:").strong().color(Color32::from_rgb(238, 238, 240)));
                let pad_name = gamepad.connected_name.as_deref().unwrap_or("Bağlı Gamepad Algılanmadı (Klavye & Fare Aktif)");
                let col = if gamepad.connected_name.is_some() {
                    Color32::from_rgb(0, 230, 140)
                } else {
                    Color32::from_rgb(160, 160, 172)
                };
                ui.label(egui::RichText::new(pad_name).color(col));
            });

            Self::render_card_separator(ui);

            ui.vertical(|ui| {
                ui.label(egui::RichText::new("Tuş İkonu / Prompt Modu").strong().color(Color32::from_rgb(238, 238, 240)));
                ui.label(
                    egui::RichText::new("Arayüzde gösterilecek gamepad ve kontrol tuşu ikonlarını belirleyin")
                        .font(egui::FontId::proportional(10.5))
                        .color(Color32::from_rgb(148, 148, 158)),
                );
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    let modes = [
                        (crate::gamepad::ControllerPromptMode::Auto, "🎯 Otomatik Algıla"),
                        (crate::gamepad::ControllerPromptMode::PlayStation, "🎮 PlayStation (✕ ○ △ □)"),
                        (crate::gamepad::ControllerPromptMode::Xbox, "🕹 Xbox (A B Y X)"),
                        (crate::gamepad::ControllerPromptMode::Keyboard, "⌨ Klavye & Fare"),
                    ];
                    for (m, lbl) in modes {
                        let is_sel = config.controller_prompt_mode == m;
                        let btn = egui::Button::new(
                            egui::RichText::new(lbl)
                                .color(if is_sel { Color32::WHITE } else { Color32::from_rgb(170, 170, 180) })
                                .font(egui::FontId::proportional(11.0)),
                        )
                        .fill(if is_sel { Color32::from_rgb(0, 120, 215) } else { Color32::from_rgb(32, 32, 40) })
                        .stroke(if is_sel { Stroke::new(1.2, Color32::from_rgb(0, 215, 255)) } else { Stroke::new(1.0, Color32::from_rgb(50, 50, 60)) })
                        .corner_radius(CornerRadius::same(6));

                        if ui.add(btn).clicked() {
                            config.controller_prompt_mode = m;
                            gamepad.prompt_mode = m;
                        }
                    }
                });
            });

            if let Some(ref btn) = gamepad.last_button_pressed {
                Self::render_card_separator(ui);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Son Algılanan Tuş:")
                            .font(egui::FontId::proportional(10.5))
                            .color(Color32::from_rgb(148, 148, 158)),
                    );
                    ui.label(
                        egui::RichText::new(btn)
                            .strong()
                            .font(egui::FontId::proportional(10.5))
                            .color(Color32::from_rgb(0, 230, 255)),
                    );
                });
            }
        });
    }

    /// Render Modern ChatGPT-Style Settings Modal
    pub fn render_settings_modal(
        ctx: &egui::Context,
        open: &mut bool,
        settings_tab: &mut usize,
        config: &mut LauncherConfig,
        gow3_config: &mut Option<(PathBuf, Gow3Config)>,
        pcsx2_configs: &mut HashMap<String, crate::pcsx2_config::Pcsx2Config>,
        ppsspp_configs: &mut HashMap<String, crate::ppsspp_config::PpssppConfig>,
        gamepad: &mut crate::gamepad::GamepadManager,
        current_game: &GameItem,
        base_dir: &Path,
        audio: &mut AudioEngine,
        _theme: &Ps4Theme,
        import_source_path: &mut Option<PathBuf>,
        import_in_progress: &mut bool,
        import_rx: &mut Option<std::sync::mpsc::Receiver<Result<(usize, usize), String>>>,
        status_msg: &mut Option<(String, bool)>,
    ) {
        if !*open {
            return;
        }

        let mut should_close = false;
        let is_gow3 = current_game.id == "gow3";
        let is_ps2 = current_game.platform == crate::game::Platform::PS2;
        let is_psp = current_game.platform == crate::game::Platform::PSP;

        // Modern Minimalist Window Dimensions (clamped safely to smaller windowed screens)
        let screen_rect = ctx.content_rect();
        let modal_w = 740.0_f32.min((screen_rect.width() - 32.0).max(460.0));
        let modal_h = 560.0_f32.min((screen_rect.height() - 32.0).max(360.0));
        let sidebar_w = if modal_w < 600.0 { 135.0 } else { 165.0 };
        let content_w = (modal_w - sidebar_w).max(260.0);
        let body_h = (modal_h - 95.0).max(240.0);

        let window_frame = egui::Frame::new()
            .fill(Color32::from_rgb(22, 22, 26)) // Zinc-950 #16161a
            .stroke(Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 22)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(0));

        egui::Window::new("##modern_chatgpt_settings_modal")
            .title_bar(false) // Custom ChatGPT header (NO "PlayStation 4" text anywhere)
            .open(open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([modal_w, modal_h])
            .frame(window_frame)
            .show(ctx, |ui| {
                // Ensure GOW3 config is loaded if needed
                if is_gow3 && gow3_config.is_none() {
                    let (d, c) = Gow3Config::locate_and_load(base_dir);
                    *gow3_config = d.map(|dir| (dir, c));
                }

                ui.spacing_mut().item_spacing = Vec2::ZERO;

                // =============================================================
                // 1. TOP HEADER (ChatGPT style clean title & close button)
                // =============================================================
                egui::Frame::new()
                    .fill(Color32::from_rgb(26, 26, 31))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)))
                    .corner_radius(CornerRadius { nw: 12, ne: 12, sw: 0, se: 0 })
                    .inner_margin(egui::Margin::symmetric(16, 11))
                    .show(ui, |ui| {
                        ui.set_width(modal_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(if is_gow3 {
                                    "⚙ Ayarlar — God of War III Remastered"
                                } else if is_psp {
                                    "⚙ Ayarlar — PPSSPP Emülatör Yapılandırması"
                                } else if is_ps2 {
                                    "⚙ Ayarlar — PCSX2 Emülatör Yapılandırması"
                                } else {
                                    "⚙ Ayarlar — Genel Yapılandırma"
                                })
                                .color(Color32::from_rgb(240, 240, 245))
                                .font(egui::FontId::proportional(14.0))
                                .strong(),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let close_btn = egui::Button::new(
                                    egui::RichText::new("✕")
                                        .color(Color32::from_rgb(170, 170, 180))
                                        .font(egui::FontId::proportional(12.5)),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(24.0, 22.0));

                                if ui.add(close_btn).clicked() {
                                    audio.play_back();
                                    should_close = true;
                                }
                            });
                        });
                    });

                // =============================================================
                // 2. MAIN BODY (Sidebar on Left + Content Panel on Right)
                // =============================================================
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;

                    // ---------------------------------------------------------
                    // A. LEFT SIDEBAR (Width: 160px)
                    // ---------------------------------------------------------
                    ui.allocate_ui_with_layout(
                        Vec2::new(sidebar_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(19, 19, 23))
                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12)))
                                .inner_margin(egui::Margin::symmetric(8, 10))
                                .show(ui, |ui| {
                                    ui.set_width(sidebar_w - 16.0);
                                    ui.set_height(body_h - 20.0);

                                    ui.vertical(|ui| {
                                        ui.label(
                                            egui::RichText::new("KATEGORİLER")
                                                .color(Color32::from_rgb(130, 130, 142))
                                                .font(egui::FontId::proportional(10.0))
                                                .strong(),
                                        );
                                        ui.add_space(6.0);

                                        let tabs = if is_gow3 {
                                            vec![
                                                (0, "⚡", "Genel & Başlatıcı"),
                                                (1, "🎮", "Grafik & Ekran"),
                                                (2, "🚀", "Motor & FPS"),
                                                (3, "🧠", "Bellek & Sistem"),
                                                (4, "🕹️", "Girdi & Kontrolcü"),
                                                (5, "🔊", "Ses & Müzik"),
                                            ]
                                        } else if is_psp {
                                            vec![
                                                (0, "⚡", "Genel & Profil"),
                                                (1, "🎮", "Grafik & Çözünürlük"),
                                                (2, "🚀", "Gelişmiş PPSSPP"),
                                                (3, "🕹️", "Kontroller (PPSSPP)"),
                                                (4, "🎨", "Doku Değiştirme (HD)"),
                                                (5, "🔊", "Ses & Müzik"),
                                            ]
                                        } else if is_ps2 {
                                            vec![
                                                (0, "⚡", "Genel & Profil"),
                                                (1, "🎮", "Grafik & Renderer"),
                                                (2, "🚀", "Gelişmiş PCSX2"),
                                                (3, "🎨", "Doku Değiştirme (HD)"),
                                                (4, "🔊", "Ses & Müzik"),
                                            ]
                                        } else {
                                            vec![
                                                (0, "⚡", "Genel & Profil"),
                                                (1, "🎮", "Emülatör & Yollar"),
                                                (2, "🔊", "Ses & Müzik"),
                                            ]
                                        };

                                        for (tab_idx, icon, title) in tabs {
                                            let is_selected = *settings_tab == tab_idx;
                                            let bg = if is_selected {
                                                Color32::from_rgb(38, 38, 46)
                                            } else {
                                                Color32::TRANSPARENT
                                            };
                                            let text_color = if is_selected {
                                                Color32::WHITE
                                            } else {
                                                Color32::from_rgb(160, 160, 172)
                                            };

                                            let btn = egui::Button::new(
                                                egui::RichText::new(format!("{}  {}", icon, title))
                                                    .color(text_color)
                                                    .font(egui::FontId::proportional(11.5))
                                                    .strong(),
                                            )
                                            .fill(bg)
                                            .stroke(if is_selected {
                                                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22))
                                            } else {
                                                Stroke::NONE
                                            })
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(Vec2::new(sidebar_w - 20.0, 30.0));

                                            if ui.add(btn).clicked() {
                                                if *settings_tab != tab_idx {
                                                    *settings_tab = tab_idx;
                                                    audio.play_nav();
                                                }
                                            }
                                            ui.add_space(2.0);
                                        }
                                    });
                                });
                        },
                    );

                    // ---------------------------------------------------------
                    // B. RIGHT CONTENT PANEL (Width: Remaining 540px)
                    // ---------------------------------------------------------
                    ui.allocate_ui_with_layout(
                        Vec2::new(content_w, body_h),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(22, 22, 26))
                                .inner_margin(egui::Margin::symmetric(14, 10))
                                .show(ui, |ui| {
                                    ui.set_width(content_w - 28.0);
                                    ui.set_height(body_h - 20.0);

                                    egui::ScrollArea::vertical()
                                        .max_height(body_h - 24.0)
                                        .auto_shrink([false, false])
                                        .show(ui, |ui| {
                                            if is_gow3 {
                                                if let Some((gow3_dir, gow3_cfg)) = gow3_config {
                                                    match *settings_tab {
                                                        0 => {
                                                            // TAB 0: GENEL & BAŞLATICI
                                                            ui.heading(egui::RichText::new("Genel ve Başlatıcı Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("Kullanıcı profili ve God of War III Remastered dosya yollarını yönetin.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("KULLANICI VE PROFİL"), |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.vertical(|ui| {
                                                                        ui.label(egui::RichText::new("Profil Adı").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                        ui.label(egui::RichText::new("Arayüzde ve bildirimlerde görüntülenen adınız").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                    });
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        ui.add(egui::TextEdit::singleline(&mut config.user_profile_name).desired_width(160.0));
                                                                    });
                                                                });
                                                            });

                                                            Self::render_gamepad_settings_group(ui, config, gamepad);

                                                            Self::render_group_card(ui, Some("GOW3 DİZİN VE BAŞLATICI DOSYALARI"), |ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("Oyun Klasörü (CUSA01715)").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("God of War III PS4 oyun dosyalarının bulunduğu ana klasör").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                    ui.add_space(3.0);
                                                                    ui.horizontal(|ui| {
                                                                        ui.add(egui::TextEdit::singleline(&mut gow3_cfg.game_dir).desired_width(380.0));
                                                                        if ui.button("📁 Gözat...").clicked() {
                                                                            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                                                                                gow3_cfg.game_dir = folder.to_string_lossy().to_string();
                                                                            }
                                                                        }
                                                                    });
                                                                });

                                                                Self::render_card_separator(ui);

                                                                let game_id = current_game.id.to_string();
                                                                let hub_cfg = config.games.entry(game_id).or_default();
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("Harici GOW3 Launcher Yolu").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("Harici launcher betiği veya çalıştırılabilir dosya konumu").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                    ui.add_space(3.0);
                                                                    ui.horizontal(|ui| {
                                                                        ui.add(egui::TextEdit::singleline(&mut hub_cfg.game_path).desired_width(380.0));
                                                                        if ui.button("📁 Seç...").clicked() {
                                                                            if let Some(file) = rfd::FileDialog::new().pick_file() {
                                                                                hub_cfg.game_path = file.to_string_lossy().to_string();
                                                                            }
                                                                        }
                                                                    });
                                                                });

                                                                Self::render_card_separator(ui);

                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new("Hedef Senkronizasyon:").strong().color(Color32::from_rgb(16, 163, 127)));
                                                                    ui.label(
                                                                        egui::RichText::new(format!("{}/launcher_config.json & gow3.ini", gow3_dir.display()))
                                                                            .color(Color32::from_rgb(160, 160, 170))
                                                                            .font(egui::FontId::proportional(10.5)),
                                                                    );
                                                                });
                                                            });

                                                            Self::render_gow3_import_card(
                                                                ui,
                                                                gow3_dir,
                                                                import_source_path,
                                                                import_in_progress,
                                                                import_rx,
                                                                audio,
                                                                status_msg,
                                                                false,
                                                                0,
                                                                _theme,
                                                            );
                                                        }
                                                        1 => {
                                                            // TAB 1: GRAFİK & EKRAN
                                                            ui.heading(egui::RichText::new("Grafik ve Görüntü Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("Çözünürlük, FSR keskinleştirme ve görüntü modlarını yapılandırın.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("HIZLI GRAFİK ÖNAYARLARI (PRESETS)"), |ui| {
                                                                ui.label(egui::RichText::new("Donanım seviyenize göre tek tıkla optimize profil uygulayın.").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(4.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                                    let presets = [
                                                                        ("Balanced", "Balanced (1080p)"),
                                                                        ("Ultra", "Ultra (1440p)"),
                                                                        ("Low", "Low (720p)"),
                                                                        ("SteamDeck", "Deck (800p)"),
                                                                        ("UltraLow", "UltraLow"),
                                                                    ];
                                                                    for (key, label) in presets {
                                                                        let selected = gow3_cfg.graphic_preset == key;
                                                                        let btn = egui::Button::new(
                                                                            egui::RichText::new(label)
                                                                                .color(if selected { Color32::WHITE } else { Color32::from_rgb(160, 160, 172) })
                                                                                .font(egui::FontId::proportional(11.0))
                                                                                .strong(),
                                                                        )
                                                                        .fill(if selected { Color32::from_rgb(16, 163, 127) } else { Color32::from_rgb(38, 38, 46) })
                                                                        .stroke(Stroke::new(1.0, if selected { Color32::from_rgb(16, 163, 127) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 18) }))
                                                                        .corner_radius(CornerRadius::same(5));

                                                                        if ui.add(btn).clicked() {
                                                                            gow3_cfg.apply_preset(key);
                                                                            audio.play_confirm();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_group_card(ui, Some("ÇÖZÜNÜRLÜK VE EKRAN MODU"), |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.vertical(|ui| {
                                                                        ui.label(egui::RichText::new("Render Çözünürlüğü").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                        ui.label(egui::RichText::new("Oyun motorunun dahili sahne işleme çözünürlüğü").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                    });
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        egui::ComboBox::from_id_salt("gow3_render_res")
                                                                            .selected_text(egui::RichText::new(&gow3_cfg.render_resolution).color(Color32::WHITE))
                                                                            .show_ui(ui, |ui| {
                                                                                let res_options = ["native", "480p", "720p", "800p", "1080p", "1440p", "1800p", "4K"];
                                                                                for res in res_options {
                                                                                    ui.selectable_value(&mut gow3_cfg.render_resolution, res.to_string(), res);
                                                                                }
                                                                            });
                                                                    });
                                                                });

                                                                Self::render_card_separator(ui);

                                                                ui.horizontal(|ui| {
                                                                    ui.vertical(|ui| {
                                                                        ui.label(egui::RichText::new("Ekran Görüntüleme Modu").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                        ui.label(egui::RichText::new("Kenarlıksız tam ekran veya pencereli çalışma şekli").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                    });
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        egui::ComboBox::from_id_salt("gow3_display_mode")
                                                                            .selected_text(egui::RichText::new(&gow3_cfg.display_mode).color(Color32::WHITE))
                                                                            .show_ui(ui, |ui| {
                                                                                let modes = ["Borderless", "Fullscreen", "Windowed"];
                                                                                for m in modes {
                                                                                    ui.selectable_value(&mut gow3_cfg.display_mode, m.to_string(), m);
                                                                                }
                                                                            });
                                                                    });
                                                                });
                                                            });

                                                            Self::render_group_card(ui, Some("GÖRÜNTÜ İŞLEME VE EFEKTLER"), |ui| {
                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "AMD FidelityFX FSR 1.0 & RCAS",
                                                                    "Düşük çözünürlüğü akıllı keskinleştirme ile yükselterek netlik kazandırır",
                                                                    &mut gow3_cfg.fsr_enabled,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Dikey Senkronizasyon (V-Sync)",
                                                                    "Ekran yırtılmalarını önler ve FPS hızını monitör frekansına eşitler",
                                                                    &mut gow3_cfg.vsync,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Hareket Bulanıklığını Kapat (Disable Motion Blur)",
                                                                    "Kamera dönüşlerindeki bulanıklığı kapatır",
                                                                    &mut gow3_cfg.disable_motion_blur,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Alan Derinliğini Kapat (Disable Depth of Field)",
                                                                    "Uzak nesnelerin bulanıklaşmasını kapatır",
                                                                    &mut gow3_cfg.disable_dof,
                                                                );
                                                            });
                                                        }
                                                        2 => {
                                                            // TAB 2: MOTOR & FPS
                                                            ui.heading(egui::RichText::new("Motor ve Performans Yamaları").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("FPS hedefi, Delta-Time senkronizasyonu ve Vulkan optimizasyonları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("KARE HIZI VE HEDEF FPS"), |ui| {
                                                                ui.label(egui::RichText::new("Oyun motorunun çalışacağı hedef FPS sınırını belirleyin.").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(4.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                                    let fps_targets = [30, 60, 90, 120, 144];
                                                                    for fps in fps_targets {
                                                                        let is_active = gow3_cfg.target_fps == fps;
                                                                        let btn = egui::Button::new(
                                                                            egui::RichText::new(format!("{} FPS", fps))
                                                                                .color(if is_active { Color32::WHITE } else { Color32::from_rgb(160, 160, 172) })
                                                                                .font(egui::FontId::proportional(11.0))
                                                                                .strong(),
                                                                        )
                                                                        .fill(if is_active { Color32::from_rgb(16, 163, 127) } else { Color32::from_rgb(38, 38, 46) })
                                                                        .stroke(Stroke::new(1.0, if is_active { Color32::from_rgb(16, 163, 127) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 18) }))
                                                                        .corner_radius(CornerRadius::same(5));

                                                                        if ui.add(btn).clicked() {
                                                                            gow3_cfg.target_fps = fps;
                                                                            audio.play_confirm();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_group_card(ui, Some("OPTİMİZASYON YAMALARI"), |ui| {
                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Delta-Time FPS Senkronizasyon Yaması",
                                                                    "60 FPS üzerindeki hızlarda oyun fiziğinin hızlanmasını önler",
                                                                    &mut gow3_cfg.patch_delta_time,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Vulkan Readback Yaması",
                                                                    "Vulkan grafik katmanı bellek geri okuma performansını optimize eder",
                                                                    &mut gow3_cfg.patch_readbacks,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Eşzamansız Readback (Async Readbacks)",
                                                                    "Grafik işlemlerinin CPU-GPU senkronizasyon takılmalarını azaltır",
                                                                    &mut gow3_cfg.async_readbacks,
                                                                );

                                                                #[cfg(not(windows))]
                                                                {
                                                                    Self::render_card_separator(ui);
                                                                    Self::render_toggle_row(
                                                                        ui,
                                                                        "Feral GameMode Optimizasyonu",
                                                                        "Linux çekirdek işlemci yöneticisini ve GPU modunu maksimuma çeker",
                                                                        &mut gow3_cfg.use_gamemode,
                                                                    );
                                                                }

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Gölgelendiricileri Arka Planda Derle",
                                                                    "Shader derleme takılmalarını önlemek için asenkron derlemeyi etkinleştirir",
                                                                    &mut gow3_cfg.launch_while_compiling_shaders,
                                                                );
                                                            });
                                                        }
                                                        3 => {
                                                            // TAB 3: BELLEK & SİSTEM
                                                            ui.heading(egui::RichText::new("Bellek Havuzları ve Sistem").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("VRAM bütçesi, dinamik bellek havuzu ve oynanış kolaylıkları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("BELLEK HAVUZLARI"), |ui| {
                                                                let vram_label = format!("{} MB", gow3_cfg.vram_gc_budget_mb);
                                                                Self::render_slider_row(
                                                                    ui,
                                                                    "VRAM GC Bütçesi (MB)",
                                                                    "Ekran kartı bellek çöp toplayıcısının tetikleneceği bellek eşiği",
                                                                    &vram_label,
                                                                    egui::Slider::new(&mut gow3_cfg.vram_gc_budget_mb, 2048..=12288).step_by(1024.0),
                                                                );

                                                                Self::render_card_separator(ui);

                                                                let dmem_label = format!("{} MB", gow3_cfg.dmem_mb);
                                                                Self::render_slider_row(
                                                                    ui,
                                                                    "DMEM Bellek Havuz Boyutu (MB)",
                                                                    "Oyun motoru dinamik ana bellek havuzu kapasitesi",
                                                                    &dmem_label,
                                                                    egui::Slider::new(&mut gow3_cfg.dmem_mb, 4096..=16384).step_by(1024.0),
                                                                );
                                                            });

                                                            Self::render_group_card(ui, Some("OYNANIŞ KOLAYLIKLARI"), |ui| {
                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "✕ Tuşu ile Ara Sahneleri Atla (Skip Cinematics)",
                                                                    "Tanıtım ve hikaye ara sahnelerini tek tuşla geçebilmeyi sağlar",
                                                                    &mut gow3_cfg.skip_cinematics,
                                                                );
                                                            });
                                                        }
                                                        4 => {
                                                            // TAB 4: GİRDİ & KONTROLCÜ
                                                            ui.heading(egui::RichText::new("Kontrolcü ve Girdi Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("Analog ölü bölgeleri (deadzone) ve pencere odak davranışları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("ANALOG ÖLÜ BÖLGELERİ (DEADZONE)"), |ui| {
                                                                let left_label = format!("{}", gow3_cfg.deadzone_left);
                                                                Self::render_slider_row(
                                                                    ui,
                                                                    "Sol Analog Ölü Bölge",
                                                                    "Karakter hareket çubuğundaki drift tolerans eşiği",
                                                                    &left_label,
                                                                    egui::Slider::new(&mut gow3_cfg.deadzone_left, 0..=10),
                                                                );

                                                                Self::render_card_separator(ui);

                                                                let right_label = format!("{}", gow3_cfg.deadzone_right);
                                                                Self::render_slider_row(
                                                                    ui,
                                                                    "Sağ Analog Ölü Bölge",
                                                                    "Kamera dönüş çubuğundaki drift tolerans eşiği",
                                                                    &right_label,
                                                                    egui::Slider::new(&mut gow3_cfg.deadzone_right, 0..=10),
                                                                );
                                                            });

                                                            Self::render_group_card(ui, Some("GİRDİ VE ENTEGRASYONLAR"), |ui| {
                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Oyun Sırasında Fare İmlecini Gizle",
                                                                    "Oyun penceresi odaktayken fare imlecini görünmez yapar",
                                                                    &mut gow3_cfg.hide_mouse_cursor,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Arka Planda Kontrolcü Girişi (Background Input)",
                                                                    "Pencere odağı kaybolduğunda da kontrolleri kabul eder",
                                                                    &mut gow3_cfg.background_controller_input,
                                                                );

                                                                Self::render_card_separator(ui);

                                                                Self::render_toggle_row(
                                                                    ui,
                                                                    "Discord Rich Presence",
                                                                    "Discord profilinizde oynadığınız oyunu ve süreyi dinamik olarak gösterir",
                                                                    &mut gow3_cfg.discord_rpc_enabled,
                                                                );
                                                            });
                                                        }
                                                        _ => {
                                                            // TAB 5: SES & MÜZİK
                                                            ui.heading(egui::RichText::new("Ses ve Müzik Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                            ui.label(egui::RichText::new("Arayüz arka plan müziği ve tok SFX ses efektleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                            ui.add_space(5.0);

                                                            Self::render_group_card(ui, Some("ARKA PLAN MÜZİĞİ (BGM)"), |ui| {
                                                                if Self::render_toggle_row(
                                                                    ui,
                                                                    "Arka Plan Müziği",
                                                                    "Hub arayüzünde çalan sakin PlayStation arka plan müziği",
                                                                    &mut config.music_enabled,
                                                                ) {
                                                                    audio.set_music_enabled(config.music_enabled);
                                                                }

                                                                if config.music_enabled {
                                                                    Self::render_card_separator(ui);
                                                                    let vol_label = format!("{}%", (config.music_volume * 100.0) as u32);
                                                                    if Self::render_slider_row(
                                                                        ui,
                                                                        "Müzik Ses Seviyesi",
                                                                        "Arka plan müziğinin genel ses şiddeti",
                                                                        &vol_label,
                                                                        egui::Slider::new(&mut config.music_volume, 0.0..=1.0),
                                                                    ) {
                                                                        audio.set_music_volume(config.music_volume);
                                                                    }
                                                                }
                                                            });

                                                            Self::render_group_card(ui, Some("ARAYÜZ SES EFEKTLERİ (SFX)"), |ui| {
                                                                if Self::render_toggle_row(
                                                                    ui,
                                                                    "Tok Arayüz Ses Efektleri (SFX)",
                                                                    "Menü geçişlerinde ve onaylarda çalan yumuşak akustik sesler",
                                                                    &mut config.sound_effects_enabled,
                                                                ) {
                                                                    audio.sfx_enabled = config.sound_effects_enabled;
                                                                }

                                                                if config.sound_effects_enabled {
                                                                    Self::render_card_separator(ui);
                                                                    let sfx_label = format!("{}%", (config.sfx_volume * 100.0) as u32);
                                                                    if Self::render_slider_row(
                                                                        ui,
                                                                        "SFX Ses Seviyesi",
                                                                        "Arayüz ses efektlerinin desibel şiddeti",
                                                                        &sfx_label,
                                                                        egui::Slider::new(&mut config.sfx_volume, 0.0..=1.0),
                                                                    ) {
                                                                        audio.sfx_volume = config.sfx_volume;
                                                                    }
                                                                }
                                                            });
                                                        }
                                                    }
                                                } else {
                                                    ui.label("GOW3 yapılandırma dizini bulunamadı. Lütfen ../launcher_config.json konumunu kontrol edin.");
                                                }
                                            } else if is_psp {
                                                // PPSSPP FULL INTEGRATION MODAL
                                                let p_cfg = ppsspp_configs.entry(current_game.id.to_string()).or_default();
                                                let game_id = current_game.id.to_string();

                                                match *settings_tab {
                                                    0 => {
                                                        ui.heading(egui::RichText::new(format!("Genel & Profil: {}", current_game.title)).color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Kullanıcı profili ve PPSSPP dosya yolları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("KULLANICI VE PROFİL"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("Profil Adı").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("Arayüzde ve kayıtlarda görüntülenen kullanıcı adınız").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                });
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut config.user_profile_name).desired_width(160.0));
                                                                });
                                                            });
                                                        });

                                                        Self::render_gamepad_settings_group(ui, config, gamepad);

                                                        let cfg = config.games.entry(game_id).or_default();
                                                        Self::render_group_card(ui, Some("PPSSPP VE OYUN DOSYA YOLLARI"), |ui| {
                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Oyun Dosya Yolu (ISO)").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new("God of War PSP ISO dosyasının tam konumu").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut cfg.game_path).desired_width(380.0));
                                                                    if ui.button("📁 Gözat...").clicked() {
                                                                        if let Some(file) = rfd::FileDialog::new().add_filter("PSP ISO", &["iso", "cso"]).pick_file() {
                                                                            cfg.game_path = file.to_string_lossy().to_string();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("PPSSPP Emülatör Dosyası (Binary)").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new(format!("Sistemdeki PPSSPP ikili dosyası (Örn: {})", crate::platform::hint_emulator_bin("ppsspp"))).font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut cfg.emulator_bin).desired_width(380.0));
                                                                    if ui.button("📁 Seç...").clicked() {
                                                                        if let Some(file) = rfd::FileDialog::new().pick_file() {
                                                                            cfg.emulator_bin = file.to_string_lossy().to_string();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Özel Başlatma Argümanları").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new("PPSSPP'ye aktarılacak komut satırı argümanları (varsayılan: --escape-exit)").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.add(egui::TextEdit::singleline(&mut cfg.custom_args).desired_width(460.0));
                                                            });
                                                        });
                                                    }
                                                    1 => {
                                                        ui.heading(egui::RichText::new("Grafik ve Dahili Çözünürlük (PPSSPP)").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("ppsspp.ini grafik işleme ve render çözünürlüğü parametreleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("DAHİLİ ÇÖZÜNÜRLÜK (INTERNAL RESOLUTION / RENDERING SCALE)"), |ui| {
                                                            let res_options = [
                                                                (1, "1x (480x272)"),
                                                                (2, "2x (960x544)"),
                                                                (3, "3x (720p HD)"),
                                                                (4, "4x (1088x616)"),
                                                                (5, "5x (1080p FHD)"),
                                                                (6, "6x (1440x816)"),
                                                                (8, "8x (1440p 2K)"),
                                                                (10, "10x (2160p 4K)"),
                                                            ];

                                                            ui.horizontal_wrapped(|ui| {
                                                                for (res, label) in res_options {
                                                                    let is_sel = p_cfg.internal_resolution == res;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(5))
                                                                    .min_size(Vec2::new(105.0, 30.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.internal_resolution = res;
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("GRAFİK MOTORU VE SENKRONİZASYON"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("İşleme Motoru (Backend):").strong().color(Color32::WHITE));
                                                                for (code, label) in [(3, "Vulkan (Önerilen)"), (0, "OpenGL")] {
                                                                    let is_sel = p_cfg.graphics_backend == code;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(5))
                                                                    .min_size(Vec2::new(140.0, 28.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.graphics_backend = code;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            Self::render_toggle_row(ui, "Dikey Senkronizasyon (V-Sync)", "Kare yırtılmalarını önler.", &mut p_cfg.vsync);
                                                            Self::render_toggle_row(ui, "Düşük Gecikmeli Sunum (Low Latency Present)", "Girdi gecikmesini azaltır.", &mut p_cfg.low_latency_present);
                                                            Self::render_toggle_row(ui, "16:9 Ekran Kırpma (Display Crop to 16:9)", "Görüntüyü 16:9 ekrana tam sığdırır.", &mut p_cfg.display_crop_16_9);
                                                            Self::render_toggle_row(ui, "Tam Ekran Modu", "Oyunu tam ekran başlatır.", &mut p_cfg.fullscreen);
                                                        });
                                                    }
                                                    2 => {
                                                        ui.heading(egui::RichText::new("Gelişmiş PPSSPP Ayarları").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Doku filtreleme, xBRZ doku yükseltme ve motor performansı.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ANİZOTROPİK FİLTRELEME VE DOKU İŞLEME"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Anizotropik Filtreleme:").strong().color(Color32::WHITE));
                                                                for (val, label) in [(0, "Kapalı"), (1, "2x"), (2, "4x"), (3, "8x"), (4, "16x")] {
                                                                    let is_sel = p_cfg.anisotropy_level == val;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(4))
                                                                    .min_size(Vec2::new(60.0, 26.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.anisotropy_level = val;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Doku Filtreleme:").strong().color(Color32::WHITE));
                                                                for (val, label) in [(1, "Otomatik"), (2, "En Yakın"), (3, "Doğrusal"), (4, "FMV Doğrusal")] {
                                                                    let is_sel = p_cfg.texture_filtering == val;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(4))
                                                                    .min_size(Vec2::new(90.0, 26.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.texture_filtering = val;
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("DOKU YÜKSELTME (TEXTURE UPSCALING)"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Ölçek Seviyesi:").strong().color(Color32::WHITE));
                                                                for (lvl, label) in [(1, "Kapalı"), (2, "2x"), (3, "3x"), (4, "4x"), (5, "5x")] {
                                                                    let is_sel = p_cfg.tex_scaling_level == lvl;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(4))
                                                                    .min_size(Vec2::new(60.0, 26.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.tex_scaling_level = lvl;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Filtre Tipi:").strong().color(Color32::WHITE));
                                                                for (code, label) in [(0, "xBRZ (Önerilen)"), (1, "Hibrit"), (2, "Bikübik"), (3, "Hibrit+Bikübik")] {
                                                                    let is_sel = p_cfg.tex_scaling_type == code;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let btn = egui::Button::new(
                                                                        egui::RichText::new(label).color(Color32::WHITE).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .corner_radius(CornerRadius::same(4))
                                                                    .min_size(Vec2::new(95.0, 26.0));

                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.tex_scaling_type = code;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);
                                                            Self::render_toggle_row(ui, "Posterizasyon Giderme (Deposterize)", "Renk geçişlerini yumuşatır.", &mut p_cfg.tex_deposterize);
                                                        });

                                                        Self::render_group_card(ui, Some("ÖNBELLEK VE MOTOR PERFORMANSI"), |ui| {
                                                            Self::render_toggle_row(ui, "Shader Önbelleği (Shader Cache)", "Takılmaları önlemek için derlenmiş shader'ları saklar.", &mut p_cfg.shader_cache);
                                                            Self::render_toggle_row(ui, "Otomatik Kare Atlama (Auto Frame Skip)", "Ağır sahnelerde akıcılığı korur.", &mut p_cfg.auto_frame_skip);
                                                        });
                                                    }
                                                    3 => {
                                                        ui.heading(egui::RichText::new("PPSSPP Kontrolleri ve Tuş Atamaları").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("controls.ini dosyasındaki klavye ve kontrolcü eşlemeleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ÖNAYARLAR"), |ui| {
                                                            ui.horizontal_wrapped(|ui| {
                                                                if ui.button(" 🎯 Önerilen / Aksiyon (WASD + J/U/K/L/Q/E) ").clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.controls = crate::ppsspp_config::PpssppControls::recommended_action();
                                                                }
                                                                if ui.button(" 🕹️ Standart PPSSPP Klavye ").clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                                                                }
                                                                if ui.button(" 🎮 Gamepad Önayarı ").clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.controls = crate::ppsspp_config::PpssppControls::gamepad_preset();
                                                                }
                                                                if ui.button(" ⟳ Sıfırla ").clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("PSP AKSİYON TUŞLARI"), |ui| {
                                                            let psp_actions = [
                                                                ("Üçgen (Ağır Saldırı)", "triangle"),
                                                                ("Kare (Hafif Saldırı)", "square"),
                                                                ("Daire (Yakalama & Etkileşim)", "circle"),
                                                                ("Çarpı (Zıplama)", "cross"),
                                                                ("L (Savunma & Blok)", "l"),
                                                                ("R (Büyü & Özel Saldırı)", "r"),
                                                                ("Select", "select"),
                                                                ("Start", "start"),
                                                            ];

                                                            for (label, target) in psp_actions {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new(label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.0)));
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        let cur_binding = p_cfg.controls.get_binding(target);
                                                                        let disp = crate::ppsspp_config::PpssppControls::format_binding_display(&cur_binding);
                                                                        ui.label(egui::RichText::new(format!("  {}  ", disp)).color(Color32::from_rgb(140, 200, 255)).font(egui::FontId::monospace(12.0)));
                                                                    });
                                                                });
                                                                ui.add_space(2.0);
                                                            }
                                                        });

                                                        Self::render_group_card(ui, Some("PSP ANALOG VE YÖN TUŞLARI"), |ui| {
                                                            let psp_movement = [
                                                                ("Analog Yukarı", "an_up"),
                                                                ("Analog Aşağı", "an_down"),
                                                                ("Analog Sol", "an_left"),
                                                                ("Analog Sağ", "an_right"),
                                                                ("D-Pad Yukarı", "up"),
                                                                ("D-Pad Aşağı", "down"),
                                                                ("D-Pad Sol", "left"),
                                                                ("D-Pad Sağ", "right"),
                                                            ];

                                                            for (label, target) in psp_movement {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new(label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.0)));
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        let cur_binding = p_cfg.controls.get_binding(target);
                                                                        let disp = crate::ppsspp_config::PpssppControls::format_binding_display(&cur_binding);
                                                                        ui.label(egui::RichText::new(format!("  {}  ", disp)).color(Color32::from_rgb(140, 200, 255)).font(egui::FontId::monospace(12.0)));
                                                                    });
                                                                });
                                                                ui.add_space(2.0);
                                                            }
                                                        });
                                                    }
                                                    4 => {
                                                        ui.heading(egui::RichText::new("PPSSPP HD Doku Değiştirme").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("PPSSPP doku enjeksiyonu ve HD Texture Pack yönetimi.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("HD DOKU ENJEKSİYON AYARLARI"), |ui| {
                                                            Self::render_toggle_row(ui, "HD Dokuları Değiştir (Replace Textures)", "TEXTURES klasöründeki yüksek çözünürlüklü dokuları oyuna aktarır.", &mut p_cfg.replace_textures);
                                                            Self::render_toggle_row(ui, "Yeni Dokuları Kaydet (Save New Textures)", "Oyun kaplamalarını diske döker (geliştirici modu).", &mut p_cfg.save_new_textures);
                                                        });

                                                        let tex_dir = crate::ppsspp_config::PpssppConfig::get_game_textures_dir(current_game.id);
                                                        let count = crate::ppsspp_config::PpssppConfig::count_replacement_textures(current_game.id);

                                                        Self::render_group_card(ui, Some("DOKU KLASÖRÜ VE AKTİF PAKET DURUMU"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Klasör:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(tex_dir.to_string_lossy()).color(Color32::from_rgb(140, 200, 255)).font(egui::FontId::monospace(11.0)));
                                                            });

                                                            ui.add_space(6.0);

                                                            ui.horizontal(|ui| {
                                                                if count > 0 {
                                                                    ui.label(egui::RichText::new(format!("✓ {} adet HD doku algılandı", count)).strong().color(Color32::from_rgb(0, 230, 140)));
                                                                } else {
                                                                    ui.label(egui::RichText::new("ℹ Henüz HD doku paketi bulunamadı (0 dosya)").color(Color32::from_rgb(255, 200, 100)));
                                                                }

                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    if ui.button(" 📁 Doku Klasörünü Aç ").clicked() {
                                                                        audio.play_confirm();
                                                                        let _ = crate::ppsspp_config::PpssppConfig::open_textures_dir(current_game.id);
                                                                    }
                                                                });
                                                            });
                                                        });
                                                    }
                                                    _ => {
                                                        ui.heading(egui::RichText::new("Ses ve Müzik Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Arayüz arka plan müziği ve SFX efektleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ARKA PLAN MÜZİĞİ (BGM)"), |ui| {
                                                            if Self::render_toggle_row(
                                                                ui,
                                                                "Arka Plan Müziği (BGM)",
                                                                "Hub arayüzünde çalan sakin menü müziği",
                                                                &mut config.music_enabled,
                                                            ) {
                                                                audio.set_music_enabled(config.music_enabled);
                                                            }

                                                            if config.music_enabled {
                                                                Self::render_card_separator(ui);
                                                                let vol_label = format!("{}%", (config.music_volume * 100.0) as u32);
                                                                if Self::render_slider_row(
                                                                    ui,
                                                                    "Müzik Ses Seviyesi",
                                                                    "Arka plan müziğinin genel ses şiddeti",
                                                                    &vol_label,
                                                                    egui::Slider::new(&mut config.music_volume, 0.0..=1.0),
                                                                ) {
                                                                    audio.set_music_volume(config.music_volume);
                                                                }
                                                            }
                                                        });

                                                        Self::render_group_card(ui, Some("ARAYÜZ SES EFEKTLERİ (SFX)"), |ui| {
                                                            if Self::render_toggle_row(
                                                                ui,
                                                                "Tok Arayüz Ses Efektleri (SFX)",
                                                                "Menü geçişlerinde ve onaylarda çalan yumuşak akustik sesler",
                                                                &mut config.sound_effects_enabled,
                                                            ) {
                                                                audio.sfx_enabled = config.sound_effects_enabled;
                                                            }

                                                            if config.sound_effects_enabled {
                                                                Self::render_card_separator(ui);
                                                                let sfx_label = format!("{}%", (config.sfx_volume * 100.0) as u32);
                                                                if Self::render_slider_row(
                                                                    ui,
                                                                    "SFX Ses Seviyesi",
                                                                    "Arayüz ses efektlerinin desibel şiddeti",
                                                                    &sfx_label,
                                                                    egui::Slider::new(&mut config.sfx_volume, 0.0..=1.0),
                                                                ) {
                                                                    audio.sfx_volume = config.sfx_volume;
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                            } else if is_ps2 {
                                                // PCSX2 PS2 EMULATOR SETTINGS MODAL (5 TABS + SOUND)
                                                let game_id = current_game.id.to_string();
                                                let p_cfg = pcsx2_configs.entry(game_id.clone()).or_default();

                                                match *settings_tab {
                                                    0 => {
                                                        ui.heading(egui::RichText::new(format!("Genel: {}", current_game.title)).color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Kullanıcı profili, PCSX2 sistem bilgileri ve kontrolcü ikonları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("PROFİL VE OYUN BİLGİSİ"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("Profil Adı").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("Arayüzde görüntülenen kullanıcı adınız").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                });
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut config.user_profile_name).desired_width(160.0));
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            let cfg = config.games.entry(game_id.clone()).or_default();
                                                            ui.horizontal(|ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("PS2 Disk / ISO Yolu").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("Oyun ISO/CHD dosya konumu").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                });
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    if ui.button("📁 Seç").clicked() {
                                                                        if let Some(file) = rfd::FileDialog::new()
                                                                            .add_filter("PS2 Disk İmajları", &["iso", "chd", "bin", "cso", "gz"])
                                                                            .pick_file()
                                                                        {
                                                                            cfg.game_path = file.to_string_lossy().to_string();
                                                                        }
                                                                    }
                                                                    ui.add(egui::TextEdit::singleline(&mut cfg.game_path).desired_width(240.0));
                                                                });
                                                            });
                                                        });

                                                        Self::render_gamepad_settings_group(ui, config, gamepad);
                                                    }
                                                    1 => {
                                                        ui.heading(egui::RichText::new("PCSX2 Grafik ve Görüntü Motoru").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Dahili çözünürlük, grafik backend ve en-boy oranı.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ÇÖZÜNÜRLÜK VE BACKEND"), |ui| {
                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Dahili Ölçek:").strong().color(Color32::WHITE));
                                                                for (mult, label) in [(1, "1x Native"), (2, "2x 720p"), (3, "3x 1080p"), (4, "4x 2K"), (5, "5x 3K"), (6, "6x 4K")] {
                                                                    let sel = p_cfg.upscale_multiplier == mult;
                                                                    let btn = egui::Button::new(egui::RichText::new(label).color(Color32::WHITE))
                                                                        .fill(if sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(42, 46, 56) })
                                                                        .corner_radius(CornerRadius::same(4));
                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.upscale_multiplier = mult;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Grafik İşleyici:").strong().color(Color32::WHITE));
                                                                for (ren, label) in [(14, "Vulkan"), (13, "Direct3D 11/12"), (12, "OpenGL")] {
                                                                    let sel = p_cfg.renderer == ren;
                                                                    let btn = egui::Button::new(egui::RichText::new(label).color(Color32::WHITE))
                                                                        .fill(if sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(42, 46, 56) })
                                                                        .corner_radius(CornerRadius::same(4));
                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.renderer = ren;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("En-Boy Oranı:").strong().color(Color32::WHITE));
                                                                for ratio in ["16:9", "4:3", "Auto 4:3/16:9"] {
                                                                    let sel = p_cfg.aspect_ratio == ratio;
                                                                    let btn = egui::Button::new(egui::RichText::new(ratio).color(Color32::WHITE))
                                                                        .fill(if sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(42, 46, 56) })
                                                                        .corner_radius(CornerRadius::same(4));
                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.aspect_ratio = ratio.to_string();
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("GÖRÜNTÜ NETLİĞİ VE EŞZAMANLAMA"), |ui| {
                                                            Self::render_toggle_row(ui, "Geniş Ekran Yamaları (Widescreen Patches)", "16:9 gerçek geniş açı desteği.", &mut p_cfg.widescreen_patches);
                                                            Self::render_toggle_row(ui, "FXAA Kenar Yumuşatma", "Hızlı kenar yumuşatma filtresi.", &mut p_cfg.fxaa);
                                                            Self::render_toggle_row(ui, "Dikey Senkronizasyon (V-Sync)", "Kare yırtılmalarını önler.", &mut p_cfg.vsync);
                                                        });
                                                    }
                                                    2 => {
                                                        ui.heading(egui::RichText::new("Gelişmiş PCSX2 Görüntü Ayarları").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Anizotropik filtreleme, blending hassasiyeti ve HD doku enjeksiyonu.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("FİLTRELEME VE HASSASİYET"), |ui| {
                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Anizotropik:").strong().color(Color32::WHITE));
                                                                for val in [0, 2, 4, 8, 16] {
                                                                    let sel = p_cfg.max_anisotropy == val;
                                                                    let lbl = if val == 0 { "Kapalı".into() } else { format!("{}x", val) };
                                                                    let btn = egui::Button::new(egui::RichText::new(lbl).color(Color32::WHITE))
                                                                        .fill(if sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(42, 46, 56) })
                                                                        .corner_radius(CornerRadius::same(4));
                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.max_anisotropy = val;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Blending:").strong().color(Color32::WHITE));
                                                                for (val, lbl) in [(0, "Min"), (1, "Temel"), (2, "Orta"), (3, "Yüksek"), (4, "Ultra")] {
                                                                    let sel = p_cfg.accurate_blending_unit == val;
                                                                    let btn = egui::Button::new(egui::RichText::new(lbl).color(Color32::WHITE))
                                                                        .fill(if sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(42, 46, 56) })
                                                                        .corner_radius(CornerRadius::same(4));
                                                                    if ui.add(btn).clicked() {
                                                                        audio.play_confirm();
                                                                        p_cfg.accurate_blending_unit = val;
                                                                    }
                                                                }
                                                            });

                                                            Self::render_card_separator(ui);
                                                            Self::render_toggle_row(ui, "HD Dokuları Yükle (Load Textures)", "PCSX2 textures dizinindeki HD dokuları yükler.", &mut p_cfg.load_texture_replacements);
                                                            Self::render_toggle_row(ui, "Dokuları RAM'e Önceden Yükle", "Doku takılmalarını azaltır.", &mut p_cfg.precache_texture_replacements);
                                                            Self::render_toggle_row(ui, "Orijinal Dokuları Dök (Dump)", "Mod geliştirme için oyun kaplamalarını diske aktarır.", &mut p_cfg.dump_replaceable_textures);
                                                        });
                                                    }
                                                    3 => {
                                                        ui.heading(egui::RichText::new("PCSX2 Speedhacks ve Performans").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Çok çekirdekli VU1, yamalar ve oyun düzeltmeleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("EE / VU VE ÇEKİRDEK"), |ui| {
                                                            Self::render_toggle_row(ui, "MTVU (Çok Çekirdekli VU1)", "Performansı ciddi oranda artırır.", &mut p_cfg.mtvu);
                                                            Self::render_toggle_row(ui, "Oyun Yamaları (Patches)", "PCSX2 yerleşik oyun yamalarını uygular.", &mut p_cfg.enable_patches);
                                                            Self::render_toggle_row(ui, "Oyun Düzeltmeleri (Game Fixes)", "Bilinen uyumluluk sorunlarını otomatik çözer.", &mut p_cfg.enable_game_fixes);
                                                            Self::render_toggle_row(ui, "Hile Desteği (Cheats)", "Aktif pnach hile dosyalarını uygular.", &mut p_cfg.enable_cheats);
                                                            Self::render_toggle_row(ui, "RetroAchievements", "PCSX2 başarım sistemini etkinleştirir.", &mut p_cfg.achievements_enabled);

                                                            Self::render_card_separator(ui);
                                                            let spu_label = format!("{}%", p_cfg.spu_volume);
                                                            let mut spu_f = p_cfg.spu_volume as f32;
                                                            if Self::render_slider_row(ui, "PCSX2 SPU Ses Seviyesi", "Emülatör içi ses çıkış düzeyi", &spu_label, egui::Slider::new(&mut spu_f, 0.0..=150.0).step_by(5.0).show_value(false)) {
                                                                p_cfg.spu_volume = spu_f as i32;
                                                            }
                                                        });
                                                    }
                                                    4 => {
                                                        ui.heading(egui::RichText::new("PCSX2 Memory Card (Hafıza Kartı)").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Slot 1 ve Slot 2 hafıza kartı atamaları.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        let cards = p_cfg.list_memory_cards();
                                                        Self::render_group_card(ui, Some("SLOT 1 & SLOT 2 KARTLARI"), |ui| {
                                                            Self::render_toggle_row(ui, "Slot 1 Etkin", "Birincil hafıza kartı yuvasını etkinleştirir.", &mut p_cfg.slot1_enable);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Slot 1 Kartı:").strong().color(Color32::WHITE));
                                                                egui::ComboBox::from_id_salt("modal_pcsx2_mc1")
                                                                    .selected_text(&p_cfg.slot1_filename)
                                                                    .show_ui(ui, |ui| {
                                                                        for c in &cards {
                                                                            ui.selectable_value(&mut p_cfg.slot1_filename, c.clone(), c);
                                                                        }
                                                                    });
                                                            });
                                                            Self::render_card_separator(ui);
                                                            Self::render_toggle_row(ui, "Slot 2 Etkin", "İkincil hafıza kartı yuvasını etkinleştirir.", &mut p_cfg.slot2_enable);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Slot 2 Kartı:").strong().color(Color32::WHITE));
                                                                egui::ComboBox::from_id_salt("modal_pcsx2_mc2")
                                                                    .selected_text(&p_cfg.slot2_filename)
                                                                    .show_ui(ui, |ui| {
                                                                        for c in &cards {
                                                                            ui.selectable_value(&mut p_cfg.slot2_filename, c.clone(), c);
                                                                        }
                                                                    });
                                                            });
                                                        });
                                                    }
                                                    _ => {
                                                        ui.heading(egui::RichText::new("Ses ve Müzik Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Arayüz arka plan müziği ve SFX efektleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ARKA PLAN MÜZİĞİ (BGM)"), |ui| {
                                                            if Self::render_toggle_row(
                                                                ui,
                                                                "Arka Plan Müziği (BGM)",
                                                                "Hub arayüzünde çalan sakin menü müziği",
                                                                &mut config.music_enabled,
                                                            ) {
                                                                audio.set_music_enabled(config.music_enabled);
                                                            }
                                                            if config.music_enabled {
                                                                Self::render_card_separator(ui);
                                                                let vol_label = format!("{}%", (config.music_volume * 100.0) as u32);
                                                                if Self::render_slider_row(
                                                                    ui,
                                                                    "Müzik Ses Seviyesi",
                                                                    "Arka plan müziğinin genel ses şiddeti",
                                                                    &vol_label,
                                                                    egui::Slider::new(&mut config.music_volume, 0.0..=1.0),
                                                                ) {
                                                                    audio.set_music_volume(config.music_volume);
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                            } else {
                                                // STANDARD MODAL FOR OTHER TITLES
                                                let game_id = current_game.id.to_string();

                                                match *settings_tab {
                                                    0 => {
                                                        ui.heading(egui::RichText::new(format!("Genel: {}", current_game.title)).color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Kullanıcı profili ve oyun bilgileri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("PROFİL VE OYUN BİLGİSİ"), |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.vertical(|ui| {
                                                                    ui.label(egui::RichText::new("Profil Adı").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                    ui.label(egui::RichText::new("Arayüzde görüntülenen kullanıcı adınız").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                });
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut config.user_profile_name).desired_width(160.0));
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Platform / Tür:").strong().color(Color32::from_rgb(16, 163, 127)));
                                                                ui.label(egui::RichText::new(format!("{:?} • {}", current_game.platform, current_game.release_year)).color(Color32::from_rgb(160, 160, 170)));
                                                            });
                                                        });

                                                        Self::render_gamepad_settings_group(ui, config, gamepad);
                                                    }
                                                    1 => {
                                                        let cfg = config.games.entry(game_id).or_default();
                                                        ui.heading(egui::RichText::new(format!("Emülatör ve Yollar: {}", current_game.title)).color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Oyun ROM/ISO dosyası ve emülatör ikili dosyası konumu.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("DOSYA YOLLARI"), |ui| {
                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Oyun Dosya Yolu (ISO, EBOOT, veya Klasör)").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new("Oyuna ait disk görüntüsü veya klasör yolu").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut cfg.game_path).desired_width(380.0).hint_text(crate::platform::hint_game_path()));
                                                                    if ui.button("📁 Gözat...").clicked() {
                                                                        if let Some(file) = rfd::FileDialog::new()
                                                                            .add_filter("Game Files", &["iso", "bin", "elf", "exe", "AppImage", "*"])
                                                                            .pick_file()
                                                                        {
                                                                            cfg.game_path = file.to_string_lossy().to_string();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Emülatör Çalıştırılabilir Dosyası").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new(format!("Örn: {}, {}, {}", crate::platform::hint_emulator_bin("pcsx2"), crate::platform::hint_emulator_bin("rpcs3"), crate::platform::hint_emulator_bin("ppsspp"))).font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.add(egui::TextEdit::singleline(&mut cfg.emulator_bin).desired_width(380.0).hint_text(crate::platform::hint_emulator_bin("pcsx2")));
                                                                    if ui.button("📁 Seç...").clicked() {
                                                                        if let Some(file) = rfd::FileDialog::new().pick_file() {
                                                                            cfg.emulator_bin = file.to_string_lossy().to_string();
                                                                        }
                                                                    }
                                                                });
                                                            });

                                                            Self::render_card_separator(ui);

                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Özel Başlatma Argümanları").strong().color(Color32::from_rgb(238, 238, 240)));
                                                                ui.label(egui::RichText::new("Emülatöre aktarılacak komut satırı parametreleri").font(egui::FontId::proportional(10.5)).color(Color32::from_rgb(148, 148, 158)));
                                                                ui.add_space(3.0);
                                                                ui.add(egui::TextEdit::singleline(&mut cfg.custom_args).desired_width(460.0).hint_text("-nogui -fullscreen --"));
                                                            });
                                                        });
                                                    }
                                                    _ => {
                                                        ui.heading(egui::RichText::new("Ses ve Müzik Yapılandırması").color(Color32::from_rgb(238, 238, 240)).font(egui::FontId::proportional(14.0)));
                                                        ui.label(egui::RichText::new("Arayüz arka plan müziği ve SFX efektleri.").color(Color32::from_rgb(148, 148, 158)).font(egui::FontId::proportional(10.5)));
                                                        ui.add_space(5.0);

                                                        Self::render_group_card(ui, Some("ARKA PLAN MÜZİĞİ (BGM)"), |ui| {
                                                            if Self::render_toggle_row(
                                                                ui,
                                                                "Arka Plan Müziği (BGM)",
                                                                "Hub arayüzünde çalan sakin menü müziği",
                                                                &mut config.music_enabled,
                                                            ) {
                                                                audio.set_music_enabled(config.music_enabled);
                                                            }

                                                            if config.music_enabled {
                                                                Self::render_card_separator(ui);
                                                                let vol_label = format!("{}%", (config.music_volume * 100.0) as u32);
                                                                if Self::render_slider_row(
                                                                    ui,
                                                                    "Müzik Ses Seviyesi",
                                                                    "Arka plan müziğinin genel ses şiddeti",
                                                                    &vol_label,
                                                                    egui::Slider::new(&mut config.music_volume, 0.0..=1.0),
                                                                ) {
                                                                    audio.set_music_volume(config.music_volume);
                                                                }
                                                            }
                                                        });

                                                        Self::render_group_card(ui, Some("ARAYÜZ SES EFEKTLERİ (SFX)"), |ui| {
                                                            if Self::render_toggle_row(
                                                                ui,
                                                                "Tok Arayüz Ses Efektleri (SFX)",
                                                                "Menü geçişlerinde ve onaylarda çalan yumuşak akustik sesler",
                                                                &mut config.sound_effects_enabled,
                                                            ) {
                                                                audio.sfx_enabled = config.sound_effects_enabled;
                                                            }

                                                            if config.sound_effects_enabled {
                                                                Self::render_card_separator(ui);
                                                                let sfx_label = format!("{}%", (config.sfx_volume * 100.0) as u32);
                                                                if Self::render_slider_row(
                                                                    ui,
                                                                    "SFX Ses Seviyesi",
                                                                    "Arayüz ses efektlerinin desibel şiddeti",
                                                                    &sfx_label,
                                                                    egui::Slider::new(&mut config.sfx_volume, 0.0..=1.0),
                                                                ) {
                                                                    audio.sfx_volume = config.sfx_volume;
                                                                }
                                                            }
                                                        });
                                                    }
                                                }
                                            }
                                        });
                                });
                        },
                    );
                });

                // =============================================================
                // 3. BOTTOM FOOTER BAR (ChatGPT Pill Action Buttons)
                // =============================================================
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 24, 28))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)))
                    .corner_radius(CornerRadius { nw: 0, ne: 0, sw: 12, se: 12 })
                    .inner_margin(egui::Margin::symmetric(16, 9))
                    .show(ui, |ui| {
                        ui.set_width(modal_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("⚙ Değişiklikler ilgili emülatör yapılandırma dosyalarına doğrudan yazılır")
                                    .color(Color32::from_rgb(130, 130, 142))
                                    .font(egui::FontId::proportional(10.5)),
                            );

                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // PRIMARY ACTION BUTTON (ChatGPT Emerald Pill Button)
                                let save_btn = egui::Button::new(
                                    egui::RichText::new("💾 Kaydet ve Senkronize Et")
                                        .color(Color32::WHITE)
                                        .font(egui::FontId::proportional(11.5))
                                        .strong(),
                                )
                                .fill(Color32::from_rgb(16, 163, 127)) // ChatGPT Emerald #10a37f
                                .stroke(Stroke::new(1.0, Color32::from_rgb(20, 185, 145)))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(165.0, 28.0));

                                if ui.add(save_btn).clicked() {
                                    if is_gow3 {
                                        if let Some((gow3_dir, gow3_cfg)) = gow3_config {
                                            match gow3_cfg.save_sync(gow3_dir) {
                                                Ok(_) => {
                                                    let _ = config.save(base_dir);
                                                    audio.play_confirm();
                                                    *status_msg = Some((
                                                        "God of War 3 ayarları launcher_config.json ve gow3.ini dosyalarına senkronize edildi!".into(),
                                                        false,
                                                    ));
                                                    should_close = true;
                                                }
                                                Err(err) => {
                                                    audio.play_back();
                                                    *status_msg = Some((format!("GOW3 Ayarları kaydedilemedi: {}", err), true));
                                                }
                                            }
                                        }
                                    } else if is_psp {
                                        if let Some(ppsspp_c) = ppsspp_configs.get(current_game.id) {
                                            let _ = ppsspp_c.save_sync(current_game.id);
                                        }
                                        let _ = config.save(base_dir);
                                        audio.play_confirm();
                                        *status_msg = Some(("PPSSPP ayarları ve kontrolleri başarıyla senkronize edildi!".into(), false));
                                        should_close = true;
                                    } else if is_ps2 {
                                        if let Some(pcsx2_c) = pcsx2_configs.get(current_game.id) {
                                            let _ = pcsx2_c.save_sync(current_game.id);
                                        }
                                        let _ = config.save(base_dir);
                                        audio.play_confirm();
                                        *status_msg = Some(("PCSX2 ayarları başarıyla senkronize edildi!".into(), false));
                                        should_close = true;
                                    } else {
                                        let _ = config.save(base_dir);
                                        audio.play_confirm();
                                        *status_msg = Some(("Ayarlar başarıyla kaydedildi!".into(), false));
                                        should_close = true;
                                    }
                                }

                                ui.add_space(6.0);

                                // EXTERNAL ADVANCED LAUNCHER BUTTON (If GOW3)
                                if is_gow3 {
                                    let ext_btn = egui::Button::new(
                                        egui::RichText::new("⬡ Harici GOW3 Launcher")
                                            .color(Color32::from_rgb(215, 215, 225))
                                            .font(egui::FontId::proportional(11.0))
                                            .strong(),
                                    )
                                    .fill(Color32::from_rgb(38, 38, 46))
                                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(135.0, 28.0));

                                    if ui.add(ext_btn).clicked() {
                                        audio.play_confirm();
                                        let game_id = current_game.id.to_string();
                                        let cfg = config.games.entry(game_id).or_default();
                                        if let Err(err) = GameItem::open_gow3_advanced_launcher(base_dir, cfg) {
                                            *status_msg = Some((err, true));
                                        }
                                    }

                                    ui.add_space(6.0);
                                }

                                // CANCEL BUTTON (Ghost / Subtle)
                                let cancel_btn = egui::Button::new(
                                    egui::RichText::new("İptal")
                                        .color(Color32::from_rgb(160, 160, 170))
                                        .font(egui::FontId::proportional(11.0)),
                                )
                                .fill(Color32::TRANSPARENT)
                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(55.0, 28.0));

                                if ui.add(cancel_btn).clicked() {
                                    audio.play_back();
                                    should_close = true;
                                }
                            });
                        });
                    });
            });

        if should_close {
            *open = false;
        }
    }

    pub fn render_story_modal(
        ctx: &egui::Context,
        open: &mut bool,
        current_game: &GameItem,
        theme: &Ps4Theme,
    ) {
        if !*open {
            return;
        }

        let mut close = false;
        let screen_rect = ctx.content_rect();
        let win_w = 580.0_f32.min((screen_rect.width() - 32.0).max(340.0));
        let win_h = 360.0_f32.min((screen_rect.height() - 32.0).max(260.0));
        egui::Window::new(format!("📜 {} — Hikaye ve Detaylar", current_game.title))
            .open(open)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .show(ctx, |ui| {
                ui.heading(
                    egui::RichText::new(current_game.subtitle)
                        .color(theme.gold)
                        .font(egui::FontId::proportional(16.0)),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!("Platform: {} | Çıkış: {} | Geliştirici: {}", current_game.platform.name(), current_game.release_year, current_game.developer))
                        .color(theme.ps_cyan)
                        .font(egui::FontId::proportional(13.0)),
                );

                ui.separator();
                ui.add_space(8.0);

                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(current_game.story)
                            .font(egui::FontId::proportional(15.0))
                            .color(theme.white),
                    );
                });

                ui.add_space(12.0);
                if ui.button("Kapat").clicked() {
                    close = true;
                }
            });

        if close {
            *open = false;
        }
    }

    /// Render Trophies Modal
    pub fn render_trophies_modal(
        ctx: &egui::Context,
        open: &mut bool,
        current_game: &GameItem,
        _theme: &Ps4Theme,
        trophy_manager: &Arc<std::sync::Mutex<crate::trophy::TrophyManager>>,
    ) {
        if !*open {
            return;
        }

        let screen_rect = ctx.content_rect();
        if current_game.id == "gow3" {
            let mut close = false;
            let win_w = 880.0_f32.min((screen_rect.width() - 32.0).max(460.0));
            let win_h = 620.0_f32.min((screen_rect.height() - 32.0).max(340.0));
            egui::Window::new(format!("🏆 {} — PlayStation Kupa Merkezi", current_game.title))
                .open(open)
                .collapsible(false)
                .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
                .default_size([win_w, win_h])
                .show(ctx, |ui| {
                    if let Ok(mut mgr) = trophy_manager.lock() {
                        crate::trophy::render_trophy_dashboard(ui, &mut mgr, "tr", &mut close);
                    }
                });
            if close {
                *open = false;
            }
            return;
        }

        let mut close = false;
        let win_w = 600.0_f32.min((screen_rect.width() - 32.0).max(360.0));
        let win_h = 420.0_f32.min((screen_rect.height() - 32.0).max(280.0));
        egui::Window::new(format!("🏆 {} — PlayStation Kupaları", current_game.title))
            .open(open)
            .collapsible(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .show(ctx, |ui| {
                ui.heading(
                    egui::RichText::new("God of War Başarımları")
                        .color(Color32::from_rgb(255, 215, 0))
                        .font(egui::FontId::proportional(18.0)),
                );

                ui.separator();

                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    for trophy in &current_game.trophies {
                        ui.group(|ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    egui::RichText::new(trophy.tier.icon_str())
                                        .font(egui::FontId::proportional(14.0))
                                        .color(trophy.tier.color())
                                        .strong(),
                                );
                                ui.add_space(8.0);
                                ui.vertical(|ui| {
                                    ui.label(
                                        egui::RichText::new(trophy.title)
                                            .font(egui::FontId::proportional(15.0))
                                            .color(Color32::WHITE)
                                            .strong(),
                                    );
                                    ui.label(
                                        egui::RichText::new(trophy.desc)
                                            .font(egui::FontId::proportional(13.0))
                                            .color(Color32::from_rgb(170, 185, 205)),
                                    );
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });

                ui.add_space(10.0);
                if ui.button("Kapat").clicked() {
                    close = true;
                }
            });

        if close {
            *open = false;
        }
    }

    /// Render God of War 3 Save & Shader Import Card (non-blocking async scan + cached inspection)
    pub fn render_gow3_import_card(
        ui: &mut egui::Ui,
        gow3_dir: &Path,
        import_source_path: &mut Option<PathBuf>,
        import_in_progress: &mut bool,
        import_rx: &mut Option<std::sync::mpsc::Receiver<Result<(usize, usize), String>>>,
        audio: &mut AudioEngine,
        status_msg: &mut Option<(String, bool)>,
        is_row_focused: bool,
        focus_col: usize,
        theme: &Ps4Theme,
    ) {
        #[derive(Clone)]
        struct CachedImportInspect {
            source_path: PathBuf,
            inspected_at: std::time::Instant,
            info: crate::gow3_importer::ImportSourceInfo,
        }

        #[derive(Clone)]
        enum ImportScanState {
            Idle,
            Scanning(std::sync::Arc<std::sync::Mutex<Option<Option<crate::gow3_importer::ImportSourceInfo>>>>),
        }

        Self::render_group_card(ui, Some("SAVE VE SHADER İÇE AKTARMA (STANDALONE LAUNCHER SENKRONİZASYONU)"), |ui| {
            ui.label(
                egui::RichText::new("Önceki God of War III launcher'ınızdaki kayıtları (save) ve derlenmiş shader önbelleğini bu launcher'a aktarın.")
                    .color(Color32::from_rgb(160, 165, 180))
                    .font(egui::FontId::proportional(11.5)),
            );
            ui.add_space(8.0);

            let cache_id = egui::Id::new(("gow3_import_inspect_cache", gow3_dir));
            let scan_id = egui::Id::new(("gow3_import_scan_state", gow3_dir));

            let mut cached: Option<CachedImportInspect> = ui.ctx().data_mut(|d| d.get_temp(cache_id));
            let mut scan_state: ImportScanState = ui
                .ctx()
                .data_mut(|d| d.get_temp(scan_id))
                .unwrap_or(ImportScanState::Idle);

            let need_refresh = match (&*import_source_path, &cached) {
                (None, None) => true,
                (Some(cur), Some(c)) => c.source_path != *cur || c.inspected_at.elapsed() > std::time::Duration::from_secs(15),
                (Some(_), None) => true,
                (None, Some(c)) => c.inspected_at.elapsed() > std::time::Duration::from_secs(15),
            };

            let mut scan_completed = false;
            if let ImportScanState::Scanning(ref slot) = scan_state {
                if let Ok(mut guard) = slot.try_lock() {
                    if let Some(done_opt) = guard.take() {
                        if let Some(info) = done_opt {
                            *import_source_path = Some(info.path.clone());
                            cached = Some(CachedImportInspect {
                                source_path: info.path.clone(),
                                inspected_at: std::time::Instant::now(),
                                info,
                            });
                            ui.ctx().data_mut(|d| d.insert_temp(cache_id, cached.clone().unwrap()));
                        } else if let Some(ref cur) = *import_source_path {
                            let empty_info = crate::gow3_importer::ImportSourceInfo {
                                path: cur.clone(),
                                save_file_count: 0,
                                save_slot_count: 0,
                                shader_count: 0,
                                is_valid: false,
                            };
                            cached = Some(CachedImportInspect {
                                source_path: cur.clone(),
                                inspected_at: std::time::Instant::now(),
                                info: empty_info,
                            });
                            ui.ctx().data_mut(|d| d.insert_temp(cache_id, cached.clone().unwrap()));
                        }
                        scan_completed = true;
                        ui.ctx().data_mut(|d| d.insert_temp(scan_id, ImportScanState::Idle));
                    }
                }
            }
            if scan_completed {
                scan_state = ImportScanState::Idle;
            } else if matches!(scan_state, ImportScanState::Idle) && need_refresh {
                let slot = std::sync::Arc::new(std::sync::Mutex::new(None));
                let slot_bg = slot.clone();
                let target_src = import_source_path.clone();
                let gow3_dir_owned = gow3_dir.to_path_buf();
                let egui_ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let result = match target_src {
                        Some(p) => Some(crate::gow3_importer::Gow3Importer::inspect_source(&p)),
                        None => crate::gow3_importer::Gow3Importer::get_best_source(&gow3_dir_owned),
                    };
                    if let Ok(mut guard) = slot_bg.lock() {
                        *guard = Some(result);
                    }
                    egui_ctx.request_repaint();
                });
                scan_state = ImportScanState::Scanning(slot);
                ui.ctx().data_mut(|d| d.insert_temp(scan_id, scan_state.clone()));
            }

            let source_opt = import_source_path.clone();
            let source_info = cached.as_ref().map(|c| c.info.clone());

            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(egui::RichText::new("📁 Kaynak Launcher / Dizin:").strong().color(Color32::WHITE));
                    if let Some(ref info) = source_info {
                        ui.label(
                            egui::RichText::new(info.path.to_string_lossy().to_string())
                                .color(Color32::from_rgb(140, 200, 255))
                                .font(egui::FontId::monospace(11.0)),
                        );
                    } else if matches!(scan_state, ImportScanState::Scanning(_)) {
                        ui.label(
                            egui::RichText::new("⏳ Kaynak dizinler taranıyor...")
                                .color(Color32::from_rgb(160, 210, 255)),
                        );
                    } else {
                        ui.label(
                            egui::RichText::new("Henüz seçilmedi (Klasör Seç'e tıklayın)")
                                .color(Color32::from_rgb(255, 180, 80)),
                        );
                    }
                });

                ui.add_space(4.0);

                if let Some(ref info) = source_info {
                    if info.is_valid {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Bulunan Veriler:").strong().color(Color32::from_rgb(200, 205, 220)));
                            ui.label(
                                egui::RichText::new(format!("● {} Save Dosyası ({} Kayıt Noktası)", info.save_file_count, info.save_slot_count))
                                    .color(Color32::from_rgb(0, 230, 140))
                                    .strong(),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new(format!("● {} Derlenmiş Shader", info.shader_count))
                                    .color(Color32::from_rgb(0, 230, 140))
                                    .strong(),
                            );
                        });
                    } else {
                        ui.label(
                            egui::RichText::new("⚠ Seçilen dizinde God of War III save verisi veya shader önbelleği bulunamadı.")
                                .color(Color32::from_rgb(255, 120, 120)),
                        );
                    }
                }

                ui.add_space(10.0);

                ui.horizontal(|ui| {
                    let can_import = !*import_in_progress && source_info.as_ref().map_or(false, |i| i.is_valid);
                    let is_import_focused = is_row_focused && focus_col == 0;
                    let is_pick_focused = is_row_focused && focus_col == 1;

                    if *import_in_progress {
                        let _ = ui.add_enabled(
                            false,
                            egui::Button::new(egui::RichText::new(" ⏳ İçe Aktarılıyor... Lütfen Bekleyin... ").color(Color32::WHITE))
                                .fill(Color32::from_rgb(60, 60, 70))
                                .corner_radius(CornerRadius::same(6))
                                .min_size(Vec2::new(260.0, 34.0)),
                        );
                    } else {
                        let import_color = if can_import { Color32::from_rgb(16, 130, 90) } else { Color32::from_rgb(50, 55, 65) };
                        let import_resp = Self::render_focus_button(
                            ui,
                            "📥 Save ve Shader'ları İçe Aktar",
                            import_color,
                            is_import_focused,
                            false,
                            Vec2::new(260.0, 34.0),
                            theme,
                        );

                        if can_import && import_resp.clicked() {
                            audio.play_confirm();
                            if let Some(src) = source_opt.clone() {
                                *import_in_progress = true;
                                let target = gow3_dir.to_path_buf();
                                let (tx, rx) = std::sync::mpsc::channel();
                                *import_rx = Some(rx);
                                *status_msg = Some(("Save dosyaları ve shader'lar arka planda içe aktarılıyor...".into(), false));
                                crate::gow3_importer::Gow3Importer::start_import_async(src, target, tx);
                            }
                        }
                    }

                    ui.add_space(8.0);

                    let pick_resp = Self::render_focus_button(
                        ui,
                        "📁 Farklı Klasör Seç...",
                        Color32::from_rgb(45, 50, 62),
                        is_pick_focused,
                        false,
                        Vec2::new(170.0, 34.0),
                        theme,
                    );

                    if pick_resp.clicked() {
                        audio.play_confirm();
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            *import_source_path = Some(folder);
                            ui.ctx().data_mut(|d| d.remove::<CachedImportInspect>(cache_id));
                        }
                    }
                });
            });
        });
    }

    /// Render Dedicated BIOS & Firmware Hub Drawer (Slide-up bottom drawer, Zero-GUI)
    pub fn render_bios_hub_drawer(
        ui: &mut egui::Ui,
        hub_rect: Rect,
        tab: &mut usize,
        is_pcsx2_installed: bool,
        pcsx2_bios_dir: &Path,
        pcsx2_bios_list: &mut [crate::bios_firmware_manager::Pcsx2BiosItem],
        pcsx2_fast_boot: &mut bool,
        ps3_fw_info: &crate::bios_firmware_manager::Ps3FirmwareInfo,
        selected_pup_path: &Option<PathBuf>,
        fw_task_active: bool,
        fw_task_name: &str,
        fw_progress_pct: f32,
        fw_task_msg: &str,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        hub_open: &mut bool,
        out_action: &mut BiosFirmwareAction,
        bios_focus_pane: crate::app::HubFocusPane,
        bios_content_focus_idx: usize,
        bios_content_focus_col: usize,
    ) {
        if hub_rect.height() < 50.0 || hub_rect.width() < 100.0 {
            return;
        }

        let safe_clip = ui.clip_rect().intersect(hub_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let painter = ui.painter_at(hub_rect);
        // Deep obsidian background with electric gold top border
        painter.rect_filled(
            hub_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(10, 14, 22, 250),
        );
        painter.rect_stroke(
            hub_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
            StrokeKind::Inside,
        );
        painter.line_segment(
            [Pos2::new(hub_rect.min.x, hub_rect.min.y), Pos2::new(hub_rect.max.x, hub_rect.min.y)],
            Stroke::new(2.5, Color32::from_rgb(245, 195, 75)), // Gold accent
        );

        // 1. Header Bar
        let header_h = 58.0;
        let header_rect = Rect::from_min_size(hub_rect.min, Vec2::new(hub_rect.width(), header_h));
        let header_clip = safe_clip.intersect(header_rect);
        if header_clip.is_positive() {
            let header_painter = ui.painter_at(header_rect);
            header_painter.rect_filled(
                header_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(18, 22, 32, 230),
            );
            header_painter.line_segment(
                [Pos2::new(header_rect.min.x, header_rect.max.y), Pos2::new(header_rect.max.x, header_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
                ui.set_clip_rect(header_clip);
                ui.horizontal_centered(|ui| {
                    ui.add_space(24.0);
                    ui.label(
                        egui::RichText::new("⚡")
                            .font(egui::FontId::proportional(24.0)),
                    );
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("BİOS VE FIRMWARE YÖNETİM MERKEZİ")
                                    .font(egui::FontId::new(22.0, egui::FontFamily::Name("GodOfWar".into())))
                                    .color(theme.gold),
                            );
                            ui.add_space(8.0);
                            ui.label(
                                egui::RichText::new("PCSX2 & RPCS3 ÇEKİRDEK YÖNETİMİ")
                                    .font(egui::FontId::proportional(11.0))
                                    .color(theme.ps_cyan)
                                    .strong(),
                            );
                        });
                        ui.label(
                            egui::RichText::new("Harici Pencereye Gerek Kalmadan Sistem BIOS ve Firmware Dosyalarını Doğrudan Yapılandırın")
                                .font(egui::FontId::proportional(11.0))
                                .color(Color32::from_rgb(180, 205, 230)),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(20.0);
                        let close_btn = egui::Button::new(
                            egui::RichText::new(format!("  {} {} Ana Menüye Dön  ", glyphs.cancel_icon, glyphs.cancel_label))
                                .font(egui::FontId::proportional(12.5))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(Color32::from_rgba_unmultiplied(45, 20, 24, 220))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(220, 60, 70)))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(175.0, 32.0));

                        if ui.add(close_btn).clicked() {
                            audio.play_back();
                            *hub_open = false;
                        }
                    });
                });
            });
        }

        // 2. Tab Navigation Switcher Bar
        let tab_bar_h = 44.0;
        let tab_bar_rect = Rect::from_min_size(
            Pos2::new(hub_rect.min.x, hub_rect.min.y + header_h),
            Vec2::new(hub_rect.width(), tab_bar_h),
        );
        let tab_clip = safe_clip.intersect(tab_bar_rect);
        if tab_clip.is_positive() {
            let tab_painter = ui.painter_at(tab_bar_rect);
            tab_painter.rect_filled(tab_bar_rect, CornerRadius::ZERO, Color32::from_rgba_unmultiplied(14, 16, 24, 220));
            tab_painter.line_segment(
                [Pos2::new(tab_bar_rect.min.x, tab_bar_rect.max.y), Pos2::new(tab_bar_rect.max.x, tab_bar_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(tab_bar_rect), |ui| {
                ui.set_clip_rect(tab_clip);
                ui.horizontal_centered(|ui| {
                    ui.add_space(24.0);
                    let tab_items = [
                        (0, "🎮 PlayStation 2 — PCSX2 BIOS & Çekirdek"),
                        (1, "⚡ PlayStation 3 — RPCS3 Firmware & Sistem"),
                    ];

                    for (idx, label) in tab_items {
                        let is_active = *tab == idx;
                        let is_tab_focused = bios_focus_pane == crate::app::HubFocusPane::LeftTabs && is_active;
                        let fill_col = if is_tab_focused {
                            Color32::from_rgb(0, 130, 240)
                        } else if is_active {
                            Color32::from_rgb(0, 110, 210)
                        } else {
                            Color32::from_rgb(24, 28, 38)
                        };

                        let stroke_col = if is_tab_focused {
                            Stroke::new(2.5, Color32::from_rgb(0, 245, 255))
                        } else if is_active {
                            Stroke::new(1.0, theme.ps_cyan)
                        } else {
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18))
                        };

                        let display_label = if is_tab_focused {
                            format!("▶ {}", label)
                        } else {
                            label.to_string()
                        };

                        let btn_w = ((hub_rect.width() - 80.0) / 2.0).clamp(220.0, 320.0);
                        let btn = egui::Button::new(
                            egui::RichText::new(display_label)
                                .font(egui::FontId::proportional(13.0))
                                .color(if is_active { Color32::WHITE } else { Color32::from_rgb(180, 195, 215) })
                                .strong(),
                        )
                        .fill(fill_col)
                        .stroke(stroke_col)
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(btn_w, 32.0));

                        if ui.add(btn).clicked() && *tab != idx {
                            audio.play_nav();
                            *tab = idx;
                        }
                        ui.add_space(14.0);
                    }
                });
            });
        }

        // 3. Scrollable Body Content
        let body_top = hub_rect.min.y + header_h + tab_bar_h;
        let body_rect = Rect::from_min_max(Pos2::new(hub_rect.min.x, body_top), hub_rect.max);
        let body_clip = safe_clip.intersect(body_rect);

        if body_clip.is_positive() && body_rect.height() > 30.0 {
            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                ui.set_clip_rect(body_clip);
                egui::ScrollArea::vertical()
                    .id_salt("unified_bios_firmware_drawer_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(16.0);
                        match *tab {
                            0 => {
                                // PCSX2 SECTION
                                if !is_pcsx2_installed {
                                    Self::render_group_card(ui, Some("⚠️ PCSX2 SİSTEMDE KURULU DEĞİL"), |ui| {
                                        ui.label(
                                            egui::RichText::new("Sistemde PCSX2 emülatörü bulunamadı. Seçtiğiniz klasördeki BIOS dosyalarını önizleyebilirsiniz; ancak BIOS seçimi veya Fast Boot / Hızlandırma ayarlarını uygulamak için önce Gereksinimler bölümünden PCSX2 kurmalı veya çalıştırıcı dosyasını seçmelisiniz.")
                                                .color(theme.gold)
                                                .font(egui::FontId::proportional(12.0)),
                                        );
                                    });
                                }

                                Self::render_group_card(ui, Some("PCSX2 BIOS KLASÖRÜ VE HARİCİ DOSYA EKLEME"), |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(egui::RichText::new("📂 Mevcut BIOS Klasörü:").strong().color(Color32::WHITE));
                                        ui.label(
                                            egui::RichText::new(pcsx2_bios_dir.display().to_string())
                                                .font(egui::FontId::monospace(11.5))
                                                .color(theme.ps_cyan),
                                        );
                                    });
                                    ui.add_space(8.0);
                                    ui.horizontal_wrapped(|ui| {
                                        let is_row0_focused = bios_focus_pane == crate::app::HubFocusPane::RightContent && bios_content_focus_idx == 0;
                                        let change_focused = is_row0_focused && bios_content_focus_col == 0;
                                        let import_focused = is_row0_focused && bios_content_focus_col == 1;
                                        let reset_focused = is_row0_focused && bios_content_focus_col == 2;

                                        let change_dir_btn = egui::Button::new(
                                            egui::RichText::new(if change_focused { "▶ 📂 BIOS Klasörünü Değiştir... " } else { " 📂 BIOS Klasörünü Değiştir... " }).color(Color32::WHITE).strong(),
                                        )
                                        .fill(if change_focused { Color32::from_rgb(0, 110, 220) } else { Color32::from_rgb(38, 48, 68) })
                                        .stroke(if change_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(70, 95, 140)) })
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(Vec2::new(185.0, 34.0));

                                        let r0 = ui.add(change_dir_btn);
                                        if change_focused { r0.scroll_to_me(Some(egui::Align::Center)); }
                                        if r0.clicked() {
                                            audio.play_nav();
                                            *out_action = BiosFirmwareAction::ChangePcsx2BiosDir;
                                        }

                                        let import_file_btn = egui::Button::new(
                                            egui::RichText::new(if import_focused { "▶ 📥 Dışarıdan BIOS Dosyası Ekle... " } else { " 📥 Dışarıdan BIOS Dosyası Ekle (.bin, .rom0, .rom1)... " }).color(Color32::WHITE).strong(),
                                        )
                                        .fill(if import_focused { Color32::from_rgb(0, 140, 90) } else { Color32::from_rgb(22, 100, 65) })
                                        .stroke(if import_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(0, 230, 140)) })
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(Vec2::new(260.0, 34.0));

                                        let r1 = ui.add(import_file_btn);
                                        if import_focused { r1.scroll_to_me(Some(egui::Align::Center)); }
                                        if r1.clicked() {
                                            audio.play_nav();
                                            *out_action = BiosFirmwareAction::ImportPcsx2BiosFile;
                                        }

                                        let default_dir = crate::bios_firmware_manager::BiosFirmwareManager::find_default_pcsx2_bios_dir();
                                        if let Some(ref def) = default_dir {
                                            if def != pcsx2_bios_dir {
                                                let reset_btn = egui::Button::new(
                                                    egui::RichText::new(if reset_focused { "▶ ↺ Standart Klasöre Sıfırla " } else { " ↺ Standart Klasöre Sıfırla " }).color(Color32::from_rgb(220, 225, 240)).strong(),
                                                )
                                                .fill(if reset_focused { Color32::from_rgb(0, 110, 220) } else { Color32::from_rgb(45, 52, 68) })
                                                .stroke(if reset_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(80, 110, 160)) })
                                                .corner_radius(CornerRadius::same(5))
                                                .min_size(Vec2::new(185.0, 34.0));

                                                let r2 = ui.add(reset_btn);
                                                if reset_focused { r2.scroll_to_me(Some(egui::Align::Center)); }
                                                if r2.clicked() {
                                                    audio.play_nav();
                                                    *out_action = BiosFirmwareAction::ResetPcsx2BiosDirToDefault;
                                                }
                                            }
                                        }
                                    });
                                });

                                Self::render_group_card(ui, Some("AKTİF PCSX2 BIOS SEÇİMİ VE SİSTEM DUMP'LARI"), |ui| {
                                    if pcsx2_bios_list.is_empty() {
                                        ui.add_space(4.0);
                                        egui::Frame::new()
                                            .fill(Color32::from_rgba_premultiplied(42, 20, 20, 220))
                                            .stroke(Stroke::new(1.2, Color32::from_rgb(230, 70, 70)))
                                            .corner_radius(CornerRadius::same(6))
                                            .inner_margin(egui::Margin::same(12))
                                            .show(ui, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new("⚠️").font(egui::FontId::proportional(24.0)));
                                                    ui.add_space(8.0);
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            egui::RichText::new("SEÇİLEN KLASÖRDE HİÇBİR PCSX2 BIOS DOSYASI BULUNAMADI")
                                                                .font(egui::FontId::proportional(14.0))
                                                                .color(Color32::from_rgb(255, 110, 110))
                                                                .strong(),
                                                        );
                                                        ui.add_space(3.0);
                                                        ui.label(
                                                            egui::RichText::new(format!(
                                                                "Mevcut '{}' dizini taranmış fakat geçerli bir PlayStation 2 BIOS dump'ı (.bin, .rom0, .rom1) bulunamamıştır.\nGod of War 1 ve 2'yi başlatabilmek için BIOS içeren bir klasör seçmeli veya dışarıdan BIOS dosyası eklemelisiniz.",
                                                                pcsx2_bios_dir.display()
                                                            ))
                                                            .font(egui::FontId::proportional(12.0))
                                                            .color(Color32::from_rgb(230, 210, 210)),
                                                        );
                                                    });
                                                });
                                            });
                                    } else {
                                        ui.label(
                                            egui::RichText::new(format!("Sistemde tespit edilen BIOS dosyaları aşağıda listelenmiştir ({} adet). Aktif BIOS'u doğrudan belirleyebilirsiniz:", pcsx2_bios_list.len()))
                                                .color(Color32::from_rgb(170, 175, 190))
                                                .font(egui::FontId::proportional(12.0)),
                                        );
                                        ui.add_space(10.0);
                                        for (item_idx, item) in pcsx2_bios_list.iter().enumerate() {
                                            let is_item_focused = bios_focus_pane == crate::app::HubFocusPane::RightContent && bios_content_focus_idx == (1 + item_idx);
                                            ui.horizontal(|ui| {
                                                let is_active = item.is_active;
                                                if is_active {
                                                    let badge = egui::RichText::new(if is_item_focused { "▶ ● AKTİF BIOS " } else { " ● AKTİF BIOS " })
                                                        .font(egui::FontId::proportional(12.0))
                                                        .color(Color32::WHITE)
                                                        .strong();
                                                    let _ = ui.add(
                                                        egui::Button::new(badge)
                                                            .fill(if is_item_focused { Color32::from_rgb(0, 180, 110) } else { Color32::from_rgb(0, 140, 90) })
                                                            .stroke(if is_item_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::NONE })
                                                            .corner_radius(CornerRadius::same(4))
                                                            .min_size(Vec2::new(105.0, 28.0)),
                                                    );
                                                } else {
                                                    let btn = egui::Button::new(
                                                        egui::RichText::new(if is_item_focused { "▶ Seç ve Aktif Et" } else { " Seç ve Aktif Et " })
                                                            .font(egui::FontId::proportional(12.0))
                                                            .color(Color32::from_rgb(220, 230, 245)),
                                                    )
                                                    .fill(if is_item_focused { Color32::from_rgb(0, 110, 220) } else { Color32::from_rgb(38, 44, 58) })
                                                    .stroke(if is_item_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::NONE })
                                                    .corner_radius(CornerRadius::same(4))
                                                    .min_size(Vec2::new(105.0, 28.0));

                                                    if ui.add(btn).clicked() {
                                                        *out_action = BiosFirmwareAction::SelectPcsx2Bios(item.filename.clone());
                                                    }
                                                }

                                                ui.add_space(10.0);
                                                ui.vertical(|ui| {
                                                    ui.label(
                                                        egui::RichText::new(&item.display_name)
                                                            .font(egui::FontId::proportional(13.5))
                                                            .color(if is_active { theme.ps_cyan } else { Color32::WHITE })
                                                            .strong(),
                                                    );
                                                    ui.label(
                                                        egui::RichText::new(format!("{} • ({})", item.filename, item.path.display()))
                                                            .font(egui::FontId::monospace(10.5))
                                                            .color(theme.text_muted),
                                                    );
                                                });
                                            });
                                            ui.add_space(8.0);
                                            ui.separator();
                                            ui.add_space(8.0);
                                        }
                                    }
                                });

                                Self::render_group_card(ui, Some("HIZLI BAŞLATMA (FAST BOOT) KONTROLÜ"), |ui| {
                                    let fast_boot_focused = bios_focus_pane == crate::app::HubFocusPane::RightContent && bios_content_focus_idx == (pcsx2_bios_list.len() + 1);
                                    let fb_frame = if fast_boot_focused {
                                        egui::Frame::canvas(ui.style())
                                            .fill(Color32::from_rgba_unmultiplied(16, 50, 90, 180))
                                            .stroke(Stroke::new(2.0, Color32::from_rgb(0, 245, 255)))
                                            .corner_radius(CornerRadius::same(5))
                                            .inner_margin(egui::Margin::symmetric(8, 4))
                                    } else {
                                        egui::Frame::new().inner_margin(egui::Margin::symmetric(8, 4))
                                    };
                                    fb_frame.show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    egui::RichText::new(if fast_boot_focused { "▶ Açılış Animasyonunu Atla (Fast Boot)" } else { "Açılış Animasyonunu Atla (Fast Boot)" })
                                                        .strong()
                                                        .color(Color32::WHITE)
                                                        .font(egui::FontId::proportional(13.5)),
                                                );
                                                ui.label(
                                                    egui::RichText::new("PlayStation 2 logosunu ve başlangıç animasyonunu atlayarak doğrudan oyuna girer (EnableFastBoot).")
                                                        .color(theme.text_muted)
                                                        .font(egui::FontId::proportional(11.5)),
                                                );
                                            });

                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if Self::toggle_switch(ui, pcsx2_fast_boot).changed() {
                                                    *out_action = BiosFirmwareAction::TogglePcsx2FastBoot(*pcsx2_fast_boot);
                                                }
                                            });
                                        });
                                    });
                                });

                                Self::render_group_card(ui, Some("HIZLANDIRMA VE MOTOR ÖNAYARLARI (SPEEDHACK PROFILES)"), |ui| {
                                    ui.label(
                                        egui::RichText::new("PCSX2.ini hızlandırma parametrelerini tek tıkla yapılandırın. Sistem performansınıza uygun hazır profili seçin:")
                                            .color(Color32::from_rgb(170, 175, 190))
                                            .font(egui::FontId::proportional(12.0)),
                                    );
                                    ui.add_space(10.0);

                                    ui.horizontal_wrapped(|ui| {
                                        let speed_row_focused = bios_focus_pane == crate::app::HubFocusPane::RightContent && bios_content_focus_idx == (pcsx2_bios_list.len() + 2);
                                        let f0 = speed_row_focused && bios_content_focus_col == 0;
                                        let f1 = speed_row_focused && bios_content_focus_col == 1;
                                        let f2 = speed_row_focused && bios_content_focus_col == 2;

                                        let p1 = egui::Button::new(
                                            egui::RichText::new(if f0 { "▶ 🛡️ Varsayılan / Güvenli\n(Safe Default)" } else { "🛡️ Varsayılan / Güvenli\n(Safe Default)" })
                                                .font(egui::FontId::proportional(12.5))
                                                .color(Color32::WHITE),
                                        )
                                        .fill(if f0 { Color32::from_rgb(0, 110, 210) } else { Color32::from_rgb(32, 40, 52) })
                                        .stroke(if f0 { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(70, 85, 110)) })
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(210.0, 48.0));

                                        let rp1 = ui.add(p1);
                                        if f0 { rp1.scroll_to_me(Some(egui::Align::Center)); }
                                        if rp1.clicked() {
                                            *out_action = BiosFirmwareAction::ApplyPcsx2SpeedProfile(crate::bios_firmware_manager::Pcsx2SpeedProfile::SafeDefault);
                                        }

                                        let p2 = egui::Button::new(
                                            egui::RichText::new(if f1 { "▶ ⚡ Dengeli Hızlandırma\n(MTVU Açık - Önerilen)" } else { "⚡ Dengeli Hızlandırma\n(MTVU Açık - Önerilen)" })
                                                .font(egui::FontId::proportional(12.5))
                                                .color(Color32::WHITE)
                                                .strong(),
                                        )
                                        .fill(if f1 { Color32::from_rgb(0, 130, 220) } else { Color32::from_rgb(16, 95, 140) })
                                        .stroke(if f1 { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, theme.ps_cyan) })
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(210.0, 48.0));

                                        let rp2 = ui.add(p2);
                                        if f1 { rp2.scroll_to_me(Some(egui::Align::Center)); }
                                        if rp2.clicked() {
                                            *out_action = BiosFirmwareAction::ApplyPcsx2SpeedProfile(crate::bios_firmware_manager::Pcsx2SpeedProfile::BalancedMtvu);
                                        }

                                        let p3 = egui::Button::new(
                                            egui::RichText::new(if f2 { "▶ 🔥 Maksimum Performans\n(Extreme Cycle Skip)" } else { "🔥 Maksimum Performans\n(Extreme Cycle Skip)" })
                                                .font(egui::FontId::proportional(12.5))
                                                .color(Color32::WHITE)
                                                .strong(),
                                        )
                                        .fill(if f2 { Color32::from_rgb(170, 60, 18) } else { Color32::from_rgb(120, 45, 15) })
                                        .stroke(if f2 { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(255, 140, 0)) })
                                        .corner_radius(CornerRadius::same(6))
                                        .min_size(Vec2::new(210.0, 48.0));

                                        let rp3 = ui.add(p3);
                                        if f2 { rp3.scroll_to_me(Some(egui::Align::Center)); }
                                        if rp3.clicked() {
                                            *out_action = BiosFirmwareAction::ApplyPcsx2SpeedProfile(crate::bios_firmware_manager::Pcsx2SpeedProfile::MaxPerformance);
                                        }
                                    });
                                });

                                Self::render_group_card(ui, Some("TELİF VE GÜVENLİK BİLGİLENDİRMESİ"), |ui| {
                                    ui.label(
                                        egui::RichText::new("ℹ️ Telif hakları kuralları gereği PCSX2 BIOS dosyaları launcher tarafından doğrudan dağıtılamaz veya indirilemez. Dosyalar kullanıcının kendi konsolundan dump edilmeli veya yerel olarak temin edilerek sisteme okutulmalıdır. Seçilen BIOS doğrudan PCSX2 yapılandırmasına enjekte edilir.")
                                            .color(Color32::from_rgb(160, 180, 205))
                                            .font(egui::FontId::proportional(11.5)),
                                    );
                                });
                            }
                            1 => {
                                // RPCS3 SECTION
                                Self::render_group_card(ui, Some("PLAYSTATION 3 SİSTEM YAZILIMI (FIRMWARE) DURUMU"), |ui| {
                                    ui.horizontal(|ui| {
                                        if ps3_fw_info.is_installed {
                                            let txt = format!("✓ YÜKLÜ VE AKTİF: PlayStation 3 Sistem Yazılımı {}", ps3_fw_info.version_str);
                                            ui.label(
                                                egui::RichText::new(txt)
                                                    .font(egui::FontId::proportional(14.5))
                                                    .color(Color32::from_rgb(0, 230, 140))
                                                    .strong(),
                                            );
                                        } else {
                                            ui.label(
                                                egui::RichText::new("✕ FIRMWARE EKSİK VEYA KURULU DEĞİL")
                                                    .font(egui::FontId::proportional(14.5))
                                                    .color(Color32::from_rgb(255, 80, 80))
                                                    .strong(),
                                            );
                                        }
                                    });

                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("XMB / VSH Modülü:").strong().color(Color32::WHITE));
                                        if ps3_fw_info.vsh_available {
                                            ui.label(egui::RichText::new("🎮 Sanal PS3 İşletim Sistemi (vsh.self) Mevcut").color(theme.ps_cyan).strong());
                                        } else {
                                            ui.label(egui::RichText::new("vsh.self modülü bulunamadı").color(theme.text_muted));
                                        }
                                    });

                                    ui.add_space(4.0);
                                    ui.label(
                                        egui::RichText::new("dev_flash Konumu: ~/.config/rpcs3/dev_flash/vsh")
                                            .font(egui::FontId::monospace(11.0))
                                            .color(Color32::from_rgb(140, 150, 170)),
                                    );
                                });

                                Self::render_group_card(ui, Some("MANUEL PS3 SİSTEM YAZILIMI / BIOS (.PUP) SEÇİMİ VE KURULUMU"), |ui| {
                                    ui.label(
                                        egui::RichText::new("Telif hakları ve yasal gereklilikler sebebiyle PS3 sistem yazılımı (Firmware) launcher tarafından otomatik olarak indirilmez. Konsolunuzdan veya harici depolamanızdan temin ettiğiniz PS3UPDAT.PUP dosyasını seçip doğrudan tek tıkla emülatöre kurabilirsiniz.")
                                            .color(Color32::from_rgb(170, 175, 190))
                                            .font(egui::FontId::proportional(12.0)),
                                    );
                                    ui.add_space(12.0);

                                    let has_pup = selected_pup_path.is_some();
                                    let is_right = bios_focus_pane == crate::app::HubFocusPane::RightContent;

                                    ui.horizontal_wrapped(|ui| {
                                        let pick_focused = is_right && bios_content_focus_idx == 0 && bios_content_focus_col == 0;
                                        let pick_btn = egui::Button::new(
                                            egui::RichText::new(if pick_focused { "▶ 📂 PS3 Sistem Yazılımı / BIOS Seç (.PUP)... " } else { " 📂 PS3 Sistem Yazılımı / BIOS Seç (.PUP)... " })
                                                .font(egui::FontId::proportional(13.0))
                                                .color(Color32::WHITE)
                                                .strong(),
                                        )
                                        .fill(if pick_focused { Color32::from_rgb(0, 110, 220) } else { Color32::from_rgb(38, 48, 68) })
                                        .stroke(if pick_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(70, 95, 140)) })
                                        .corner_radius(CornerRadius::same(5))
                                        .min_size(Vec2::new(260.0, 36.0));

                                        let pick_resp = ui.add(pick_btn);
                                        if pick_focused {
                                            pick_resp.scroll_to_me(Some(egui::Align::Center));
                                        }
                                        if pick_resp.clicked() {
                                            audio.play_nav();
                                            *out_action = BiosFirmwareAction::PickLocalPs3Pup;
                                        }

                                        if has_pup {
                                            let clear_focused = is_right && bios_content_focus_idx == 0 && bios_content_focus_col == 1;
                                            let clear_btn = egui::Button::new(
                                                egui::RichText::new(if clear_focused { "▶ ✕ Seçimi Temizle " } else { " ✕ Seçimi Temizle " })
                                                    .font(egui::FontId::proportional(12.0))
                                                    .color(Color32::from_rgb(255, 140, 140)),
                                            )
                                            .fill(if clear_focused { Color32::from_rgb(130, 30, 38) } else { Color32::from_rgb(45, 20, 25) })
                                            .stroke(if clear_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(160, 40, 50)) })
                                            .corner_radius(CornerRadius::same(5))
                                            .min_size(Vec2::new(150.0, 36.0));

                                            let clear_resp = ui.add(clear_btn);
                                            if clear_focused {
                                                clear_resp.scroll_to_me(Some(egui::Align::Center));
                                            }
                                            if clear_resp.clicked() {
                                                audio.play_back();
                                                *out_action = BiosFirmwareAction::ClearSelectedPs3Pup;
                                            }
                                        }
                                    });

                                    ui.add_space(10.0);

                                    // If a PUP is selected: display details and the prominent "Kur" button
                                    if let Some(pup_path) = selected_pup_path {
                                        ui.group(|ui| {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(egui::RichText::new("📄 Seçilen PUP Dosyası:").strong().color(Color32::WHITE));
                                                ui.label(
                                                    egui::RichText::new(pup_path.file_name().unwrap_or_default().to_string_lossy())
                                                        .strong()
                                                        .color(theme.ps_cyan),
                                                );

                                                if let Ok(meta) = std::fs::metadata(pup_path) {
                                                    let mb = meta.len() as f64 / (1024.0 * 1024.0);
                                                    ui.label(egui::RichText::new(format!("({:.1} MB)", mb)).color(Color32::from_rgb(180, 200, 220)));
                                                }
                                            });

                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(pup_path.display().to_string())
                                                    .font(egui::FontId::monospace(10.5))
                                                    .color(theme.text_muted),
                                            );

                                            ui.add_space(12.0);

                                            // Prominent glowing "Kur" button right under the selected PUP
                                            if fw_task_active {
                                                ui.vertical(|ui| {
                                                    ui.label(egui::RichText::new(fw_task_name).strong().color(theme.ps_cyan));
                                                    ui.add_space(6.0);
                                                    let fraction = (fw_progress_pct / 100.0).clamp(0.0, 1.0);
                                                    let pb = egui::ProgressBar::new(fraction)
                                                        .text(format!("%{:.1}", fw_progress_pct))
                                                        .corner_radius(CornerRadius::same(5));
                                                    ui.add(pb);
                                                    ui.add_space(6.0);
                                                    ui.label(egui::RichText::new(fw_task_msg).color(Color32::from_rgb(200, 210, 225)).font(egui::FontId::proportional(11.5)));
                                                });
                                            } else {
                                                let install_focused = is_right && bios_content_focus_idx == 1;
                                                let install_btn = egui::Button::new(
                                                    egui::RichText::new(if install_focused { "▶ ⚡ PS3 Sistem Yazılımını (BIOS/Firmware) Kur " } else { " ⚡ PS3 Sistem Yazılımını (BIOS/Firmware) Kur " })
                                                        .font(egui::FontId::proportional(14.0))
                                                        .color(Color32::WHITE)
                                                        .strong(),
                                                )
                                                .fill(if install_focused { Color32::from_rgb(0, 165, 105) } else { Color32::from_rgb(0, 130, 85) })
                                                .stroke(if install_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.2, Color32::from_rgb(0, 230, 140)) })
                                                .corner_radius(CornerRadius::same(6))
                                                .min_size(Vec2::new(340.0, 42.0));

                                                let inst_resp = ui.add(install_btn);
                                                if install_focused {
                                                    inst_resp.scroll_to_me(Some(egui::Align::Center));
                                                }
                                                if inst_resp.clicked() {
                                                    audio.play_confirm();
                                                    *out_action = BiosFirmwareAction::InstallSelectedPs3Pup;
                                                }
                                            }
                                        });
                                    } else {
                                        ui.label(
                                            egui::RichText::new("ℹ️ Henüz bir .PUP dosyası seçilmedi. Kurulum yapmak için yukarıdaki butona tıklayarak yerel PS3UPDAT.PUP dosyanızı belirleyin.")
                                                .color(Color32::from_rgb(140, 160, 185))
                                                .font(egui::FontId::proportional(12.0)),
                                        );
                                    }
                                });

                                let vsh_row_idx = if selected_pup_path.is_some() { 2 } else { 1 };
                                let vsh_focused = bios_focus_pane == crate::app::HubFocusPane::RightContent && bios_content_focus_idx == vsh_row_idx;
                                Self::render_group_card(ui, Some("SANAL PLAYSTATION 3 SİSTEMİNİ ÇALIŞTIR (XMB / VSH)"), |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.vertical(|ui| {
                                            ui.label(egui::RichText::new("Orijinal PlayStation 3 Cross Media Bar (XMB) Arayüzü").strong().color(Color32::WHITE));
                                            ui.label(egui::RichText::new("RPCS3'ün entegre sanal PS3 işletim sistemini tam ekran başlatır (vsh.self).").color(theme.text_muted).font(egui::FontId::proportional(11.5)));
                                        });

                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let vsh_btn = egui::Button::new(
                                                egui::RichText::new(if vsh_focused { "▶ 🎮 Sanal PS3 Sistemini Aç (XMB) " } else { " 🎮 Sanal PS3 Sistemini Aç (XMB) " })
                                                    .font(egui::FontId::proportional(13.0))
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(if vsh_focused { Color32::from_rgb(0, 155, 110) } else { Color32::from_rgb(18, 120, 85) })
                                            .stroke(if vsh_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(0, 230, 140)) })
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(Vec2::new(250.0, 38.0));

                                            let vsh_resp = ui.add(vsh_btn);
                                            if vsh_focused {
                                                vsh_resp.scroll_to_me(Some(egui::Align::Center));
                                            }
                                            if vsh_resp.clicked() {
                                                *out_action = BiosFirmwareAction::LaunchVirtualPs3Vsh;
                                            }
                                        });
                                    });
                                });

                                Self::render_group_card(ui, Some("TELİF VE GÜVENLİK BİLGİLENDİRMESİ"), |ui| {
                                    ui.label(
                                        egui::RichText::new("ℹ️ Telif hakları kuralları gereği PlayStation 3 Firmware dosyası internetten doğrudan çekilmez. Dosyayı resmi kanallardan veya kendi konsolunuzdan temin ederek yukarıdaki dosya seçici ile sisteme tanıtmanız gerekmektedir. Kurulum doğrudan RPCS3 emülatör sistemine uygulanır.")
                                            .color(Color32::from_rgb(160, 180, 205))
                                            .font(egui::FontId::proportional(11.5)),
                                    );
                                });
                            }
                            _ => {}
                        }
                        ui.add_space(24.0);
                    });
            });
        }
    }

    /// Render PS4 Game Hub Split-View Drawer
    pub fn render_ps4_game_hub(
        ui: &mut egui::Ui,
        hub_rect: Rect,
        game: &GameItem,
        game_cfg: &mut GameConfig,
        gow3_cfg: &mut Option<(PathBuf, Gow3Config)>,
        pcsx2_configs: &mut HashMap<String, crate::pcsx2_config::Pcsx2Config>,
        ppsspp_configs: &mut HashMap<String, crate::ppsspp_config::PpssppConfig>,
        config: &mut LauncherConfig,
        hardware: &HardwareProfile,
        mods_config: &mut ModsConfig,
        installed_mods: &mut Vec<InstalledMod>,
        available_emulators: &HashMap<String, String>,
        base_dir: &Path,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        hub_tab: &mut usize,
        hub_open: &mut bool,
        listening_key_target: &mut Option<String>,
        import_source_path: &mut Option<PathBuf>,
        import_in_progress: &mut bool,
        import_rx: &mut Option<std::sync::mpsc::Receiver<Result<(usize, usize), String>>>,
        status_msg: &mut Option<(String, bool)>,
        launch_requested: &mut bool,
        trophy_manager: &Arc<std::sync::Mutex<crate::trophy::TrophyManager>>,
        out_path_action: &mut crate::app::HubPathAction,
        ascension_sfo: &Option<crate::param_sfo::ParamSfo>,
        ascension_rpcs3_cfg: &mut crate::rpcs3_config::Rpcs3GameConfig,
        ascension_patches: &mut [crate::rpcs3_config::Rpcs3PatchItem],
        ascension_update_info: &Option<crate::rpcs3_config::GameUpdateInfo>,
        ascension_checking_update: bool,
        pkg_download_active: bool,
        pkg_progress_pct: f32,
        pkg_task_msg: &str,
        out_ascension_action: &mut AscensionHubAction,
        dependency_tx: &std::sync::mpsc::Sender<Result<String, String>>,
        dependency_task_active: &mut bool,
        dependency_task_name: &mut String,
        req_cache: &crate::dependency_manager::RequirementsStatusCache,
        hub_focus_pane: crate::app::HubFocusPane,
        hub_content_focus_idx: usize,
        hub_content_focus_col: usize,
    ) {
        if hub_rect.height() < 50.0 || hub_rect.width() < 100.0 {
            return;
        }

        let safe_clip = ui.clip_rect().intersect(hub_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let is_gow3 = game.id == "gow3";
        let is_ps2 = game.platform == crate::game::Platform::PS2;
        let is_psp = game.platform == crate::game::Platform::PSP;
        let is_ascension = game.id == "gow_a";

        let painter = ui.painter_at(hub_rect);
        // Deep modern dark acrylic glass background
        painter.rect_filled(
            hub_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(12, 14, 20, 248),
        );
        painter.rect_stroke(
            hub_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
            StrokeKind::Inside,
        );

        ui.scope_builder(
            egui::UiBuilder::new().max_rect(hub_rect),
            |ui| {
                ui.set_clip_rect(safe_clip);
                // --- TOP HEADER OF GAME HUB ---
                let header_h = 58.0;
                let header_rect = Rect::from_min_size(hub_rect.min, Vec2::new(hub_rect.width(), header_h));
                let header_clip = safe_clip.intersect(header_rect);
                if header_clip.is_positive() {
                    let header_painter = ui.painter_at(header_rect);
                    header_painter.rect_filled(
                        header_rect,
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(18, 20, 28, 220),
                    );
                    header_painter.line_segment(
                        [Pos2::new(header_rect.min.x, header_rect.max.y), Pos2::new(header_rect.max.x, header_rect.max.y)],
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
                    );

                    ui.scope_builder(
                        egui::UiBuilder::new().max_rect(header_rect),
                        |ui| {
                            ui.set_clip_rect(header_clip);
                            ui.horizontal_centered(|ui| {
                                ui.add_space(24.0);

                                // Game Title
                                ui.label(
                                    egui::RichText::new(game.title)
                                        .font(egui::FontId::new(24.0, egui::FontFamily::Name("GodOfWar".into())))
                                        .color(Color32::WHITE),
                                );

                                ui.add_space(10.0);

                                // Platform Badge
                                let badge_rect = Rect::from_min_size(
                                    Pos2::new(ui.cursor().min.x, ui.cursor().center().y - 10.0),
                                    Vec2::new(48.0, 20.0),
                                );
                                let p = ui.painter();
                                p.rect_filled(badge_rect, CornerRadius::same(3), game.platform.badge_color());
                                p.text(
                                    badge_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    game.platform.badge_text(),
                                    egui::FontId::proportional(11.0),
                                    Color32::WHITE,
                                );
                                ui.add_space(54.0);

                                ui.label(
                                    egui::RichText::new("GAME HUB")
                                        .font(egui::FontId::proportional(13.0))
                                        .color(theme.ps_cyan)
                                        .strong(),
                                );

                                if is_ascension {
                                    if let Some(sfo) = ascension_sfo {
                                        ui.add_space(10.0);
                                        let ver_label = format!("v{}", sfo.effective_version());
                                        if sfo.is_rpcs3_patch_active {
                                            ui.label(
                                                egui::RichText::new(format!("● RPCS3 Güncel ({})", ver_label))
                                                    .font(egui::FontId::proportional(12.0))
                                                    .color(Color32::from_rgb(0, 230, 140))
                                                    .strong(),
                                            );
                                        } else {
                                            ui.label(
                                                egui::RichText::new(format!("● Disk Sürümü ({})", ver_label))
                                                    .font(egui::FontId::proportional(12.0))
                                                    .color(Color32::from_rgb(180, 185, 195)),
                                            );
                                        }
                                    }
                                }

                                // Right side: Back to Shelf Button
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.add_space(24.0);
                                    let back_btn = egui::Button::new(
                                        egui::RichText::new(" ▲ Ana Menüye Dön (↑ / W / Esc) ")
                                            .font(egui::FontId::proportional(13.0))
                                            .color(Color32::from_rgb(220, 225, 235)),
                                    )
                                    .fill(Color32::from_rgba_unmultiplied(35, 38, 48, 200))
                                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 25)))
                                    .corner_radius(CornerRadius::same(6))
                                    .min_size(Vec2::new(210.0, 32.0));

                                    if ui.add(back_btn).clicked() {
                                        audio.play_back();
                                        *hub_open = false;
                                    }
                                });
                            });
                        },
                    );
                }

                // --- SPLIT-VIEW BODY ---
                let body_rect = Rect::from_min_max(
                    Pos2::new(hub_rect.min.x, hub_rect.min.y + header_h),
                    hub_rect.max,
                );
                let body_clip = safe_clip.intersect(body_rect);

                if body_clip.is_positive() && body_rect.height() > 30.0 {
                    // LEFT SIDEBAR (Dikey Menü, responsive 190..265px)
                    let sidebar_w = (body_rect.width() * 0.23).clamp(190.0, 265.0);
                    let sidebar_rect = Rect::from_min_size(body_rect.min, Vec2::new(sidebar_w, body_rect.height()));
                    let sb_clip = body_clip.intersect(sidebar_rect);

                    if sb_clip.is_positive() {
                        let sb_painter = ui.painter_at(sidebar_rect);
                        sb_painter.rect_filled(
                            sidebar_rect,
                            CornerRadius::ZERO,
                            Color32::from_rgba_unmultiplied(16, 18, 26, 180),
                        );
                        sb_painter.line_segment(
                            [Pos2::new(sidebar_rect.max.x, sidebar_rect.min.y), Pos2::new(sidebar_rect.max.x, sidebar_rect.max.y)],
                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
                        );

                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(sidebar_rect),
                            |ui| {
                                ui.set_clip_rect(sb_clip);
                                ui.add_space(16.0);

                                let is_gow3 = game.id == "gow3";
                                let is_ps2 = game.platform == crate::game::Platform::PS2;
                                let is_psp = game.platform == crate::game::Platform::PSP;

                                let tabs: &[(&str, &str, &str)] = if is_gow3 {
                                    &[
                                        ("🎮", "Oyna & Donanım Profili", "Başlatma & Sistem Analizi"),
                                        ("⚙️", "Hızlı Ayarlar", "Grafik, Çözünürlük, FSR & FPS"),
                                        ("🚀", "Gelişmiş Motor Ayarları", "Vulkan, Pacing & Bağımlılıklar"),
                                        ("⌨️", "Klavye Konfigürasyonu", "Tuş Haritası & Tuş Atama"),
                                        ("📜", "Hikaye & Kupalar", "Oyun Evreni & Başarımlar"),
                                        ("🧩", "Entegre Mod Yöneticisi", "Aktif Modlar & Anında Etki"),
                                    ]
                                } else if is_ps2 {
                                    &[
                                        ("🎮", "Oyna & Donanım Profili", "Başlatma & Sistem Analizi"),
                                        ("⚙️", "Hızlı Ayarlar", "Dahili Çözünürlük, Renderer & En-Boy"),
                                        ("🚀", "Gelişmiş PCSX2 Ayarları", "Anizotropik Filtreleme & Blending"),
                                        ("📜", "Hikaye Özeti & Bilgi", "Oyun Evreni & Künye"),
                                        ("🏆", "Başarımlar & Kupalar", "Trophy Listesi & İlerleme"),
                                        ("🎨", "Doku Değiştirme (HD Pack)", "HD Doku Paketi & PCSX2 Eşitleme"),
                                    ]
                                } else if is_psp {
                                    &[
                                        ("🎮", "Oyna & Donanım Profili", "Başlatma & Sistem Analizi"),
                                        ("⚙️", "Hızlı Ayarlar", "Dahili Çözünürlük, Renderer & V-Sync"),
                                        ("🚀", "Gelişmiş PPSSPP Ayarları", "Anizotropik, Doku Ölçekleme & Filtre"),
                                        ("⌨️", "PPSSPP Kontrolleri", "Tuş Haritası, Önayarlar & Dinleme"),
                                        ("📜", "Hikaye & Kupalar", "Oyun Evreni & Başarımlar"),
                                        ("🎨", "Doku Değiştirme (HD Pack)", "HD Doku Paketi & PPSSPP Eşitleme"),
                                    ]
                                } else if is_ascension {
                                    &[
                                        ("🎮", "Oyna & Donanım Profili", "Başlatma & Sistem Analizi"),
                                        ("⚡", "PARAM.SFO & Bilgiler", "Title ID, Sürüm & Bölge"),
                                        ("⚙️", "Ascension RPCS3 Ayarları", "Özel Yapılandırma & Vulkan"),
                                        ("🧩", "RPCS3 Yama Yöneticisi", "60 FPS, MLAA & Yamalar"),
                                        ("🌐", "Resmi PS3 Güncellemeleri", "PlayStation Update API & PKG"),
                                        ("📜", "Hikaye Özeti & Bilgi", "Oyun Evreni & Künye"),
                                    ]
                                } else {
                                    &[
                                        ("🎮", "Oyna & Donanım Profili", "Başlatma & Sistem Analizi"),
                                        ("⚙️", "Hızlı Ayarlar", "Grafik, Çözünürlük & Ses"),
                                        ("🚀", "Gelişmiş Motor Ayarları", "Emülatör Parametreleri"),
                                        ("📜", "Hikaye Özeti & Bilgi", "Oyun Evreni & Künye"),
                                        ("🏆", "Başarımlar & Kupalar", "Trophy Listesi & İlerleme"),
                                        ("ℹ️", "Sistem & Emülatör Durumu", "Kurulum & Entegrasyon"),
                                    ]
                                };

                                for (i, (icon, label, subtitle)) in tabs.iter().enumerate() {
                                    let is_active = *hub_tab == i;
                                    let btn_w = sidebar_w - 24.0;
                                    let btn_h = 50.0;

                                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(btn_w, btn_h), egui::Sense::click());
                                    if resp.clicked() {
                                        if *hub_tab != i {
                                            audio.play_nav();
                                            *hub_tab = i;
                                        }
                                    }

                                    let p = ui.painter();
                                    let bg_col = if is_active {
                                        Color32::from_rgba_unmultiplied(0, 110, 220, 200)
                                    } else if resp.hovered() {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 14)
                                    } else {
                                        Color32::TRANSPARENT
                                    };

                                    p.rect_filled(rect, CornerRadius::same(6), bg_col);

                                    if is_active {
                                        // Active cyan indicator bar on left
                                        let ind_rect = Rect::from_min_size(
                                            Pos2::new(rect.min.x, rect.min.y + 4.0),
                                            Vec2::new(3.5, btn_h - 8.0),
                                        );
                                        p.rect_filled(ind_rect, CornerRadius::same(2), theme.ps_cyan);
                                    }

                                    // Icon and Text layout
                                    let icon_pos = Pos2::new(rect.min.x + 16.0, rect.center().y);
                                    p.text(icon_pos, egui::Align2::LEFT_CENTER, *icon, egui::FontId::proportional(18.0), Color32::WHITE);

                                    let text_x = rect.min.x + 46.0;
                                    let title_pos = Pos2::new(text_x, rect.min.y + 14.0);
                                    let title_col = if is_active { Color32::WHITE } else { Color32::from_rgb(220, 225, 235) };
                                    p.text(title_pos, egui::Align2::LEFT_CENTER, *label, egui::FontId::proportional(13.0), title_col);

                                    let sub_pos = Pos2::new(text_x, rect.min.y + 32.0);
                                    let sub_col = if is_active { Color32::from_rgb(200, 230, 255) } else { Color32::from_rgb(130, 140, 160) };
                                    p.text(sub_pos, egui::Align2::LEFT_CENTER, *subtitle, egui::FontId::proportional(10.5), sub_col);

                                    ui.add_space(4.0);
                                }
                            },
                        );
                    }

                    // RIGHT DYNAMIC CONTENT AREA
                    let content_w = (body_rect.width() - sidebar_w).max(200.0);
                    let content_rect = Rect::from_min_size(
                        Pos2::new(body_rect.min.x + sidebar_w, body_rect.min.y),
                        Vec2::new(content_w, body_rect.height()),
                    );
                    let ct_clip = body_clip.intersect(content_rect);

                    if ct_clip.is_positive() {
                        ui.scope_builder(
                            egui::UiBuilder::new().max_rect(content_rect),
                            |ui| {
                                ui.set_clip_rect(ct_clip);
                                egui::ScrollArea::vertical()
                                    .id_salt("ps4_game_hub_scroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.add_space(20.0);
                                        ui.horizontal(|ui| {
                                            ui.add_space(28.0);
                                            ui.vertical(|ui| {
                                                ui.set_max_width((content_w - 56.0).max(100.0));

                                                if hub_focus_pane == crate::app::HubFocusPane::RightContent {
                                                    let focus_label = Self::get_hub_focus_name(
                                                        game.id,
                                                        *hub_tab,
                                                        hub_content_focus_idx,
                                                        hub_content_focus_col,
                                                        gow3_cfg,
                                                        pcsx2_configs,
                                                        ppsspp_configs,
                                                        ascension_patches,
                                                        ascension_update_info,
                                                    );
                                                    egui::Frame::canvas(ui.style())
                                                        .fill(Color32::from_rgba_unmultiplied(12, 36, 68, 245))
                                                        .stroke(Stroke::new(1.8, Color32::from_rgb(0, 245, 255)))
                                                        .corner_radius(CornerRadius::same(6))
                                                        .inner_margin(egui::Margin::symmetric(14, 8))
                                                        .show(ui, |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(
                                                                    egui::RichText::new("🎮 SEÇİLİ KONTROL:")
                                                                        .font(egui::FontId::proportional(12.5))
                                                                        .color(Color32::from_rgb(0, 245, 255))
                                                                        .strong(),
                                                                );
                                                                ui.label(
                                                                    egui::RichText::new(&focus_label)
                                                                        .font(egui::FontId::proportional(13.5))
                                                                        .color(Color32::WHITE)
                                                                        .strong(),
                                                                );
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    ui.label(
                                                                        egui::RichText::new("[◄ / ►] Yan Tuşlar • [▲ / ▼] Satır • [Enter / ✕] Seç • [○ / Esc] Sekmelere Dön")
                                                                            .font(egui::FontId::proportional(11.0))
                                                                            .color(Color32::from_rgb(170, 205, 245)),
                                                                    );
                                                                });
                                                            });
                                                        });
                                                    ui.add_space(8.0);
                                                } else {
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            egui::RichText::new("💡 İpucu: Sağ taraftaki ayarları klavye veya gamepad ile yönetmek için [► Sağ Ok] veya [Enter / ✕] tuşuna basın.")
                                                                .font(egui::FontId::proportional(11.0))
                                                                .color(Color32::from_rgb(140, 155, 180)),
                                                        );
                                                    });
                                                    ui.add_space(6.0);
                                                }

                                        match *hub_tab {
                                            // ----------------------------------------------------
                                            // TAB 0: OYNA & DONANIM PROFİLİ
                                            // ----------------------------------------------------
                                            0 => {
                                                let status = game.link_status(game_cfg, base_dir);
                                                let is_ready = status == GameLinkStatus::Ready;

                                                Self::render_group_card(ui, Some("OYUN BAŞLATMA MERKEZİ"), |ui| {
                                                    ui.horizontal(|ui| {
                                                        let btn_text = if is_ready {
                                                            "  ▶  OYUNU ŞİMDİ BAŞLAT  (✕ / Enter)  "
                                                        } else {
                                                            "  📂  OYUNU TANIMLA / DOSYA SEÇ  (✕ / Enter)  "
                                                        };
                                                        let btn_color = if is_ready {
                                                            Color32::from_rgb(0, 110, 220)
                                                        } else {
                                                            Color32::from_rgb(180, 100, 10)
                                                        };
                                                        let is_focused_launch = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        let launch_resp = Self::render_focus_button(
                                                            ui,
                                                            btn_text,
                                                            btn_color,
                                                            is_focused_launch,
                                                            false,
                                                            Vec2::new(310.0, 44.0),
                                                            theme,
                                                        );

                                                        if launch_resp.clicked() {
                                                            if is_ready {
                                                                *launch_requested = true;
                                                            } else {
                                                                *out_path_action = crate::app::HubPathAction::Browse;
                                                            }
                                                        }

                                                        ui.add_space(20.0);
                                                        ui.vertical(|ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Durum:").color(theme.text_muted));
                                                                ui.label(
                                                                    egui::RichText::new(format!("{} {}", status.icon(), status.text()))
                                                                        .color(status.color())
                                                                        .strong(),
                                                                );
                                                            });
                                                            let path_disp = if !game_cfg.game_path.is_empty() {
                                                                &game_cfg.game_path
                                                            } else {
                                                                "Henüz dosya yolu tanımlanmadı (Bağlantı Gerekli)"
                                                            };
                                                            ui.label(
                                                                egui::RichText::new(format!("Konum: {}", path_disp))
                                                                    .color(Color32::from_rgb(140, 150, 170))
                                                                    .font(egui::FontId::proportional(11.0)),
                                                            );
                                                        });
                                                    });
                                                });

                                                Self::render_group_card(ui, Some("DOSYA YOLU EŞLEŞTİRME VE BAĞLANTI YÖNETİMİ"), |ui| {
                                                    let (target_fmt, target_engine) = match game.id {
                                                        "gow1" | "gow2" => ("PS2 Disk İmajı (.iso, .chd, .bin)", "PCSX2 Emülasyon Motoru"),
                                                        "gow_coo" | "gow_gos" => ("PSP Disk İmajı (.iso, .cso)", "PPSSPP Emülasyon Motoru"),
                                                        "gow3" => ("PS4 İkili Dosyası (EBOOT.BIN) & Oyun Dizini", "ScreamAngel Native Engine"),
                                                        "gow_a" => ("RPCS3 Oyun Klasörü (PS3_GAME veya PS3_DISC.SFB İçeren Dizin)", "RPCS3 Emülasyon Motoru"),
                                                        _ => ("Oyun Dosyası", "Emülatör"),
                                                    };

                                                    ui.horizontal(|ui| {
                                                        ui.label(egui::RichText::new("🎯 Hedef Format:").strong().color(Color32::WHITE));
                                                        ui.label(egui::RichText::new(target_fmt).color(theme.ps_cyan).strong());
                                                        ui.label(egui::RichText::new("•").color(theme.text_muted));
                                                        ui.label(egui::RichText::new(target_engine).color(Color32::from_rgb(180, 190, 210)));
                                                    });

                                                    ui.add_space(8.0);

                                                    let box_stroke = match status {
                                                        GameLinkStatus::Ready => Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 204, 113, 140)),
                                                        GameLinkStatus::NeedsLinking => Stroke::new(1.0, Color32::from_rgba_unmultiplied(243, 156, 18, 140)),
                                                        GameLinkStatus::NotFound => Stroke::new(1.0, Color32::from_rgba_unmultiplied(231, 76, 60, 180)),
                                                    };

                                                    egui::Frame::canvas(ui.style())
                                                        .fill(Color32::from_rgba_unmultiplied(8, 14, 26, 240))
                                                        .stroke(box_stroke)
                                                        .corner_radius(CornerRadius::same(6))
                                                        .inner_margin(egui::Margin::symmetric(14, 10))
                                                        .show(ui, |ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new(status.icon()).font(egui::FontId::proportional(15.0)).color(status.color()));
                                                                ui.add_space(6.0);
                                                                if game_cfg.game_path.is_empty() {
                                                                    ui.label(
                                                                        egui::RichText::new("Henüz oyun dosya yolu tanımlanmadı. Lütfen aşağıdaki butonları kullanarak oyunu seçin veya sürükleyip bırakın.")
                                                                            .italics()
                                                                            .color(Color32::from_rgb(160, 165, 180))
                                                                            .font(egui::FontId::proportional(13.0)),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        egui::RichText::new(&game_cfg.game_path)
                                                                            .monospace()
                                                                            .color(Color32::WHITE)
                                                                            .font(egui::FontId::monospace(12.5)),
                                                                    );
                                                                }
                                                            });
                                                        });

                                                    ui.add_space(10.0);

                                                    ui.horizontal(|ui| {
                                                        let is_row1_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;

                                                        let browse_btn_label = if game.id == "gow_a" {
                                                            "📂 Ascension Klasörünü Seç"
                                                        } else if game.id == "gow3" {
                                                            "📁 Manuel EBOOT.BIN Seç"
                                                        } else if is_ready {
                                                            "📂 Dosya Yolunu Değiştir"
                                                        } else {
                                                            "📂 Oyunu Seç / Tanımla"
                                                        };

                                                        let is_btn0_focused = is_row1_focused && hub_content_focus_col == 0;
                                                        let browse_resp = Self::render_focus_button(
                                                            ui,
                                                            browse_btn_label,
                                                            Color32::from_rgb(18, 90, 180),
                                                            is_btn0_focused,
                                                            false,
                                                            Vec2::new(180.0, 34.0),
                                                            theme,
                                                        );

                                                        if browse_resp.clicked() {
                                                            audio.play_confirm();
                                                            *out_path_action = crate::app::HubPathAction::Browse;
                                                        }

                                                        if game.id == "gow3" {
                                                            ui.add_space(8.0);
                                                            let is_btn1_focused = is_row1_focused && hub_content_focus_col == 1;
                                                            let scan_resp = Self::render_focus_button(
                                                                ui,
                                                                "🔍 Otomatik Tara (CUSA01715)",
                                                                Color32::from_rgb(20, 120, 90),
                                                                is_btn1_focused,
                                                                false,
                                                                Vec2::new(200.0, 34.0),
                                                                theme,
                                                            );

                                                            if scan_resp.clicked() {
                                                                audio.play_confirm();
                                                                *out_path_action = crate::app::HubPathAction::AutoScanGow3;
                                                            }
                                                        }

                                                        if !game_cfg.game_path.is_empty() && Path::new(&game_cfg.game_path).exists() {
                                                            ui.add_space(8.0);
                                                            let open_col = if game.id == "gow3" { 2 } else { 1 };
                                                            let is_open_focused = is_row1_focused && hub_content_focus_col == open_col;
                                                            let open_resp = Self::render_focus_button(
                                                                ui,
                                                                "📁 Konumu Aç",
                                                                Color32::from_rgb(32, 40, 56),
                                                                is_open_focused,
                                                                false,
                                                                Vec2::new(120.0, 34.0),
                                                                theme,
                                                            );

                                                            if open_resp.clicked() {
                                                                audio.play_confirm();
                                                                *out_path_action = crate::app::HubPathAction::RevealInFileManager;
                                                            }
                                                        }

                                                        if !game_cfg.game_path.is_empty() {
                                                            ui.add_space(8.0);
                                                            let reset_col = if game.id == "gow3" { 3 } else { 2 };
                                                            let is_reset_focused = is_row1_focused && hub_content_focus_col == reset_col;
                                                            let reset_resp = Self::render_focus_button(
                                                                ui,
                                                                "🗑️ Bağlantıyı Sıfırla",
                                                                Color32::from_rgb(45, 15, 20),
                                                                is_reset_focused,
                                                                false,
                                                                Vec2::new(140.0, 34.0),
                                                                theme,
                                                            );

                                                            if reset_resp.clicked() {
                                                                audio.play_confirm();
                                                                *out_path_action = crate::app::HubPathAction::ResetPath;
                                                            }
                                                        }
                                                    });

                                                    ui.add_space(10.0);
                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            egui::RichText::new("💡 İpucu: Desteklenen oyun dosyasını veya klasörünü doğrudan bu pencereye ya da oyun kartına sürükleyip bırakabilirsiniz.")
                                                                .font(egui::FontId::proportional(11.5))
                                                                .color(Color32::from_rgb(140, 155, 180)),
                                                        );
                                                    });
                                                });

                                                if game.id == "gow3" {
                                                    Self::render_group_card(ui, Some("GOW3 BAĞIMSIZ LAUNCHER ÇALIŞTIRICI KONUMU (GOW3-LAUNCHER)"), |ui| {
                                                        let is_custom_l = !game_cfg.emulator_bin.is_empty();
                                                        let l_path_disp = if is_custom_l {
                                                            &game_cfg.emulator_bin
                                                        } else {
                                                            "Varsayılan Sistem / Dahili Launcher (gow3-launcher)"
                                                        };

                                                        let l_stroke = if is_custom_l {
                                                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(46, 204, 113, 140))
                                                        } else {
                                                            Stroke::new(1.0, Color32::from_rgba_unmultiplied(52, 152, 219, 140))
                                                        };

                                                        egui::Frame::canvas(ui.style())
                                                            .fill(Color32::from_rgba_unmultiplied(8, 14, 26, 240))
                                                            .stroke(l_stroke)
                                                            .corner_radius(CornerRadius::same(6))
                                                            .inner_margin(egui::Margin::symmetric(14, 10))
                                                            .show(ui, |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new("🚀").font(egui::FontId::proportional(15.0)));
                                                                    ui.add_space(6.0);
                                                                    ui.label(
                                                                        egui::RichText::new(l_path_disp)
                                                                            .monospace()
                                                                            .color(if is_custom_l { theme.ps_cyan } else { Color32::from_rgb(180, 195, 220) })
                                                                            .font(egui::FontId::monospace(12.5)),
                                                                    );
                                                                });
                                                            });

                                                        ui.add_space(8.0);
                                                        ui.horizontal(|ui| {
                                                            let is_focused_launcher = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                            let is_l_focused = is_focused_launcher && hub_content_focus_col == 0;
                                                            let l_resp = Self::render_focus_button(
                                                                ui,
                                                                "🚀 GOW3 Launcher Seç",
                                                                Color32::from_rgb(26, 80, 150),
                                                                is_l_focused,
                                                                false,
                                                                Vec2::new(180.0, 34.0),
                                                                theme,
                                                            );

                                                            if l_resp.clicked() {
                                                                audio.play_confirm();
                                                                *out_path_action = crate::app::HubPathAction::BrowseGow3Launcher;
                                                            }

                                                            if !game_cfg.emulator_bin.is_empty() {
                                                                ui.add_space(8.0);
                                                                let is_r_focused = is_focused_launcher && hub_content_focus_col == 1;
                                                                let r_resp = Self::render_focus_button(
                                                                    ui,
                                                                    "🗑️ Launcher Yolunu Sıfırla",
                                                                    Color32::from_rgb(45, 15, 20),
                                                                    is_r_focused,
                                                                    false,
                                                                    Vec2::new(180.0, 34.0),
                                                                    theme,
                                                                );

                                                                if r_resp.clicked() {
                                                                    audio.play_confirm();
                                                                    game_cfg.emulator_bin.clear();
                                                                    let _ = config.save(base_dir);
                                                                    *status_msg = Some(("GOW3 Launcher yolu sıfırlandı, sistem varsayılanı kullanılacak.".into(), false));
                                                                }
                                                            }
                                                        });

                                                        ui.add_space(4.0);
                                                        ui.label(
                                                            egui::RichText::new("💡 Farklı bir dizine indirdiğiniz gow3-launcher çalıştırılabilir dosyasını buradan bağımsız olarak belirleyebilirsiniz.")
                                                                .font(egui::FontId::proportional(11.0))
                                                                .color(Color32::from_rgb(140, 150, 170)),
                                                        );
                                                    });
                                                }

                                                Self::render_group_card(ui, Some("DONANIM ALGILAMA VE OTOMATİK OPTİMİZASYON"), |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            egui::RichText::new("Sistem donanımınız başarıyla taranarak en optimum grafik ve performans parametreleri hesaplandı:")
                                                                .color(Color32::from_rgb(175, 180, 195))
                                                                .font(egui::FontId::proportional(12.0)),
                                                        );
                                                        ui.add_space(8.0);

                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("🖥️ Ekran Kartı (GPU):").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(format!("{} ({} MB VRAM)", hardware.gpu_name, hardware.vram_mb)).color(theme.ps_cyan).strong());
                                                        });
                                                        ui.add_space(2.0);
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("🧠 İşlemci (CPU):").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(format!("{} ({}C / {}T) • {}", hardware.cpu_name, hardware.cpu_cores, hardware.cpu_threads, hardware.cpu_grade)).color(Color32::from_rgb(220, 225, 235)));
                                                        });
                                                        ui.add_space(2.0);
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("💾 Sistem Belleği (RAM):").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(format!("{} MB RAM", hardware.ram_mb)).color(Color32::from_rgb(220, 225, 235)));
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("📺 Ekran:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(format!("{} Hz", hardware.refresh_rate_hz)).color(theme.gold).strong());
                                                        });

                                                        ui.add_space(10.0);
                                                        ui.separator();
                                                        ui.add_space(6.0);

                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("🎯 Önerilen Profil:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(hardware.recommended_preset).color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                                                            ui.label(egui::RichText::new(format!("{} FPS", hardware.recommended_fps)).color(theme.ps_cyan));
                                                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                                                            ui.label(egui::RichText::new(hardware.recommended_resolution).color(theme.gold));
                                                        });

                                                        ui.add_space(10.0);

                                                        let is_auto_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow3" { 3 } else { 2 });
                                                        let auto_resp = Self::render_focus_button(
                                                            ui,
                                                            "⚡ Otomatik Donanım Profilini Uygula (Tek Tıkla Optimize Et)",
                                                            Color32::from_rgb(16, 140, 100),
                                                            is_auto_focused,
                                                            false,
                                                            Vec2::new(360.0, 36.0),
                                                            theme,
                                                        );

                                                        if auto_resp.clicked() {
                                                            audio.play_confirm();
                                                            if game.id == "gow1" || game.id == "gow2" {
                                                                if let Some(pcsx2_c) = pcsx2_configs.get_mut(game.id) {
                                                                    pcsx2_c.upscale_multiplier = if hardware.vram_mb >= 6000 { 6 } else { 3 };
                                                                    pcsx2_c.renderer = 14; // Vulkan
                                                                    pcsx2_c.aspect_ratio = "16:9".into();
                                                                    pcsx2_c.max_anisotropy = 16;
                                                                    pcsx2_c.fxaa = true;
                                                                    pcsx2_c.accurate_blending_unit = 2;
                                                                    pcsx2_c.widescreen_patches = true;
                                                                    let _ = pcsx2_c.save_sync(game.id);
                                                                }
                                                                *status_msg = Some(("⚡ PCSX2 için optimize edilmiş donanım profili (Vulkan + 4K/1080p + 16:9) başarıyla uygulandı!".to_string(), false));
                                                            } else if is_psp {
                                                                if let Some(ppsspp_c) = ppsspp_configs.get_mut(game.id) {
                                                                    ppsspp_c.internal_resolution = if hardware.vram_mb >= 4000 { 5 } else { 3 };
                                                                    ppsspp_c.graphics_backend = 3; // Vulkan
                                                                    ppsspp_c.vsync = true;
                                                                    ppsspp_c.anisotropy_level = 4; // 16x
                                                                    ppsspp_c.tex_scaling_level = 3; // 3x
                                                                    ppsspp_c.tex_scaling_type = 0; // xBRZ
                                                                    ppsspp_c.low_latency_present = true;
                                                                    let _ = ppsspp_c.save_sync(game.id);
                                                                }
                                                                *status_msg = Some(("⚡ PPSSPP için optimize edilmiş donanım profili (Vulkan + 5x 1080p + 16x Aniso) uygulandı!".to_string(), false));
                                                            } else if let Some((dir, gow_c)) = gow3_cfg {
                                                                gow_c.graphic_preset = hardware.recommended_preset.to_string();
                                                                gow_c.target_fps = hardware.recommended_fps;
                                                                gow_c.render_resolution = hardware.recommended_resolution.to_string();
                                                                gow_c.dmem_mb = hardware.recommended_dmem as u64;
                                                                gow_c.vram_gc_budget_mb = hardware.recommended_vram_budget as u64;
                                                                let _ = gow_c.save_sync(dir);
                                                                *status_msg = Some(("⚡ GOW3 donanım profili başarıyla uygulandı ve yapılandırmaya kaydedildi!".to_string(), false));
                                                            }
                                                            let _ = config.save(base_dir);
                                                        }
                                                    });
                                                });

                                                Self::render_group_card(ui, Some("OTOMATİK DİZİN VE EMÜLATÖR TARAMASI"), |ui| {
                                                    ui.vertical(|ui| {
                                                        ui.label(
                                                            egui::RichText::new("Sistemde tespit edilen oyun motorları ve emülatörler:")
                                                                .color(Color32::from_rgb(150, 155, 170))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(4.0);

                                                        for (emu_name, emu_path) in available_emulators {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new(format!("● {}", emu_name)).strong().color(Color32::from_rgb(0, 230, 140)));
                                                                ui.label(egui::RichText::new(emu_path).color(theme.text_muted).font(egui::FontId::proportional(11.0)));
                                                            });
                                                        }

                                                        ui.add_space(6.0);
                                                        if ui.button(" ⟳ Emülatörleri ve Dizinleri Yeniden Tara ").clicked() {
                                                            audio.play_confirm();
                                                            if let Some(gow_dir) = scan_for_gow3(base_dir) {
                                                                *status_msg = Some((format!("God of War III dizini bulundu: {}", gow_dir.display()), false));
                                                            } else {
                                                                *status_msg = Some(("Tarama tamamlandı.".to_string(), false));
                                                            }
                                                        }
                                                    });
                                                });
                                            }

                                            // ----------------------------------------------------
                                            // TAB 1: HIZLI AYARLAR (DİNAMİK OYUN & EMÜLATÖR MOTORU)
                                            // ----------------------------------------------------
                                            1 => {
                                                if is_ascension {
                                                    // TAB 1 (ASCENSION): PARAM.SFO & METADATA INSPECTOR
                                                    Self::render_group_card(ui, Some("PLAYSTATION 3 PARAM.SFO METAVERİ ANALİZİ"), |ui| {
                                                        if let Some(sfo) = ascension_sfo {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Seri Kodu / Title ID:").strong().color(Color32::WHITE));
                                                                ui.label(
                                                                    egui::RichText::new(format!("🎮 {}", sfo.title_id))
                                                                        .font(egui::FontId::proportional(15.0))
                                                                        .color(theme.ps_cyan)
                                                                        .strong(),
                                                                );
                                                                ui.add_space(20.0);
                                                                ui.label(egui::RichText::new("Bölge:").strong().color(Color32::WHITE));
                                                                ui.label(
                                                                    egui::RichText::new(sfo.region_name())
                                                                        .font(egui::FontId::proportional(13.5))
                                                                        .color(theme.gold)
                                                                        .strong(),
                                                                );
                                                            });

                                                            ui.add_space(8.0);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Oyun Başlığı:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(&sfo.title).color(Color32::from_rgb(220, 230, 245)).strong());
                                                            });

                                                            ui.add_space(8.0);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Aktif Oyun Sürümü:").strong().color(Color32::WHITE));
                                                                ui.label(
                                                                    egui::RichText::new(format!("v{}", sfo.effective_version()))
                                                                        .font(egui::FontId::proportional(15.0))
                                                                        .color(Color32::from_rgb(0, 230, 140))
                                                                        .strong(),
                                                                );
                                                                ui.add_space(15.0);
                                                                if sfo.is_rpcs3_patch_active {
                                                                    ui.label(
                                                                        egui::RichText::new("✓ RPCS3 dev_hdd0 Yaması Entegre Edildi")
                                                                            .font(egui::FontId::proportional(12.5))
                                                                            .color(Color32::from_rgb(0, 230, 140))
                                                                            .strong(),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        egui::RichText::new("● Orijinal Disk Sürümü (Yamalanmamış)")
                                                                            .font(egui::FontId::proportional(12.5))
                                                                            .color(theme.text_muted),
                                                                    );
                                                                }
                                                                ui.add_space(15.0);
                                                                ui.label(egui::RichText::new("Temel Disk:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(format!("v{}", sfo.disc_version)).color(Color32::from_rgb(180, 185, 195)));
                                                            });

                                                            ui.add_space(8.0);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("Format / Kategori:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(sfo.category_name()).color(theme.ps_cyan));
                                                                if sfo.is_rpcs3_patch_active {
                                                                    ui.add_space(15.0);
                                                                    ui.label(egui::RichText::new("RPCS3 Yama Dizini:").strong().color(Color32::WHITE));
                                                                    let p_str = sfo.rpcs3_patch_path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "~/.config/rpcs3/dev_hdd0/game/BCES01741".into());
                                                                    ui.label(egui::RichText::new(p_str).font(egui::FontId::monospace(11.0)).color(Color32::from_rgb(180, 210, 255)));
                                                                }
                                                            });

                                                            if !sfo.ps3_system_ver.is_empty() {
                                                                ui.add_space(8.0);
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new("Gerekli PS3 Firmware:").strong().color(Color32::WHITE));
                                                                    ui.label(egui::RichText::new(format!("v{}", sfo.ps3_system_ver)).color(Color32::from_rgb(255, 180, 80)));
                                                                });
                                                            }
                                                        } else {
                                                            ui.label(
                                                                egui::RichText::new("⚠️ PARAM.SFO henüz okunamadı. Lütfen geçerli bir Ascension oyun klasörü seçin.")
                                                                    .color(Color32::from_rgb(255, 180, 80)),
                                                            );
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("OYUN DİZİN YAPISI VE BİÇİM DOĞRULAMA (VALIDATION)"), |ui| {
                                                        let p = Path::new(&game_cfg.game_path);
                                                        let has_sfb = p.join("PS3_DISC.SFB").is_file() || p.join("ps3_disc.sfb").is_file();
                                                        let has_game = p.join("PS3_GAME").is_dir();
                                                        let has_eboot = p.join("PS3_GAME/USRDIR/EBOOT.BIN").is_file();

                                                        ui.vertical(|ui| {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new(if has_sfb { "✓ PS3_DISC.SFB Başlık Dosyası" } else { "✕ PS3_DISC.SFB Eksik" })
                                                                    .color(if has_sfb { Color32::from_rgb(0, 230, 140) } else { Color32::from_rgb(255, 80, 80) }));
                                                                ui.add_space(20.0);
                                                                ui.label(egui::RichText::new(if has_game { "✓ PS3_GAME Ana Dizini" } else { "✕ PS3_GAME Eksik" })
                                                                    .color(if has_game { Color32::from_rgb(0, 230, 140) } else { Color32::from_rgb(255, 80, 80) }));
                                                                ui.add_space(20.0);
                                                                ui.label(egui::RichText::new(if has_eboot { "✓ EBOOT.BIN İkili Dosyası" } else { "✕ EBOOT.BIN Eksik" })
                                                                    .color(if has_eboot { Color32::from_rgb(0, 230, 140) } else { Color32::from_rgb(255, 80, 80) }));
                                                            });

                                                            ui.add_space(8.0);
                                                            if has_sfb && has_game {
                                                                ui.label(
                                                                    egui::RichText::new("● Tam ve Doğrulanmış PlayStation 3 Blu-ray Disc Yapısı (RPCS3 Doğrudan Başlatmaya Hazır)")
                                                                        .font(egui::FontId::proportional(12.0))
                                                                        .color(Color32::from_rgb(0, 230, 140))
                                                                        .strong(),
                                                                );
                                                            } else {
                                                                ui.label(
                                                                    egui::RichText::new("⚠️ Klasör yapısı eksik veya uyumsuz. Lütfen içinde PS3_GAME klasörü veya PS3_DISC.SFB bulunan ana dizini seçin.")
                                                                        .font(egui::FontId::proportional(11.5))
                                                                        .color(Color32::from_rgb(255, 180, 80)),
                                                                );
                                                            }
                                                        });
                                                    });
                                                } else if game.id == "gow1" || game.id == "gow2" {
                                                    // PCSX2 GRAPHICS & RENDERING ENGINE
                                                    if let Some(pcsx2_c) = pcsx2_configs.get_mut(game.id) {
                                                        Self::render_group_card(ui, Some("PCSX2 DAHİLİ ÇÖZÜNÜRLÜK (INTERNAL RESOLUTION / SCALING)"), |ui| {
                                                            ui.label(
                                                                egui::RichText::new("PCSX2 render çözünürlüğünü ekranınıza uygun olarak ölçeklendirin:")
                                                                    .color(Color32::from_rgb(160, 165, 180))
                                                                    .font(egui::FontId::proportional(11.5)),
                                                            );
                                                            ui.add_space(6.0);

                                                            let res_options = [
                                                                (1, "1x Native (~480p)"),
                                                                (2, "2x (720p HD)"),
                                                                (3, "3x (1080p FHD)"),
                                                                (4, "4x (1440p 2K)"),
                                                                (6, "6x (2160p 4K UHD)"),
                                                                (8, "8x (2880p 5K)"),
                                                            ];

                                                            let is_res_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            ui.horizontal_wrapped(|ui| {
                                                                for (col_idx, (mult, label)) in res_options.iter().enumerate() {
                                                                    let is_sel = pcsx2_c.upscale_multiplier == *mult;
                                                                    let is_btn_focused = is_res_focused && hub_content_focus_col == col_idx;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        label,
                                                                        col,
                                                                        is_btn_focused,
                                                                        is_sel,
                                                                        Vec2::new(130.0, 32.0),
                                                                        theme,
                                                                    );

                                                                    if resp.clicked() {
                                                                        audio.play_confirm();
                                                                        pcsx2_c.upscale_multiplier = *mult;
                                                                        let _ = pcsx2_c.save_sync(game.id);
                                                                        *status_msg = Some((format!("PCSX2 çözünürlüğü '{}' yapıldı!", label), false));
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("EN-BOY ORANI VE GÖRÜNTÜ GELİŞTİRMELERİ"), |ui| {
                                                            let is_aspect_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                            ui.horizontal(|ui| {
                                                                for (col_idx, (ratio, label)) in [("16:9", "16:9 Geniş Ekran"), ("4:3", "4:3 Standart"), ("Auto 4:3/16:9", "Otomatik")].iter().enumerate() {
                                                                    let is_sel = pcsx2_c.aspect_ratio == *ratio;
                                                                    let is_btn_focused = is_aspect_focused && hub_content_focus_col == col_idx;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        label,
                                                                        col,
                                                                        is_btn_focused,
                                                                        is_sel,
                                                                        Vec2::new(135.0, 32.0),
                                                                        theme,
                                                                    );

                                                                    if resp.clicked() {
                                                                        audio.play_confirm();
                                                                        pcsx2_c.aspect_ratio = ratio.to_string();
                                                                        let _ = pcsx2_c.save_sync(game.id);
                                                                        *status_msg = Some((format!("En-boy oranı '{}' yapıldı!", label), false));
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("PCSX2 GRAFİK İŞLEME MOTORU (RENDERER)"), |ui| {
                                                            let renderers = [
                                                                (14, "Vulkan (Önerilen)"),
                                                                (13, "OpenGL"),
                                                                (11, "Direct3D 11"),
                                                                (12, "Direct3D 12"),
                                                                (15, "Yazılımsal"),
                                                                (-1, "Otomatik"),
                                                            ];

                                                            let is_rend_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                            ui.horizontal_wrapped(|ui| {
                                                                for (col_idx, (code, label)) in renderers.iter().enumerate() {
                                                                    let is_sel = pcsx2_c.renderer == *code;
                                                                    let is_btn_focused = is_rend_focused && hub_content_focus_col == col_idx;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        label,
                                                                        col,
                                                                        is_btn_focused,
                                                                        is_sel,
                                                                        Vec2::new(130.0, 32.0),
                                                                        theme,
                                                                    );

                                                                    if resp.clicked() {
                                                                        audio.play_confirm();
                                                                        pcsx2_c.renderer = *code;
                                                                        let _ = pcsx2_c.save_sync(game.id);
                                                                        *status_msg = Some((format!("PCSX2 render motoru '{}' yapıldı!", label), false));
                                                                    }
                                                                }
                                                            });

                                                            ui.add_space(8.0);
                                                            let is_fxaa_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                            if Self::render_focus_toggle_row(ui, "FXAA Kenar Yumuşatma", "Piksel tırtıklanmalarını azaltarak pürüzsüzleştirir.", &mut pcsx2_c.fxaa, is_fxaa_focused) {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }
                                                            let is_wide_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                            if Self::render_focus_toggle_row(ui, "Geniş Ekran Yamaları (Widescreen Patches)", "16:9 oranında oyun dünyasını esnetmeden gerçek geniş açı sağlar.", &mut pcsx2_c.widescreen_patches, is_wide_focused) {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }
                                                            let is_vsync_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                            if Self::render_focus_toggle_row(ui, "Dikey Senkronizasyon (V-Sync)", "Kare yırtılmalarını önler.", &mut pcsx2_c.vsync, is_vsync_focused) {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }

                                                            let is_achieve_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                            if Self::render_focus_toggle_row(ui, "RetroAchievements (PCSX2 Başarımları)", "PCSX2 RetroAchievements sistemini etkinleştirir / kapatır.", &mut pcsx2_c.achievements_enabled, is_achieve_focused) {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }
                                                        });
                                                    }
                                                } else if is_psp {
                                                    // PPSSPP GRAPHICS & RENDERING ENGINE
                                                    let p_cfg = ppsspp_configs.entry(game.id.to_string()).or_default();
                                                    let mut p_changed = false;

                                                    Self::render_group_card(ui, Some("PPSSPP DAHİLİ ÇÖZÜNÜRLÜK (INTERNAL RESOLUTION / RENDERING SCALE)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("PPSSPP render çözünürlüğünü ekranınıza uygun olarak ölçeklendirin:")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(6.0);

                                                        let res_options = [
                                                            (1, "1x (480x272)"),
                                                            (2, "2x (960x544)"),
                                                            (3, "3x (720p HD)"),
                                                            (4, "4x (1088x616)"),
                                                            (5, "5x (1080p FHD)"),
                                                            (6, "6x (1440x816)"),
                                                            (8, "8x (1440p 2K)"),
                                                            (10, "10x (2160p 4K)"),
                                                        ];

                                                        let is_res_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        ui.horizontal_wrapped(|ui| {
                                                            for (col_idx, (res, label)) in res_options.iter().enumerate() {
                                                                let is_sel = p_cfg.internal_resolution == *res;
                                                                let is_btn_focused = is_res_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(115.0, 32.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.internal_resolution = *res;
                                                                    p_changed = true;
                                                                    *status_msg = Some((format!("PPSSPP dahili çözünürlüğü '{}' yapıldı!", label), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("PPSSPP GRAFİK İŞLEME MOTORU (BACKEND)"), |ui| {
                                                        let backends = [(3, "Vulkan (Önerilen)"), (0, "OpenGL")];
                                                        let is_be_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                        ui.horizontal(|ui| {
                                                            for (col_idx, (code, label)) in backends.iter().enumerate() {
                                                                let is_sel = p_cfg.graphics_backend == *code;
                                                                let is_btn_focused = is_be_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(160.0, 32.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.graphics_backend = *code;
                                                                    p_changed = true;
                                                                    *status_msg = Some((format!("PPSSPP grafik motoru '{}' yapıldı!", label), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("GÖRÜNTÜ, SENKRONİZASYON VE TAM EKRAN"), |ui| {
                                                        let is_vsync_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                        if Self::render_focus_toggle_row(ui, "Dikey Senkronizasyon (V-Sync)", "Kare yırtılmalarını önler ve monitör yenileme hızına kilitler.", &mut p_cfg.vsync, is_vsync_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }
                                                        let is_ll_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                        if Self::render_focus_toggle_row(ui, "Düşük Gecikmeli Sunum (Low Latency Present)", "Girdi gecikmesini (input lag) en aza indirir.", &mut p_cfg.low_latency_present, is_ll_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }
                                                        let is_crop_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                        if Self::render_focus_toggle_row(ui, "16:9 Ekran Kırpma (Display Crop to 16:9)", "Oyun çerçevesini modern 16:9 monitörlere tam sığdırır.", &mut p_cfg.display_crop_16_9, is_crop_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }
                                                        let is_fs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                        if Self::render_focus_toggle_row(ui, "Tam Ekran Modu", "Oyunu tam ekran başlatır.", &mut game_cfg.fullscreen, is_fs_focused) {
                                                            audio.play_confirm();
                                                            p_cfg.fullscreen = game_cfg.fullscreen;
                                                            p_changed = true;
                                                            let _ = config.save(base_dir);
                                                        }
                                                        #[cfg(not(windows))]
                                                        {
                                                            let is_gm_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                            let (gm_title, gm_desc) = crate::platform::gamemode_ui_labels();
                                                            if Self::render_focus_toggle_row(ui, gm_title, gm_desc, &mut game_cfg.gamemode_enabled, is_gm_focused) {
                                                                audio.play_confirm();
                                                                let _ = config.save(base_dir);
                                                                *status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if game_cfg.gamemode_enabled { "AÇIK" } else { "KAPALI" }, if game_cfg.gamemode_enabled { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                                                            }
                                                        }
                                                    });

                                                    if p_changed {
                                                        let _ = p_cfg.save_sync(game.id);
                                                    }
                                                } else if game.id == "gow3" {
                                                    // GOW 3 RESOLUTION SELECTOR ("KAÇ P OYNANACAĞI")
                                                    let is_res_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                    Self::render_group_card(ui, Some("ÇÖZÜNÜRLÜK (RENDER RESOLUTION - KAÇ P OYNANACAĞI)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("God of War III dahili render ve pencere çözünürlüğünü seçin (ini ve run.sh motoruna doğrudan enjekte edilir):")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(6.0);

                                                        let res_options = [
                                                            ("480p", "480p (854x480 - Düşük Güç)"),
                                                            ("720p", "720p (1280x720 - HD)"),
                                                            ("800p", "800p (1280x800 - Steam Deck)"),
                                                            ("1080p", "1080p (1920x1080 - Native)"),
                                                            ("1440p", "1440p (2560x1440 - 2K)"),
                                                            ("4K", "4K (3840x2160 - UHD)"),
                                                        ];
                                                        let cur_res = gow3_cfg.as_ref().map(|(_, c)| c.render_resolution.clone()).unwrap_or_else(|| "1080p".into());

                                                        ui.horizontal_wrapped(|ui| {
                                                            for (col_idx, (code, label)) in res_options.iter().enumerate() {
                                                                let is_sel = cur_res == *code || (*code == "1080p" && cur_res == "native");
                                                                let is_btn_focused = is_res_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };

                                                                let btn_resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(150.0, 32.0),
                                                                    theme,
                                                                );

                                                                if btn_resp.clicked() {
                                                                    audio.play_confirm();
                                                                    if let Some((dir, gow_c)) = gow3_cfg {
                                                                        gow_c.render_resolution = code.to_string();
                                                                        let _ = gow_c.save_sync(dir);
                                                                    }
                                                                    *status_msg = Some((format!("GOW3 çözünürlüğü '{}' yapıldı!", label), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    // GOW 3 FPS SELECTOR & FRAME PACING
                                                    let is_fps_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                    Self::render_group_card(ui, Some("KARE HIZI VE HEDEF FPS (FPS SELECTOR & FRAME PACING)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("Seçilen kare hızı doğrudan oyun motoruna (engine_fps / fps_limit) ve çalıştırma betiğine enjekte edilir:")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(6.0);

                                                        let fps_options = [30, 60, 120, 144, 165, 240];
                                                        let cur_fps = gow3_cfg.as_ref().map(|(_, c)| c.target_fps).unwrap_or(60);

                                                        ui.horizontal(|ui| {
                                                            for (col_idx, fps) in fps_options.iter().enumerate() {
                                                                let is_sel = cur_fps == *fps;
                                                                let is_btn_focused = is_fps_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let btn_resp = Self::render_focus_button(
                                                                    ui,
                                                                    &format!("{} FPS", fps),
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(88.0, 32.0),
                                                                    theme,
                                                                );

                                                                if btn_resp.clicked() {
                                                                    audio.play_confirm();
                                                                    if let Some((dir, gow_c)) = gow3_cfg {
                                                                        gow_c.target_fps = *fps;
                                                                        let _ = gow_c.save_sync(dir);
                                                                    }
                                                                    *status_msg = Some((format!("Hedef kare hızı {} FPS olarak ayarlandı ve enjekte edildi!", fps), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    let is_preset_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                    Self::render_group_card(ui, Some("GRAFİK ÖN AYARI"), |ui| {
                                                        let presets = [
                                                            ("Düşük (Low)", "Eski sistemler ve düşük güç"),
                                                            ("Dengeli (Balanced)", "60 FPS akıcı ve stabil deneyim"),
                                                            ("Yüksek (High)", "Yüksek doku ve net gölgeler"),
                                                            ("Ultra", "Maksimum görsel kalite"),
                                                        ];
                                                        let cur_preset = gow3_cfg.as_ref().map(|(_, c)| c.graphic_preset.clone()).unwrap_or_else(|| "Balanced".into());
                                                        ui.horizontal(|ui| {
                                                            for (col_idx, (name, _desc)) in presets.iter().enumerate() {
                                                                let prefix = name.chars().take(3).collect::<String>().to_lowercase();
                                                                let is_sel = cur_preset.to_lowercase().contains(&prefix);
                                                                let is_btn_focused = is_preset_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let btn_resp = Self::render_focus_button(
                                                                    ui,
                                                                    name,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(120.0, 32.0),
                                                                    theme,
                                                                );
                                                                if btn_resp.clicked() {
                                                                    audio.play_confirm();
                                                                    if let Some((dir, gow_c)) = gow3_cfg {
                                                                        gow_c.apply_preset(name);
                                                                        let _ = gow_c.save_sync(dir);
                                                                        *status_msg = Some((format!("Ön ayar '{}' uygulandı!", name), false));
                                                                    } else {
                                                                        *status_msg = Some(("GOW3 yapılandırma dosyası (gow3.ini) bulunamadı!".into(), true));
                                                                    }
                                                                }
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("GÖRÜNTÜ VE ÇÖZÜNÜRLÜK"), |ui| {
                                                        if let Some((dir, gow_c)) = gow3_cfg {
                                                            let is_v_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                            if Self::render_focus_toggle_row(ui, "Dikey Senkronizasyon (V-Sync)", "Ekran yırtılmalarını önler ve kare hızını sabitler.", &mut gow_c.vsync, is_v_focused) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                            let is_fsr_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                            if Self::render_focus_toggle_row(ui, "AMD FidelityFX Super Resolution (FSR)", "Görüntüyü yapay zeka ile ölçeklendirerek FPS artışı sağlar.", &mut gow_c.fsr_enabled, is_fsr_focused) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                        }
                                                        let is_fs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                        if Self::render_focus_toggle_row(ui, "Tam Ekran Modu", "Oyunu tam ekran olarak çalıştırır.", &mut game_cfg.fullscreen, is_fs_focused) {
                                                            audio.play_confirm();
                                                            let _ = config.save(base_dir);
                                                        }
                                                        #[cfg(not(windows))]
                                                        {
                                                            let is_gm_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                            let (gm_title, gm_desc) = crate::platform::gamemode_ui_labels();
                                                            if Self::render_focus_toggle_row(ui, gm_title, gm_desc, &mut game_cfg.gamemode_enabled, is_gm_focused) {
                                                                audio.play_confirm();
                                                                let _ = config.save(base_dir);
                                                                *status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if game_cfg.gamemode_enabled { "AÇIK" } else { "KAPALI" }, if game_cfg.gamemode_enabled { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                                                            }
                                                        }
                                                    });

                                                    if let Some((gow3_dir, _)) = gow3_cfg {
                                                        Self::render_gow3_import_card(
                                                            ui,
                                                            gow3_dir,
                                                            import_source_path,
                                                            import_in_progress,
                                                            import_rx,
                                                            audio,
                                                            status_msg,
                                                            hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 7,
                                                            hub_content_focus_col,
                                                            theme,
                                                        );
                                                    }
                                                } else {
                                                    // Generic Emulator Graphics
                                                    Self::render_group_card(ui, Some("EMÜLATÖR ÇALIŞTIRMA VE PERFORMANS MODU"), |ui| {
                                                        let is_fs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow1" || game.id == "gow2" { 7 } else if is_psp { 5 } else { 0 });
                                                        if Self::render_focus_toggle_row(ui, "Tam Ekran Modu", "Oyunu tam ekran olarak çalıştırır.", &mut game_cfg.fullscreen, is_fs_focused) {
                                                            audio.play_confirm();
                                                            let _ = config.save(base_dir);
                                                        }
                                                        #[cfg(not(windows))]
                                                        {
                                                            let is_gm_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow1" || game.id == "gow2" { 8 } else if is_psp { 6 } else { 1 });
                                                            let (gm_title, gm_desc) = crate::platform::gamemode_ui_labels();
                                                            if Self::render_focus_toggle_row(ui, gm_title, gm_desc, &mut game_cfg.gamemode_enabled, is_gm_focused) {
                                                                audio.play_confirm();
                                                                let _ = config.save(base_dir);
                                                                *status_msg = Some((format!("GameMode {}: Oyun başlatılırken {} kullanılacak.", if game_cfg.gamemode_enabled { "AÇIK" } else { "KAPALI" }, if game_cfg.gamemode_enabled { crate::platform::gamemode_engine_name() } else { "standart mod" }), false));
                                                            }
                                                        }
                                                    });
                                                }

                                                Self::render_group_card(ui, Some("SES SEVİYELERİ"), |ui| {
                                                    let is_sfx_tog_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow3" { 8 } else if game.id == "gow1" || game.id == "gow2" { 9 } else if is_psp { 7 } else { 2 });
                                                    if Self::render_focus_toggle_row(ui, "Ses Efektleri (SFX)", "Arayüz tıklama ve geçiş seslerini açar/kapatır.", &mut config.sound_effects_enabled, is_sfx_tog_focused) {
                                                        audio.sfx_enabled = config.sound_effects_enabled;
                                                        let _ = config.save(base_dir);
                                                    }
                                                    let sfx_pct = format!("%{:.0}", config.sfx_volume * 100.0);
                                                    let is_sfx_slider_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow3" { 9 } else if game.id == "gow1" || game.id == "gow2" { 10 } else if is_psp { 8 } else { 3 });
                                                    if Self::render_focus_slider_row(ui, "SFX Ses Düzeyi", "Arayüz ses efektlerinin seviyesi", &sfx_pct, egui::Slider::new(&mut config.sfx_volume, 0.0..=1.0).show_value(false), is_sfx_slider_focused) {
                                                        audio.set_sfx_volume(config.sfx_volume);
                                                        let _ = config.save(base_dir);
                                                    }
                                                    let mus_pct = format!("%{:.0}", config.music_volume * 100.0);
                                                    let is_mus_slider_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (if game.id == "gow3" { 10 } else if game.id == "gow1" || game.id == "gow2" { 11 } else if is_psp { 9 } else { 4 });
                                                    if Self::render_focus_slider_row(ui, "Müzik Ses Düzeyi", "Arka plan menü müziği seviyesi", &mus_pct, egui::Slider::new(&mut config.music_volume, 0.0..=1.0).show_value(false), is_mus_slider_focused) {
                                                        audio.set_music_volume(config.music_volume);
                                                        let _ = config.save(base_dir);
                                                    }
                                                });
                                            }

                                            // ----------------------------------------------------
                                            // TAB 2: GELİŞMİŞ MOTOR AYARLARI
                                            // ----------------------------------------------------
                                            2 => {
                                                if is_ascension {
                                                    // TAB 2 (ASCENSION): PER-GAME RPCS3 CONFIG OVERRIDE
                                                    let mut cfg_changed = false;

                                                    Self::render_group_card(ui, Some("İŞLEMCİ (CPU) EMÜLASYON PARAMETRELERİ"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("PPU / SPU Kod Çözücü:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new("Recompiler (LLVM) [Dinamik Derleyici]").color(theme.ps_cyan).strong());
                                                        });

                                                        ui.add_space(8.0);
                                                        ui.horizontal(|ui| {
                                                            let is_spu_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            ui.label(egui::RichText::new("SPU Blok Boyutu (SPU Block Size):").strong().color(Color32::WHITE));
                                                            ui.add_space(10.0);
                                                            for (col_idx, opt) in ["Mega", "Safe"].iter().enumerate() {
                                                                let is_sel = ascension_rpcs3_cfg.spu_block_size == *opt;
                                                                let is_btn_focused = is_spu_focused && hub_content_focus_col == col_idx;
                                                                let fill = if is_sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(38, 42, 54) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    if *opt == "Mega" { "Mega (Ascension için Önerilen)" } else { "Safe" },
                                                                    fill,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(if *opt == "Mega" { 240.0 } else { 90.0 }, 30.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    ascension_rpcs3_cfg.spu_block_size = opt.to_string();
                                                                    cfg_changed = true;
                                                                }
                                                                ui.add_space(8.0);
                                                            }
                                                        });

                                                        ui.add_space(8.0);
                                                        let is_th_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                        let th_str = if ascension_rpcs3_cfg.preferred_spu_threads == 0 { "0 (Otomatik)".to_string() } else { format!("{} İş Parçacığı", ascension_rpcs3_cfg.preferred_spu_threads) };
                                                        if Self::render_focus_slider_row(ui, "Tercih Edilen SPU İş Parçacığı (Threads)", "0 = Otomatik. Sistem çekirdeklerine göre dinamik optimize edilir.", &th_str, egui::Slider::new(&mut ascension_rpcs3_cfg.preferred_spu_threads, 0..=6).show_value(false), is_th_focused) {
                                                            cfg_changed = true;
                                                        }

                                                        ui.add_space(8.0);
                                                        let is_ld_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                        if Self::render_focus_toggle_row(ui, "SPU Döngü Algılama (Loop Detection)", "Gereksiz SPU döngülerini atlayarak CPU yükünü hafifletir.", &mut ascension_rpcs3_cfg.spu_loop_detection, is_ld_focused) {
                                                            cfg_changed = true;
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("GRAFİK VE GÖRSEL İŞLEME (VULKAN & RESOLUTION)"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Grafik İşleme Motoru (Renderer):").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new("Vulkan (Yüksek Performans)").color(Color32::from_rgb(0, 230, 140)).strong());
                                                        });

                                                        ui.add_space(10.0);
                                                        ui.label(egui::RichText::new("Çözünürlük Ölçeği (Resolution Scale):").strong().color(Color32::WHITE));
                                                        ui.add_space(4.0);
                                                        let res_options = [
                                                            (100, "100% (720p HD)"),
                                                            (150, "150% (1080p FHD - Önerilen)"),
                                                            (200, "200% (1440p 2K)"),
                                                            (300, "300% (2160p 4K UHD)"),
                                                        ];

                                                        let is_sc_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                        ui.horizontal_wrapped(|ui| {
                                                            for (col_idx, (scale, label)) in res_options.iter().enumerate() {
                                                                let is_sel = ascension_rpcs3_cfg.resolution_scale == *scale;
                                                                let is_btn_focused = is_sc_focused && hub_content_focus_col == col_idx;
                                                                let fill = if is_sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(38, 42, 54) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    fill,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(170.0, 32.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    ascension_rpcs3_cfg.resolution_scale = *scale;
                                                                    cfg_changed = true;
                                                                }
                                                                ui.add_space(6.0);
                                                            }
                                                        });

                                                        ui.add_space(10.0);
                                                        let is_th_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Çözünürlük Ölçek Eşiği (Threshold):").strong().color(Color32::WHITE));
                                                            ui.add_space(10.0);
                                                            for (col_idx, th) in [16, 128, 512].iter().enumerate() {
                                                                let is_sel = ascension_rpcs3_cfg.resolution_threshold == *th;
                                                                let is_btn_focused = is_th_focused && hub_content_focus_col == col_idx;
                                                                let fill = if is_sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(38, 42, 54) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    &format!("{}x{}", th, th),
                                                                    fill,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(75.0, 30.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    ascension_rpcs3_cfg.resolution_threshold = *th;
                                                                    cfg_changed = true;
                                                                }
                                                                ui.add_space(6.0);
                                                            }
                                                        });

                                                        ui.add_space(8.0);
                                                        let is_vs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Dikey Senkronizasyon (VSync):").strong().color(Color32::WHITE));
                                                            ui.add_space(10.0);
                                                            for (col_idx, mode) in ["Adaptive", "On", "Off"].iter().enumerate() {
                                                                let is_sel = ascension_rpcs3_cfg.vsync_mode == *mode;
                                                                let is_btn_focused = is_vs_focused && hub_content_focus_col == col_idx;
                                                                let fill = if is_sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(38, 42, 54) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    mode,
                                                                    fill,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(90.0, 30.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    ascension_rpcs3_cfg.vsync_mode = mode.to_string();
                                                                    cfg_changed = true;
                                                                }
                                                                ui.add_space(6.0);
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("KRİTİK ASCENSION PERFORMANS & STABİLİTE MOTORU"), |ui| {
                                                        let is_zc_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                        if Self::render_focus_toggle_row(
                                                            ui,
                                                            "Relaxed ZCULL Sync (Kritik Performans Kilidi!)",
                                                            "Ascension'daki devasa FPS düşüşlerini önler ve kare hızını 2 katına çıkarır (Önerilen: Açık).",
                                                            &mut ascension_rpcs3_cfg.relaxed_zcull,
                                                            is_zc_focused,
                                                        ) {
                                                            cfg_changed = true;
                                                        }

                                                        ui.add_space(6.0);
                                                        let is_rsx_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 7;
                                                        if Self::render_focus_toggle_row(
                                                            ui,
                                                            "Multithreaded RSX (Çok Çekirdekli GPU İşleme)",
                                                            "Vulkan komutlarını bağımsız RSX iş parçacığında işler; %25+ FPS kazancı sağlar (Önerilen: Açık).",
                                                            &mut ascension_rpcs3_cfg.multithreaded_rsx,
                                                            is_rsx_focused,
                                                        ) {
                                                            cfg_changed = true;
                                                        }

                                                        ui.add_space(6.0);
                                                        let is_wcb_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 8;
                                                        if Self::render_focus_toggle_row(
                                                            ui,
                                                            "Write Color Buffers (WCB - Doku Düzeltme)",
                                                            "Kratos'un karakter modelindeki ve ışıklandırmadaki kaplama yırtılmalarını giderir (Önerilen: Açık).",
                                                            &mut ascension_rpcs3_cfg.write_color_buffers,
                                                            is_wcb_focused,
                                                        ) {
                                                            cfg_changed = true;
                                                        }

                                                        ui.add_space(6.0);
                                                        if Self::render_toggle_row(
                                                            ui,
                                                            "Async Texture Streaming (Eşzamansız Doku Akışı)",
                                                            "Oyun içindeki anlık kaplama yükleme takılmalarını engeller (Önerilen: Açık).",
                                                            &mut ascension_rpcs3_cfg.async_texture_streaming,
                                                        ) {
                                                            cfg_changed = true;
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("GELİŞMİŞ ZAMANLAMA VE VBLANK FREKANSI"), |ui| {
                                                        let is_wake_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 9;
                                                        let wake_str = format!("{} μs", ascension_rpcs3_cfg.driver_wake_delay);
                                                        let mut delay_f = ascension_rpcs3_cfg.driver_wake_delay as f32;
                                                        if Self::render_focus_slider_row(ui, "Sürücü Uyandırma Gecikmesi (Driver Wake-Up Delay)", "Ascension için önerilen: 200 μs (Thread senkronizasyonu)", &wake_str, egui::Slider::new(&mut delay_f, 100.0..=600.0).show_value(false), is_wake_focused) {
                                                            ascension_rpcs3_cfg.driver_wake_delay = delay_f as u32;
                                                            cfg_changed = true;
                                                        }

                                                        ui.add_space(8.0);
                                                        let is_vb_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 10;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("VBlank Frekansı:").strong().color(Color32::WHITE));
                                                            ui.add_space(10.0);
                                                            for (col_idx, hz) in [60, 120].iter().enumerate() {
                                                                let is_sel = ascension_rpcs3_cfg.vblank_rate == *hz;
                                                                let is_btn_focused = is_vb_focused && hub_content_focus_col == col_idx;
                                                                let fill = if is_sel { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(38, 42, 54) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    &format!("{} Hz", hz),
                                                                    fill,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(75.0, 30.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    ascension_rpcs3_cfg.vblank_rate = *hz;
                                                                    cfg_changed = true;
                                                                }
                                                                ui.add_space(6.0);
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("YAPILANDIRMA KAYDETME"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            let is_save_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 11;
                                                            let save_resp = Self::render_focus_button(
                                                                ui,
                                                                " 💾 RPCS3 Özel Yapılandırmasını Kaydet ",
                                                                Color32::from_rgb(16, 130, 90),
                                                                is_save_focused,
                                                                false,
                                                                Vec2::new(340.0, 38.0),
                                                                theme,
                                                            );

                                                            if save_resp.clicked() || cfg_changed {
                                                                *out_ascension_action = AscensionHubAction::SaveConfig;
                                                            }

                                                            ui.add_space(16.0);
                                                            let title_id_display = ascension_sfo.as_ref().map(|s| s.title_id.as_str()).unwrap_or("BCES01741");
                                                            ui.label(
                                                                egui::RichText::new(format!("Hedef: ~/.config/rpcs3/custom_configs/config_{}.yml", title_id_display))
                                                                    .font(egui::FontId::monospace(11.0))
                                                                    .color(theme.text_muted),
                                                            );
                                                        });
                                                    });
                                                } else if game.id == "gow1" || game.id == "gow2" {
                                                    // PCSX2 ADVANCED MOTOR PARAMETERS
                                                    if let Some(pcsx2_c) = pcsx2_configs.get_mut(game.id) {
                                                        Self::render_group_card(ui, Some("ANİZOTROPİK DOKU FİLTRELEME (ANISOTROPIC FILTERING)"), |ui| {
                                                            ui.label(
                                                                egui::RichText::new("Açılı zemin ve uzak dokuların netliğini artırır:")
                                                                    .color(Color32::from_rgb(160, 165, 180))
                                                                    .font(egui::FontId::proportional(11.5)),
                                                            );
                                                            ui.add_space(6.0);

                                                            let aniso_options = [
                                                                (0, "Kapalı (Off)"),
                                                                (2, "2x"),
                                                                (4, "4x"),
                                                                (8, "8x"),
                                                                (16, "16x (Maksimum)"),
                                                            ];

                                                            let is_aniso_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            ui.horizontal(|ui| {
                                                                for (col_idx, (val, label)) in aniso_options.iter().enumerate() {
                                                                    let is_sel = pcsx2_c.max_anisotropy == *val;
                                                                    let is_btn_focused = is_aniso_focused && hub_content_focus_col == col_idx;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        label,
                                                                        col,
                                                                        is_btn_focused,
                                                                        is_sel,
                                                                        Vec2::new(100.0, 32.0),
                                                                        theme,
                                                                    );

                                                                    if resp.clicked() {
                                                                        audio.play_confirm();
                                                                        pcsx2_c.max_anisotropy = *val;
                                                                        let _ = pcsx2_c.save_sync(game.id);
                                                                        *status_msg = Some((format!("Anizotropik filtreleme '{}' yapıldı!", label), false));
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        Self::render_group_card(ui, Some("DOKU KARIŞTIRMA HASSASİYETİ (BLENDING ACCURACY)"), |ui| {
                                                            ui.label(
                                                                egui::RichText::new("Grafik efektleri ve alfa katmanlarının PS2 donanım hassasiyeti:")
                                                                    .color(Color32::from_rgb(160, 165, 180))
                                                                    .font(egui::FontId::proportional(11.5)),
                                                            );
                                                            ui.add_space(6.0);

                                                            let blend_options = [
                                                                (0, "Minimum"),
                                                                (1, "Temel"),
                                                                (2, "Orta (Dengeli)"),
                                                                (3, "Yüksek"),
                                                                (4, "Ultra"),
                                                            ];

                                                            let is_blend_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                            ui.horizontal(|ui| {
                                                                for (col_idx, (val, label)) in blend_options.iter().enumerate() {
                                                                    let is_sel = pcsx2_c.accurate_blending_unit == *val;
                                                                    let is_btn_focused = is_blend_focused && hub_content_focus_col == col_idx;
                                                                    let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        label,
                                                                        col,
                                                                        is_btn_focused,
                                                                        is_sel,
                                                                        Vec2::new(100.0, 32.0),
                                                                        theme,
                                                                    );

                                                                    if resp.clicked() {
                                                                        audio.play_confirm();
                                                                        pcsx2_c.accurate_blending_unit = *val;
                                                                        let _ = pcsx2_c.save_sync(game.id);
                                                                        *status_msg = Some((format!("Blending hassasiyeti '{}' yapıldı!", label), false));
                                                                    }
                                                                }
                                                            });
                                                        });

                                                        // PCSX2 MEMORY CARD YÖNETİMİ (SLOT 1 & SLOT 2)
                                                        Self::render_group_card(ui, Some("💾 PCSX2 HAFIZA KARTI (MEMORY CARD) YÖNETİMİ"), |ui| {
                                                            let available_cards = pcsx2_c.list_memory_cards();
                                                            ui.label(
                                                                egui::RichText::new(format!(
                                                                    "Kayıt dosyalarınızı (.ps2) doğrudan buradan seçin, dışarıdan ekleyin veya yeni 8MB kart oluşturun. ({})",
                                                                    pcsx2_c.get_memcards_dir().display()
                                                                ))
                                                                .color(Color32::from_rgb(160, 170, 190))
                                                                .font(egui::FontId::proportional(11.0)),
                                                            );
                                                            ui.add_space(6.0);

                                                            let mut mc_changed = false;
                                                            if Self::render_focus_toggle_row(
                                                                ui,
                                                                "Slot 1 Hafıza Kartı Etkin",
                                                                &format!("Seçili: {}", pcsx2_c.slot1_filename),
                                                                &mut pcsx2_c.slot1_enable,
                                                                false,
                                                            ) {
                                                                mc_changed = true;
                                                            }
                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Slot 1 Kartı:").color(theme.ps_cyan).strong());
                                                                egui::ComboBox::from_id_salt("pcsx2_mc_slot1_combo")
                                                                    .selected_text(&pcsx2_c.slot1_filename)
                                                                    .show_ui(ui, |ui| {
                                                                        for c in &available_cards {
                                                                            if ui.selectable_value(&mut pcsx2_c.slot1_filename, c.clone(), c).changed() {
                                                                                mc_changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                if ui.button("📂 .ps2 Seç / Ekle...").clicked() {
                                                                    if let Some(file) = rfd::FileDialog::new()
                                                                        .set_title("Slot 1 için PCSX2 Memory Card (.ps2) Seç")
                                                                        .add_filter("PS2 Memory Card (*.ps2)", &["ps2", "PS2"])
                                                                        .pick_file()
                                                                    {
                                                                        match pcsx2_c.import_memory_card(&file) {
                                                                            Ok(fname) => {
                                                                                pcsx2_c.slot1_filename = fname.clone();
                                                                                pcsx2_c.slot1_enable = true;
                                                                                mc_changed = true;
                                                                                *status_msg = Some((format!("✓ Slot 1 Memory Card '{}' bağlandı!", fname), false));
                                                                            }
                                                                            Err(e) => *status_msg = Some((e, true)),
                                                                        }
                                                                    }
                                                                }
                                                            });

                                                            ui.add_space(6.0);
                                                            if Self::render_focus_toggle_row(
                                                                ui,
                                                                "Slot 2 Hafıza Kartı Etkin",
                                                                &format!("Seçili: {}", pcsx2_c.slot2_filename),
                                                                &mut pcsx2_c.slot2_enable,
                                                                false,
                                                            ) {
                                                                mc_changed = true;
                                                            }
                                                            ui.horizontal_wrapped(|ui| {
                                                                ui.label(egui::RichText::new("Slot 2 Kartı:").color(theme.ps_cyan).strong());
                                                                egui::ComboBox::from_id_salt("pcsx2_mc_slot2_combo")
                                                                    .selected_text(&pcsx2_c.slot2_filename)
                                                                    .show_ui(ui, |ui| {
                                                                        for c in &available_cards {
                                                                            if ui.selectable_value(&mut pcsx2_c.slot2_filename, c.clone(), c).changed() {
                                                                                mc_changed = true;
                                                                            }
                                                                        }
                                                                    });
                                                                if ui.button("📂 .ps2 Seç / Ekle...").clicked() {
                                                                    if let Some(file) = rfd::FileDialog::new()
                                                                        .set_title("Slot 2 için PCSX2 Memory Card (.ps2) Seç")
                                                                        .add_filter("PS2 Memory Card (*.ps2)", &["ps2", "PS2"])
                                                                        .pick_file()
                                                                    {
                                                                        match pcsx2_c.import_memory_card(&file) {
                                                                            Ok(fname) => {
                                                                                pcsx2_c.slot2_filename = fname.clone();
                                                                                pcsx2_c.slot2_enable = true;
                                                                                mc_changed = true;
                                                                                *status_msg = Some((format!("✓ Slot 2 Memory Card '{}' bağlandı!", fname), false));
                                                                            }
                                                                            Err(e) => *status_msg = Some((e, true)),
                                                                        }
                                                                    }
                                                                }
                                                            });

                                                            ui.add_space(6.0);
                                                            ui.horizontal_wrapped(|ui| {
                                                                if ui.button("➕ Yeni Boş 8MB Kart Oluştur").clicked() {
                                                                    let new_name = format!("Mcd_{}.ps2", available_cards.len() + 1);
                                                                    match pcsx2_c.create_blank_memory_card(&new_name) {
                                                                        Ok(p) => {
                                                                            let fname = p.file_name().unwrap_or_default().to_string_lossy().to_string();
                                                                            pcsx2_c.slot1_filename = fname.clone();
                                                                            pcsx2_c.slot1_enable = true;
                                                                            mc_changed = true;
                                                                            *status_msg = Some((format!("✓ Yeni 8MB PCSX2 Memory Card oluşturuldu: {}", fname), false));
                                                                        }
                                                                        Err(e) => *status_msg = Some((e, true)),
                                                                    }
                                                                }
                                                                if ui.button("📁 Memcards Klasörünü Aç").clicked() {
                                                                    pcsx2_c.open_memcards_dir();
                                                                }
                                                            });

                                                            if mc_changed {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }
                                                        });

                                                        // EXTRA PCSX2 EMULATOR SETTINGS
                                                        Self::render_group_card(ui, Some("⚙️ GELİŞMİŞ PCSX2 ÇEKİRDEK VE SES AYARLARI"), |ui| {
                                                            let mut extra_changed = false;
                                                            if Self::render_focus_toggle_row(ui, "Oyun Düzeltmeleri (Enable Game Fixes)", "God of War 1/2 görsel ve hız uyumluluk düzeltmelerini açık tutar.", &mut pcsx2_c.enable_game_fixes, false) {
                                                                extra_changed = true;
                                                            }
                                                            if Self::render_focus_toggle_row(ui, "Oyun Yamaları (Enable Patches)", "60 FPS / no-interlace ve geniş ekran pnach yamalarını uygular.", &mut pcsx2_c.enable_patches, false) {
                                                                extra_changed = true;
                                                            }
                                                            if Self::render_focus_toggle_row(ui, "Hileleri Etkinleştir (Enable Cheats)", "cheats klasöründeki özel .pnach dosyalarını etkinleştirir.", &mut pcsx2_c.enable_cheats, false) {
                                                                extra_changed = true;
                                                            }
                                                            if Self::render_focus_toggle_row(ui, "MTVU Çoklu Çekirdek (Speedhack)", "VU1 ünitesini ayrı işlemci çekirdeğinde çalıştırır (Önerilen).", &mut pcsx2_c.mtvu, false) {
                                                                extra_changed = true;
                                                            }
                                                            let vol_label = format!("%{}", pcsx2_c.spu_volume);
                                                            let mut vol_f = pcsx2_c.spu_volume as f32;
                                                            if Self::render_focus_slider_row(ui, "SPU2 Ses Seviyesi", "PCSX2 oyun içi ses şiddeti", &vol_label, egui::Slider::new(&mut vol_f, 0.0..=150.0).step_by(5.0).show_value(false), false) {
                                                                pcsx2_c.spu_volume = vol_f as i32;
                                                                extra_changed = true;
                                                            }
                                                            if extra_changed {
                                                                audio.play_confirm();
                                                                let _ = pcsx2_c.save_sync(game.id);
                                                            }
                                                        });
                                                    }
                                                } else if is_psp {
                                                    // PPSSPP ADVANCED ENGINE PARAMETERS
                                                    let p_cfg = ppsspp_configs.entry(game.id.to_string()).or_default();
                                                    let mut p_changed = false;

                                                    Self::render_group_card(ui, Some("ANİZOTROPİK DOKU FİLTRELEME (ANISOTROPIC FILTERING)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("Açılı ve uzak kaplamaların keskinliğini artırır:")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(6.0);

                                                        let aniso_options = [
                                                            (0, "Kapalı (Off)"),
                                                            (1, "2x"),
                                                            (2, "4x"),
                                                            (3, "8x"),
                                                            (4, "16x (Maksimum)"),
                                                        ];

                                                        let is_aniso_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        ui.horizontal(|ui| {
                                                            for (col_idx, (val, label)) in aniso_options.iter().enumerate() {
                                                                let is_sel = p_cfg.anisotropy_level == *val;
                                                                let is_btn_focused = is_aniso_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(100.0, 32.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.anisotropy_level = *val;
                                                                    p_changed = true;
                                                                    *status_msg = Some((format!("Anizotropik filtreleme '{}' yapıldı!", label), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("DOKU FİLTRELEME VE YUMUŞATMA (TEXTURE FILTERING)"), |ui| {
                                                        let filter_options = [
                                                            (1, "Otomatik (Auto)"),
                                                            (2, "En Yakın (Nearest)"),
                                                            (3, "Doğrusal (Linear)"),
                                                            (4, "FMV Doğrusal (Linear on FMV)"),
                                                        ];

                                                        let is_filter_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                        ui.horizontal_wrapped(|ui| {
                                                            for (col_idx, (val, label)) in filter_options.iter().enumerate() {
                                                                let is_sel = p_cfg.texture_filtering == *val;
                                                                let is_btn_focused = is_filter_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(135.0, 32.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.texture_filtering = *val;
                                                                    p_changed = true;
                                                                    *status_msg = Some((format!("Doku filtreleme '{}' yapıldı!", label), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("DOKU ÖLÇEKLENDİRME VE GELİŞTİRME (TEXTURE UPSCALING)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("Düşük çözünürlüklü dokuları xBRZ veya Hibrit algoritmalarla yükseltin:")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(6.0);

                                                        let is_lvl_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Ölçek Seviyesi:").strong().color(Color32::WHITE));
                                                            for (col_idx, (lvl, label)) in [(1, "Kapalı"), (2, "2x"), (3, "3x"), (4, "4x"), (5, "5x")].iter().enumerate() {
                                                                let is_sel = p_cfg.tex_scaling_level == *lvl;
                                                                let is_btn_focused = is_lvl_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(60.0, 28.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.tex_scaling_level = *lvl;
                                                                    p_changed = true;
                                                                }
                                                            }
                                                        });

                                                        ui.add_space(6.0);
                                                        let is_typ_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Filtre Tipi:").strong().color(Color32::WHITE));
                                                            for (col_idx, (code, label)) in [(0, "xBRZ (Önerilen)"), (1, "Hibrit"), (2, "Bikübik"), (3, "Hibrit+Bikübik")].iter().enumerate() {
                                                                let is_sel = p_cfg.tex_scaling_type == *code;
                                                                let is_btn_focused = is_typ_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(105.0, 28.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.tex_scaling_type = *code;
                                                                    p_changed = true;
                                                                }
                                                            }
                                                        });

                                                        ui.add_space(8.0);
                                                        let is_depost_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                        if Self::render_focus_toggle_row(ui, "Posterizasyon Giderme (Deposterize)", "Dokulardaki renk bantlaşmalarını pürüzsüzleştirir.", &mut p_cfg.tex_deposterize, is_depost_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("DONANIM HIZLANDIRMA VE ÖNBELLEK"), |ui| {
                                                        let is_sc_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                        if Self::render_focus_toggle_row(ui, "Vulkan / GL Shader Önbelleği (Shader Cache)", "Oyun içi takılmaları önlemek için derlenmiş gölgelendiricileri diskte saklar.", &mut p_cfg.shader_cache, is_sc_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }
                                                        let is_afs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                        if Self::render_focus_toggle_row(ui, "Otomatik Kare Atlama (Auto Frame Skip)", "Ağır sahnelerde akıcılığı korur.", &mut p_cfg.auto_frame_skip, is_afs_focused) {
                                                            audio.play_confirm();
                                                            p_changed = true;
                                                        }

                                                        ui.add_space(6.0);
                                                        let is_fs_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 7;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Kare Atlama (Frame Skipping):").strong().color(Color32::WHITE));
                                                            for (col_idx, (skip, label)) in [(0, "Kapalı (0)"), (1, "1 Kare"), (2, "2 Kare"), (3, "3 Kare")].iter().enumerate() {
                                                                let is_sel = p_cfg.frame_skip == *skip;
                                                                let is_btn_focused = is_fs_focused && hub_content_focus_col == col_idx;
                                                                let col = if is_sel { Color32::from_rgb(0, 130, 255) } else { Color32::from_rgb(45, 48, 58) };
                                                                let resp = Self::render_focus_button(
                                                                    ui,
                                                                    label,
                                                                    col,
                                                                    is_btn_focused,
                                                                    is_sel,
                                                                    Vec2::new(80.0, 28.0),
                                                                    theme,
                                                                );

                                                                if resp.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.frame_skip = *skip;
                                                                    p_changed = true;
                                                                }
                                                            }
                                                        });
                                                    });

                                                    if p_changed {
                                                        let _ = p_cfg.save_sync(game.id);
                                                    }
                                                } else if game.id == "gow3" {
                                                    // GOW 3 MOTOR VE BAĞIMLILIK İNDİRİCİSİ
                                                    Self::render_group_card(ui, Some("KARE HIZI VE MOTOR ZAMANLAMASI"), |ui| {
                                                        if let Some((dir, gow_c)) = gow3_cfg {
                                                            let is_dt_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            if Self::render_focus_toggle_row(ui, "Delta-Time Düzeltmesi (Delta-Time Patch)", "Oyunun 30 FPS üstünde (60/120/144 FPS) hızlanmasını önler, fizik hızını 1.0x tutar.", &mut gow_c.patch_delta_time, is_dt_focused) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                            let is_rb_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                            if Self::render_focus_toggle_row(ui, "Vulkan Readback Düzeltmesi", "Vulkan grafik katmanında gölge ve doku yırtılmalarını giderir.", &mut gow_c.patch_readbacks, is_rb_focused) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                            let is_as_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                            if Self::render_focus_toggle_row(ui, "Asenkron Readback (Async Readbacks)", "Grafik komutlarını arka planda işleyerek takılmaları (stutter) önler.", &mut gow_c.async_readbacks, is_as_focused) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }

                                                            ui.add_space(8.0);
                                                            let is_dmem_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                            let dmem_label = format!("{} MB", gow_c.dmem_mb);
                                                            let mut dmem_f = gow_c.dmem_mb as f32;
                                                            if Self::render_focus_slider_row(ui, "Dinamik Bellek Havuzu (DMEM)", "Oyun motoru için ayrılan dinamik RAM havuzu.", &dmem_label, egui::Slider::new(&mut dmem_f, 1024.0..=16384.0).step_by(256.0).show_value(false), is_dmem_focused) {
                                                                gow_c.dmem_mb = dmem_f as u64;
                                                                let _ = gow_c.save_sync(dir);
                                                            }

                                                            let is_vram_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 4;
                                                            let vram_label = format!("{} MB", gow_c.vram_gc_budget_mb);
                                                            let mut vram_f = gow_c.vram_gc_budget_mb as f32;
                                                            if Self::render_focus_slider_row(ui, "VRAM GC Bütçesi", "Ekran kartı çöp toplayıcı temizleme eşiği.", &vram_label, egui::Slider::new(&mut vram_f, 1536.0..=6144.0).step_by(256.0).show_value(false), is_vram_focused) {
                                                                gow_c.vram_gc_budget_mb = vram_f as u64;
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                            if Self::render_focus_toggle_row(ui, "Hareket Bulanıklığını Kapat (Disable Motion Blur)", "Kamera dönüşlerindeki hareket bulanıklığını kapatarak netliği artırır.", &mut gow_c.disable_motion_blur, false) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                            if Self::render_focus_toggle_row(ui, "Alan Derinliğini Kapat (Disable DoF)", "Uzak nesnelerdeki bulanıklığı kaldırır.", &mut gow_c.disable_dof, false) {
                                                                audio.play_confirm();
                                                                let _ = gow_c.save_sync(dir);
                                                            }
                                                        }
                                                    });

                                                    // GEREKSİNİMLER VE OTOMATİK BAĞIMLILIK YÖNETİCİSİ
                                                    Self::render_group_card(ui, Some("GEREKSİNİMLER VE OTOMATİK BAĞIMLILIK YÖNETİCİSİ"), |ui| {
                                                        let py_status = &req_cache.python;
                                                        let eng_status = &req_cache.engine;
                                                        let shader_status = &req_cache.shader_status;

                                                        // Row 5: Python
                                                        let is_py_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 5;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("🐍 Python Çalışma Ortamı:").strong().color(Color32::WHITE));
                                                            match py_status {
                                                                crate::dependency_manager::DependencyStatus::Ready(ver) => {
                                                                    ui.label(egui::RichText::new(format!("● Hazır ({})", ver)).color(Color32::from_rgb(0, 230, 140)).strong());
                                                                }
                                                                _ => {
                                                                    ui.label(egui::RichText::new("⚠ Eksik").color(Color32::from_rgb(255, 120, 120)).strong());
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        " ⬇ Python İndir ve Kur ",
                                                                        Color32::from_rgb(0, 110, 220),
                                                                        is_py_focused,
                                                                        false,
                                                                        Vec2::new(180.0, 30.0),
                                                                        theme,
                                                                    );
                                                                    if resp.clicked() && !*dependency_task_active {
                                                                        audio.play_confirm();
                                                                        *dependency_task_active = true;
                                                                        *dependency_task_name = "Python 3.11".into();
                                                                        crate::dependency_manager::DependencyManager::start_download_python(base_dir, dependency_tx.clone());
                                                                        *status_msg = Some(("Python taşınabilir paketi arka planda indiriliyor...".into(), false));
                                                                    }
                                                                }
                                                            }
                                                        });

                                                        ui.add_space(4.0);

                                                        // Row 6: Engine
                                                        let is_eng_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 6;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("⚙️ GOW3 Port / Probe Motoru:").strong().color(Color32::WHITE));
                                                            match eng_status {
                                                                crate::dependency_manager::DependencyStatus::Ready(ver) => {
                                                                    ui.label(egui::RichText::new(format!("● Hazır ({})", ver)).color(Color32::from_rgb(0, 230, 140)).strong());
                                                                }
                                                                _ => {
                                                                    ui.label(egui::RichText::new("⚠ Eksik").color(Color32::from_rgb(255, 120, 120)).strong());
                                                                    let resp = Self::render_focus_button(
                                                                        ui,
                                                                        " ⬇ Motoru İndir ",
                                                                        Color32::from_rgb(0, 110, 220),
                                                                        is_eng_focused,
                                                                        false,
                                                                        Vec2::new(140.0, 30.0),
                                                                        theme,
                                                                    );
                                                                    if resp.clicked() && !*dependency_task_active {
                                                                        audio.play_confirm();
                                                                        *dependency_task_active = true;
                                                                        *dependency_task_name = "GOW3 Motoru".into();
                                                                        crate::dependency_manager::DependencyManager::start_download_engine(base_dir, dependency_tx.clone());
                                                                        *status_msg = Some(("GOW3 oyun motoru indiriliyor...".into(), false));
                                                                    }
                                                                }
                                                            }
                                                        });

                                                        ui.add_space(4.0);

                                                        // Row 7: Shaders
                                                        let is_sh_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 7;
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("⚡ Vulkan Shader Önbelleği:").strong().color(Color32::WHITE));
                                                            match shader_status {
                                                                crate::dependency_manager::DependencyStatus::Ready(msg) => {
                                                                    ui.label(egui::RichText::new(format!("● {}", msg)).color(Color32::from_rgb(0, 230, 140)).strong());
                                                                }
                                                                _ => {
                                                                    ui.label(egui::RichText::new("⚠ Eksik").color(Color32::from_rgb(255, 190, 80)).strong());
                                                                }
                                                            }
                                                            let resp = Self::render_focus_button(
                                                                ui,
                                                                " ⬇ Shader Paketini Yenile / Kur ",
                                                                Color32::from_rgb(0, 110, 220),
                                                                is_sh_focused,
                                                                false,
                                                                Vec2::new(210.0, 30.0),
                                                                theme,
                                                            );
                                                            if resp.clicked() && !*dependency_task_active {
                                                                audio.play_confirm();
                                                                *dependency_task_active = true;
                                                                *dependency_task_name = "Shader Paketi".into();
                                                                crate::dependency_manager::DependencyManager::start_download_shaders(base_dir, dependency_tx.clone());
                                                                *status_msg = Some(("Shader önbelleği açılıyor ve kuruluyor...".into(), false));
                                                            }
                                                        });
                                                    });

                                                    if let Some((gow3_dir, _)) = gow3_cfg {
                                                        Self::render_gow3_import_card(
                                                            ui,
                                                            gow3_dir,
                                                            import_source_path,
                                                            import_in_progress,
                                                            import_rx,
                                                            audio,
                                                            status_msg,
                                                            hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 8,
                                                            hub_content_focus_col,
                                                            theme,
                                                        );
                                                    }
                                                }

                                                Self::render_group_card(ui, Some("ÖZEL ÇALIŞTIRMA PARAMETRELERİ"), |ui| {
                                                    ui.horizontal(|ui| {
                                                        ui.label(egui::RichText::new("Emülatör / Binary:").strong().color(Color32::WHITE));
                                                        if ui.text_edit_singleline(&mut game_cfg.emulator_bin).changed() {
                                                            let _ = config.save(base_dir);
                                                        }
                                                    });
                                                    ui.add_space(4.0);
                                                    ui.horizontal(|ui| {
                                                        ui.label(egui::RichText::new("Ekstra Argümanlar:").strong().color(Color32::WHITE));
                                                        if ui.text_edit_singleline(&mut game_cfg.custom_args).changed() {
                                                            let _ = config.save(base_dir);
                                                        }
                                                    });
                                                });
                                            }

                                            // ----------------------------------------------------
                                            // TAB 3: HİKAYE VEYA KLAVYE KONFİGÜRASYONU
                                            // ----------------------------------------------------
                                            3 => {
                                                if is_ascension {
                                                    // TAB 3 (ASCENSION): RPCS3 PATCH ENGINE (patch_config.yml)
                                                    Self::render_group_card(ui, Some("GOD OF WAR: ASCENSION AKTİF OYUN YAMALARI (RPCS3 PATCH ENGINE)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("RPCS3 patch_config.yml dosyası doğrudan güncellenir. Harici emülatör menüsüne girmeden yamaları tek tıkla açıp kapatabilirsiniz:")
                                                                .color(Color32::from_rgb(170, 175, 190))
                                                                .font(egui::FontId::proportional(12.0)),
                                                        );
                                                        ui.add_space(12.0);

                                                        for (idx, patch) in ascension_patches.iter_mut().enumerate() {
                                                            let mut is_on = patch.enabled;
                                                            let is_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == idx;
                                                            if Self::render_focus_toggle_row(ui, patch.title, patch.desc, &mut is_on, is_focused) {
                                                                patch.enabled = is_on;
                                                                *out_ascension_action = AscensionHubAction::TogglePatch {
                                                                    key: patch.key,
                                                                    enabled: is_on,
                                                                };
                                                            }
                                                            ui.add_space(6.0);
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("YAMA MOTORU BİLGİSİ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("💡 İpucu: '60 FPS / Unlock Framerate' ve 'Disable MLAA' yamaları, oyunun orijinal 30 FPS sınırını kaldırır ve modern monitörlerde kusursuz netlik sağlar.")
                                                                .font(egui::FontId::proportional(11.5))
                                                                .color(theme.ps_cyan),
                                                        );
                                                    });
                                                } else if is_gow3 {
                                                    // GOD OF WAR 3 DIRECT KEYBOARD MAPPING
                                                    Self::render_group_card(ui, Some("KLAVYE VE KONTROL KONFİGÜRASYONU (GOW3 DIRECT MAP)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("Klavye tuş atamalarını doğrudan yapılandırın. Her tuş motor dosyalarına (gow3.ini, launcher_config.json ve default.ini) anında işlenir.")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(8.0);

                                                        let is_row0_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        ui.horizontal_wrapped(|ui| {
                                                            let rec_resp = Self::render_focus_button(
                                                                ui,
                                                                " 🎯 Önerilen / Klasik (WASD + U/J/G/T) ",
                                                                Color32::from_rgb(25, 90, 160),
                                                                is_row0_focused && hub_content_focus_col == 0,
                                                                false,
                                                                Vec2::new(170.0, 30.0),
                                                                theme,
                                                            );

                                                            if rec_resp.clicked() {
                                                                audio.play_confirm();
                                                                if let Some((dir, cfg)) = gow3_cfg {
                                                                    cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::recommended();
                                                                    let _ = cfg.save_sync(dir);
                                                                    *status_msg = Some(("Önerilen klavye şablonu uygulandı ve kaydedildi!".into(), false));
                                                                }
                                                            }

                                                            let mouse_resp = Self::render_focus_button(
                                                                ui,
                                                                " 🖱️ Fare + Klavye (Sol/Sağ Tık + WASD) ",
                                                                Color32::from_rgb(16, 120, 90),
                                                                is_row0_focused && hub_content_focus_col == 1,
                                                                false,
                                                                Vec2::new(180.0, 30.0),
                                                                theme,
                                                            );

                                                            if mouse_resp.clicked() {
                                                                audio.play_confirm();
                                                                if let Some((dir, cfg)) = gow3_cfg {
                                                                    cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::mouse_keyboard();
                                                                    let _ = cfg.save_sync(dir);
                                                                    *status_msg = Some(("Fare + Klavye kontrol şablonu uygulandı ve kaydedildi!".into(), false));
                                                                }
                                                            }

                                                            let rst_resp = Self::render_focus_button(
                                                                ui,
                                                                " ⟳ Varsayılana Sıfırla ",
                                                                Color32::from_rgb(45, 48, 58),
                                                                is_row0_focused && hub_content_focus_col == 2,
                                                                false,
                                                                Vec2::new(130.0, 30.0),
                                                                theme,
                                                            );

                                                            if rst_resp.clicked() {
                                                                audio.play_confirm();
                                                                if let Some((dir, cfg)) = gow3_cfg {
                                                                    cfg.keyboard_bindings = crate::gow3_config::KeyboardBindings::recommended();
                                                                    let _ = cfg.save_sync(dir);
                                                                    *status_msg = Some(("Tuşlar varsayılan değerlere sıfırlandı!".into(), false));
                                                                }
                                                            }
                                                        });
                                                    });

                                                    if let Some((dir, cfg)) = gow3_cfg {
                                                        Self::render_group_card(ui, Some("AKSİYON VE TETİKLEYİCİ TUŞLARI"), |ui| {
                                                            let face_actions = [
                                                                ("Üçgen (Ağır Vuruş / Heavy Attack)", "triangle"),
                                                                ("Kare (Hafif Vuruş / Light Attack)", "square"),
                                                                ("Daire (Yakalama & Etkileşim / Grab)", "circle"),
                                                                ("Çarpı (Zıplama / Jump)", "cross"),
                                                                ("L1 (Savunma & Blok / Parry)", "l1"),
                                                                ("R1 (İkincil Saldırı / Kaçınma)", "r1"),
                                                                ("L2 (Büyü Saldırısı / Magic)", "l2"),
                                                                ("R2 (Öğe / Yay Ateşleme / Item)", "r2"),
                                                                ("L3 (Sol Analog Buton)", "l3"),
                                                                ("R3 (Sağ Analog Buton)", "r3"),
                                                            ];

                                                            for (idx, (label, target)) in face_actions.iter().enumerate() {
                                                                let is_row_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (idx + 1);
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new(*label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.5)));
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        let is_listening = listening_key_target.as_deref() == Some(*target);
                                                                        let cur_k = cfg.keyboard_bindings.get_binding(target);
                                                                        let btn_text = if is_listening {
                                                                            " [ 🔴 Tuşa veya Fareye Basın ] ".to_string()
                                                                        } else {
                                                                            format!("  {}  ", crate::gow3_config::KeyboardBindings::format_key_display(&cur_k))
                                                                        };
                                                                        let col = if is_listening { Color32::from_rgb(190, 40, 40) } else { Color32::from_rgba_unmultiplied(38, 44, 58, 220) };
                                                                        let stroke_col = if is_listening {
                                                                            Color32::from_rgb(255, 210, 80)
                                                                        } else if is_row_focused {
                                                                            theme.ps_cyan
                                                                        } else {
                                                                            Color32::from_rgba_unmultiplied(255, 255, 255, 25)
                                                                        };

                                                                        let b = egui::Button::new(
                                                                            egui::RichText::new(btn_text).color(if is_listening { Color32::from_rgb(255, 240, 150) } else { Color32::WHITE }).strong(),
                                                                        )
                                                                        .fill(col)
                                                                        .stroke(Stroke::new(if is_row_focused { 2.0 } else { 1.0 }, stroke_col))
                                                                        .corner_radius(CornerRadius::same(5))
                                                                        .min_size(Vec2::new(150.0, 26.0));

                                                                        if ui.add(b).clicked() {
                                                                            audio.play_confirm();
                                                                            if is_listening {
                                                                                *listening_key_target = None;
                                                                            } else {
                                                                                *listening_key_target = Some(target.to_string());
                                                                            }
                                                                        }
                                                                    });
                                                                });
                                                                ui.add_space(3.0);
                                                            }
                                                        });

                                                        Self::render_group_card(ui, Some("MENÜ, YÖN VE ANALOG HAREKET TUŞLARI"), |ui| {
                                                            let movement_actions = [
                                                                ("Options (Menü / Duraklat)", "options"),
                                                                ("Touchpad (Envanter / Silah Değiştir)", "touchpad_center"),
                                                                ("D-Pad Yukarı (Silah Seç)", "pad_up"),
                                                                ("D-Pad Aşağı (Silah Seç)", "pad_down"),
                                                                ("D-Pad Sol (Silah Seç)", "pad_left"),
                                                                ("D-Pad Sağ (Silah Seç)", "pad_right"),
                                                                ("Hareket Yukarı (Move Up - Sol Analog)", "axis_left_y_minus"),
                                                                ("Hareket Aşağı (Move Down - Sol Analog)", "axis_left_y_plus"),
                                                                ("Hareket Sol (Move Left - Sol Analog)", "axis_left_x_minus"),
                                                                ("Hareket Sağ (Move Right - Sol Analog)", "axis_left_x_plus"),
                                                                ("Kamera Yukarı (Kamera / Kaçınma)", "axis_right_y_minus"),
                                                                ("Kamera Aşağı (Kamera / Kaçınma)", "axis_right_y_plus"),
                                                                ("Kamera Sol (Kamera / Kaçınma)", "axis_right_x_minus"),
                                                                ("Kamera Sağ (Kamera / Kaçınma)", "axis_right_x_plus"),
                                                            ];

                                                            for (label, target) in movement_actions {
                                                                ui.horizontal(|ui| {
                                                                    ui.label(egui::RichText::new(label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.5)));
                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        let is_listening = listening_key_target.as_deref() == Some(target);
                                                                        let cur_k = cfg.keyboard_bindings.get_binding(target);
                                                                        let btn_text = if is_listening {
                                                                            " [ 🔴 Tuşa veya Fareye Basın ] ".to_string()
                                                                        } else {
                                                                            format!("  {}  ", crate::gow3_config::KeyboardBindings::format_key_display(&cur_k))
                                                                        };
                                                                        let col = if is_listening { Color32::from_rgb(190, 40, 40) } else { Color32::from_rgba_unmultiplied(38, 44, 58, 220) };
                                                                        let stroke_col = if is_listening { Color32::from_rgb(255, 210, 80) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 25) };

                                                                        let b = egui::Button::new(
                                                                            egui::RichText::new(btn_text).color(if is_listening { Color32::from_rgb(255, 240, 150) } else { Color32::WHITE }).strong(),
                                                                        )
                                                                        .fill(col)
                                                                        .stroke(Stroke::new(1.0, stroke_col))
                                                                        .corner_radius(CornerRadius::same(5))
                                                                        .min_size(Vec2::new(150.0, 26.0));

                                                                        if ui.add(b).clicked() {
                                                                            audio.play_confirm();
                                                                            if is_listening {
                                                                                *listening_key_target = None;
                                                                            } else {
                                                                                *listening_key_target = Some(target.to_string());
                                                                            }
                                                                        }
                                                                    });
                                                                });
                                                                ui.add_space(3.0);
                                                            }
                                                        });

                                                        let is_save_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 11;
                                                        ui.horizontal(|ui| {
                                                            let save_resp = Self::render_focus_button(
                                                                ui,
                                                                "  💾  Klavye Yapılandırmasını Kaydet ve Oyuna Enjekte Et  ",
                                                                Color32::from_rgb(0, 110, 220),
                                                                is_save_focused,
                                                                false,
                                                                Vec2::new(320.0, 36.0),
                                                                theme,
                                                            );

                                                            if save_resp.clicked() {
                                                                audio.play_confirm();
                                                                let _ = cfg.save_sync(dir);
                                                                *status_msg = Some(("✓ Klavye ayarları başarıyla kaydedildi ve motora aktarıldı!".into(), false));
                                                            }
                                                        });
                                                    }
                                                } else if is_psp {
                                                    // PPSSPP CONTROLS MAPPING (CONTROLS.INI DIRECT SYNC)
                                                    let p_cfg = ppsspp_configs.entry(game.id.to_string()).or_default();

                                                    Self::render_group_card(ui, Some("PPSSPP KLAVYE VE KONTROL KONFİGÜRASYONU (CONTROLS.INI)"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("PPSSPP tuş atamalarını doğrudan yapılandırın. Bir butona tıklayıp ardından klavyenizden bir tuşa basarak hızlıca atayabilirsiniz. controls.ini dosyasına anında yazılır.")
                                                                .color(Color32::from_rgb(160, 165, 180))
                                                                .font(egui::FontId::proportional(11.5)),
                                                        );
                                                        ui.add_space(8.0);

                                                        let is_row0_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        ui.horizontal_wrapped(|ui| {
                                                            let rec_resp = Self::render_focus_button(
                                                                ui,
                                                                " 🎯 Önerilen / Aksiyon (WASD + J/U/K/L/Q/E) ",
                                                                Color32::from_rgb(25, 90, 160),
                                                                is_row0_focused && hub_content_focus_col == 0,
                                                                false,
                                                                Vec2::new(170.0, 30.0),
                                                                theme,
                                                            );

                                                            if rec_resp.clicked() {
                                                                audio.play_confirm();
                                                                p_cfg.controls = crate::ppsspp_config::PpssppControls::recommended_action();
                                                                let _ = p_cfg.save_sync(game.id);
                                                                *status_msg = Some(("Önerilen PPSSPP kontrolleri (WASD + J/U/K/L/Q/E) uygulandı ve kaydedildi!".into(), false));
                                                            }

                                                            let def_resp = Self::render_focus_button(
                                                                ui,
                                                                " 🕹️ Standart PPSSPP Klavye ",
                                                                Color32::from_rgb(16, 120, 90),
                                                                is_row0_focused && hub_content_focus_col == 1,
                                                                false,
                                                                Vec2::new(170.0, 30.0),
                                                                theme,
                                                            );

                                                            if def_resp.clicked() {
                                                                audio.play_confirm();
                                                                p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                                                                let _ = p_cfg.save_sync(game.id);
                                                                *status_msg = Some(("Standart PPSSPP kontrolleri uygulandı ve kaydedildi!".into(), false));
                                                            }

                                                            let pad_resp = Self::render_focus_button(
                                                                ui,
                                                                " 🎮 Gamepad Önayarı ",
                                                                Color32::from_rgb(110, 45, 150),
                                                                is_row0_focused && hub_content_focus_col == 2,
                                                                false,
                                                                Vec2::new(130.0, 30.0),
                                                                theme,
                                                            );

                                                            if pad_resp.clicked() {
                                                                audio.play_confirm();
                                                                p_cfg.controls = crate::ppsspp_config::PpssppControls::gamepad_preset();
                                                                let _ = p_cfg.save_sync(game.id);
                                                                *status_msg = Some(("Gamepad / kontrolcü önayarı uygulandı ve kaydedildi!".into(), false));
                                                            }

                                                            let rst_resp = Self::render_focus_button(
                                                                ui,
                                                                " ⟳ Sıfırla ",
                                                                Color32::from_rgb(45, 48, 58),
                                                                is_row0_focused && hub_content_focus_col == 3,
                                                                false,
                                                                Vec2::new(90.0, 30.0),
                                                                theme,
                                                            );

                                                            if rst_resp.clicked() {
                                                                audio.play_confirm();
                                                                p_cfg.controls = crate::ppsspp_config::PpssppControls::default();
                                                                let _ = p_cfg.save_sync(game.id);
                                                                *status_msg = Some(("PPSSPP tuşları varsayılan değerlere sıfırlandı!".into(), false));
                                                            }
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("PSP AKSİYON VE TETİKLEYİCİ TUŞLARI"), |ui| {
                                                        let psp_actions = [
                                                            ("Üçgen (Ağır Vuruş / Heavy Attack)", "triangle"),
                                                            ("Kare (Hafif Vuruş / Light Attack)", "square"),
                                                            ("Daire (Yakalama & Etkileşim / Grab)", "circle"),
                                                            ("Çarpı (Zıplama / Jump)", "cross"),
                                                            ("L Tetikleyici (Savunma & Blok / Parry)", "l"),
                                                            ("R Tetikleyici (Büyü & Özel Saldırı)", "r"),
                                                            ("Select (Envanter / Bilgi)", "select"),
                                                            ("Start (Duraklat / Pause)", "start"),
                                                        ];

                                                        for (idx, (label, target)) in psp_actions.iter().enumerate() {
                                                            let is_row_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (idx + 1);
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new(*label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.5)));
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    let key_target = format!("ppsspp:{}", target);
                                                                    let is_listening = listening_key_target.as_deref() == Some(&key_target);
                                                                    let cur_mapping = p_cfg.controls.get_binding(target);
                                                                    let btn_text = if is_listening {
                                                                        " [ 🔴 Tuşa veya Fareye Basın ] ".to_string()
                                                                    } else {
                                                                        format!("  {}  ", crate::ppsspp_config::PpssppControls::format_binding_display(&cur_mapping))
                                                                    };
                                                                    let col = if is_listening { Color32::from_rgb(190, 40, 40) } else { Color32::from_rgba_unmultiplied(38, 44, 58, 220) };
                                                                    let stroke_col = if is_listening {
                                                                        Color32::from_rgb(255, 210, 80)
                                                                    } else if is_row_focused {
                                                                        theme.ps_cyan
                                                                    } else {
                                                                        Color32::from_rgba_unmultiplied(255, 255, 255, 25)
                                                                    };

                                                                    let b = egui::Button::new(
                                                                        egui::RichText::new(btn_text).color(if is_listening { Color32::from_rgb(255, 240, 150) } else { Color32::WHITE }).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .stroke(Stroke::new(if is_row_focused { 2.0 } else { 1.0 }, stroke_col))
                                                                    .corner_radius(CornerRadius::same(5))
                                                                    .min_size(Vec2::new(150.0, 26.0));

                                                                    if ui.add(b).clicked() {
                                                                        audio.play_confirm();
                                                                        if is_listening {
                                                                            *listening_key_target = None;
                                                                        } else {
                                                                            *listening_key_target = Some(key_target);
                                                                        }
                                                                    }
                                                                });
                                                            });
                                                            ui.add_space(3.0);
                                                        }
                                                    });

                                                    Self::render_group_card(ui, Some("PSP ANALOG VE YÖN (D-PAD) HAREKET TUŞLARI"), |ui| {
                                                        let psp_movement = [
                                                            ("Analog Yukarı (Move Up)", "an_up"),
                                                            ("Analog Aşağı (Move Down)", "an_down"),
                                                            ("Analog Sol (Move Left)", "an_left"),
                                                            ("Analog Sağ (Move Right)", "an_right"),
                                                            ("D-Pad Yukarı", "up"),
                                                            ("D-Pad Aşağı", "down"),
                                                            ("D-Pad Sol", "left"),
                                                            ("D-Pad Sağ", "right"),
                                                        ];

                                                        for (label, target) in psp_movement {
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new(label).strong().color(Color32::WHITE).font(egui::FontId::proportional(12.5)));
                                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                    let key_target = format!("ppsspp:{}", target);
                                                                    let is_listening = listening_key_target.as_deref() == Some(&key_target);
                                                                    let cur_mapping = p_cfg.controls.get_binding(target);
                                                                    let btn_text = if is_listening {
                                                                        " [ 🔴 Tuşa veya Fareye Basın ] ".to_string()
                                                                    } else {
                                                                        format!("  {}  ", crate::ppsspp_config::PpssppControls::format_binding_display(&cur_mapping))
                                                                    };
                                                                    let col = if is_listening { Color32::from_rgb(190, 40, 40) } else { Color32::from_rgba_unmultiplied(38, 44, 58, 220) };
                                                                    let stroke_col = if is_listening { Color32::from_rgb(255, 210, 80) } else { Color32::from_rgba_unmultiplied(255, 255, 255, 25) };

                                                                    let b = egui::Button::new(
                                                                        egui::RichText::new(btn_text).color(if is_listening { Color32::from_rgb(255, 240, 150) } else { Color32::WHITE }).strong(),
                                                                    )
                                                                    .fill(col)
                                                                    .stroke(Stroke::new(1.0, stroke_col))
                                                                    .corner_radius(CornerRadius::same(5))
                                                                    .min_size(Vec2::new(150.0, 26.0));

                                                                    if ui.add(b).clicked() {
                                                                        audio.play_confirm();
                                                                        if is_listening {
                                                                            *listening_key_target = None;
                                                                        } else {
                                                                            *listening_key_target = Some(key_target);
                                                                        }
                                                                    }
                                                                });
                                                            });
                                                            ui.add_space(3.0);
                                                        }
                                                    });

                                                    ui.horizontal(|ui| {
                                                        let save_kb_btn = egui::Button::new(
                                                            egui::RichText::new("  💾  PPSSPP Kontrollerini Kaydet (controls.ini)  ")
                                                                .font(egui::FontId::proportional(14.0))
                                                                .color(Color32::WHITE)
                                                                .strong(),
                                                        )
                                                        .fill(Color32::from_rgb(0, 110, 220))
                                                        .stroke(Stroke::new(1.0, theme.ps_cyan))
                                                        .corner_radius(CornerRadius::same(6))
                                                        .min_size(Vec2::new(320.0, 36.0));

                                                        if ui.add(save_kb_btn).clicked() {
                                                            audio.play_confirm();
                                                            let _ = p_cfg.save_sync(game.id);
                                                            *status_msg = Some(("✓ PPSSPP kontrolleri controls.ini dosyasına kaydedildi!".into(), false));
                                                        }
                                                    });
                                                } else {
                                                    Self::render_group_card(ui, Some("HİKAYE ÖZETİ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new(game.story)
                                                                .color(Color32::from_rgb(225, 230, 240))
                                                                .font(egui::FontId::proportional(14.0))
                                                                .line_height(Some(22.0)),
                                                        );
                                                    });

                                                    Self::render_group_card(ui, Some("OYUN KÜNYESİ VE EVREN DETAYLARI"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Geliştirici:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(game.developer).color(theme.ps_cyan));
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("Platform:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(game.platform.name()).color(theme.gold));
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("Çıkış Yılı:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(game.release_year).color(Color32::from_rgb(0, 230, 140)));
                                                        });
                                                        ui.add_space(8.0);
                                                        ui.label(
                                                            egui::RichText::new("God of War serisi, Kratos'un Olimpos Tanrıları'na karşı başlattığı epik intikam savaşını konu alır. Her oyun, Antik Yunan mitolojisinin en karanlık ve görkemli efsanelerini sinematik bir aksiyonla harmanlar.")
                                                                .color(theme.text_muted)
                                                                .font(egui::FontId::proportional(12.0)),
                                                        );
                                                    });
                                                }
                                            }

                                            // ----------------------------------------------------
                                            // TAB 4: BAŞARIMLAR & KUPALAR (VE GOW3 HİKAYE KARTI)
                                            // ----------------------------------------------------
                                            4 => {
                                                if is_ascension {
                                                    // TAB 4 (ASCENSION): OFFICIAL PLAYSTATION UPDATE ENGINE (XML API & PKG INSTALLER)
                                                    Self::render_group_card(ui, Some("PLAYSTATION NETWORK RESMİ GÜNCELLEME KONTROLCÜSÜ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new("Resmi Sony PlayStation Update XML API sunucusuna bağlanarak God of War: Ascension için yayınlanmış tüm resmi güncellemeleri sorgulayın:")
                                                                .color(Color32::from_rgb(170, 175, 190))
                                                                .font(egui::FontId::proportional(12.0)),
                                                        );
                                                        ui.add_space(10.0);

                                                        ui.horizontal(|ui| {
                                                            let is_chk_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            let check_resp = Self::render_focus_button(
                                                                ui,
                                                                if ascension_checking_update {
                                                                    " ⟳ Güncellemeler Denetleniyor... "
                                                                } else {
                                                                    " 🔍 PlayStation Güncellemelerini Denetle (Sony Update API) "
                                                                },
                                                                Color32::from_rgb(0, 110, 210),
                                                                is_chk_focused,
                                                                false,
                                                                Vec2::new(360.0, 38.0),
                                                                theme,
                                                            );

                                                            if check_resp.clicked() && !ascension_checking_update {
                                                                *out_ascension_action = AscensionHubAction::CheckUpdates;
                                                            }
                                                        });
                                                    });

                                                    if let Some(info) = ascension_update_info {
                                                        Self::render_group_card(ui, Some("RESMİ SÜRÜM VE PAKET ANALİZİ"), |ui| {
                                                            let is_patch_active = ascension_sfo.as_ref().map(|s| s.is_rpcs3_patch_active).unwrap_or(false);
                                                            let disc_ver = ascension_sfo.as_ref().map(|s| s.disc_version.as_str()).unwrap_or("01.00");
                                                            ui.horizontal(|ui| {
                                                                ui.label(egui::RichText::new("RPCS3 Aktif Sürüm:").strong().color(Color32::WHITE));
                                                                ui.label(
                                                                    egui::RichText::new(format!("v{}", info.current_version))
                                                                        .font(egui::FontId::proportional(15.0))
                                                                        .color(Color32::from_rgb(0, 230, 140))
                                                                        .strong(),
                                                                );
                                                                ui.add_space(15.0);
                                                                if is_patch_active {
                                                                    ui.label(
                                                                        egui::RichText::new("✓ RPCS3 dev_hdd0 Entegre Edildi")
                                                                            .font(egui::FontId::proportional(12.5))
                                                                            .color(Color32::from_rgb(0, 230, 140))
                                                                            .strong(),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        egui::RichText::new("● Orijinal Disk")
                                                                            .font(egui::FontId::proportional(12.5))
                                                                            .color(theme.text_muted),
                                                                    );
                                                                }
                                                                ui.add_space(15.0);
                                                                ui.label(egui::RichText::new("Temel Disk:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(format!("v{}", disc_ver)).color(Color32::from_rgb(180, 185, 195)));
                                                                ui.add_space(15.0);
                                                                ui.label(egui::RichText::new("En Son Sürüm:").strong().color(Color32::WHITE));
                                                                ui.label(egui::RichText::new(format!("v{}", info.latest_version)).color(theme.gold).strong());
                                                            });

                                                            ui.add_space(6.0);
                                                            ui.horizontal(|ui| {
                                                                if info.is_update_available {
                                                                    ui.label(
                                                                        egui::RichText::new(format!("✨ Yeni Güncelleme Mevcut: v{} ➔ v{}", info.current_version, info.latest_version))
                                                                            .color(theme.ps_cyan)
                                                                            .strong(),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        egui::RichText::new("✓ RPCS3 ve God of War: Ascension En Güncel Sürümde!")
                                                                            .color(Color32::from_rgb(0, 230, 140))
                                                                            .strong(),
                                                                    );
                                                                }
                                                            });

                                                            ui.add_space(10.0);
                                                            ui.separator();
                                                            ui.add_space(10.0);

                                                            ui.label(egui::RichText::new(format!("Tespit Edilen Güncelleme Paketleri ({} adet):", info.packages.len())).strong().color(Color32::WHITE));
                                                            ui.add_space(6.0);

                                                            let cur_num = crate::param_sfo::parse_ps3_version_num(&info.current_version);
                                                            let mut next_found = false;

                                                            for (pkg_idx, pkg) in info.packages.iter().enumerate() {
                                                                let row_idx = pkg_idx + 1;
                                                                let is_pkg_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == row_idx;
                                                                let pkg_num = crate::param_sfo::parse_ps3_version_num(&pkg.version);
                                                                let is_installed = pkg_num <= cur_num && cur_num > 100;
                                                                let is_next = !is_installed && !next_found;
                                                                if is_next {
                                                                    next_found = true;
                                                                }

                                                                ui.horizontal(|ui| {
                                                                    let dot_color = if is_installed {
                                                                        Color32::from_rgb(0, 230, 140)
                                                                    } else if is_next {
                                                                        theme.ps_cyan
                                                                    } else {
                                                                        Color32::from_rgb(160, 170, 185)
                                                                    };

                                                                    ui.label(egui::RichText::new(format!("● Paket v{}", pkg.version)).strong().color(dot_color));
                                                                    ui.add_space(10.0);
                                                                    ui.label(egui::RichText::new(format!("{:.1} MB", pkg.size_mb)).color(Color32::from_rgb(220, 225, 235)));
                                                                    ui.add_space(15.0);

                                                                    if is_installed {
                                                                        ui.label(
                                                                            egui::RichText::new("✓ RPCS3'TE KURULU VE AKTİF")
                                                                                .font(egui::FontId::proportional(12.0))
                                                                                .color(Color32::from_rgb(0, 230, 140))
                                                                                .strong(),
                                                                        );
                                                                        ui.add_space(8.0);
                                                                        let reinstall_resp = Self::render_focus_button(
                                                                            ui,
                                                                            "Tekrar Kur",
                                                                            Color32::from_rgba_unmultiplied(40, 45, 55, 180),
                                                                            is_pkg_focused,
                                                                            false,
                                                                            Vec2::new(100.0, 26.0),
                                                                            theme,
                                                                        );

                                                                        if reinstall_resp.clicked() && !pkg_download_active {
                                                                            *out_ascension_action = AscensionHubAction::DownloadPkg {
                                                                                url: pkg.url.clone(),
                                                                                ver: pkg.version.clone(),
                                                                                size_bytes: pkg.size_bytes,
                                                                            };
                                                                        }
                                                                    } else {
                                                                        let (btn_text, btn_fill) = if is_next {
                                                                            (
                                                                                format!(" ⬇️ v{} Güncellemesini İndir ve Kur (.pkg) ⚡ (Sıradaki) ", pkg.version),
                                                                                Color32::from_rgb(0, 110, 210),
                                                                            )
                                                                        } else {
                                                                            (
                                                                                format!(" ⬇️ v{} Güncellemesini İndir ve Kur (.pkg) ", pkg.version),
                                                                                Color32::from_rgb(18, 120, 85),
                                                                            )
                                                                        };

                                                                        let dl_resp = Self::render_focus_button(
                                                                            ui,
                                                                            &btn_text,
                                                                            btn_fill,
                                                                            is_pkg_focused,
                                                                            false,
                                                                            Vec2::new(280.0, 30.0),
                                                                            theme,
                                                                        );

                                                                        if dl_resp.clicked() && !pkg_download_active {
                                                                            *out_ascension_action = AscensionHubAction::DownloadPkg {
                                                                                url: pkg.url.clone(),
                                                                                ver: pkg.version.clone(),
                                                                                size_bytes: pkg.size_bytes,
                                                                            };
                                                                        }
                                                                    }
                                                                });
                                                                ui.add_space(4.0);
                                                            }
                                                        });
                                                    }

                                                    if pkg_download_active {
                                                        Self::render_group_card(ui, Some("GÜNCELLEME İNDİRME VE KURULUM DURUMU"), |ui| {
                                                            ui.vertical(|ui| {
                                                                ui.label(egui::RichText::new("Resmi Paket İndiriliyor & RPCS3'e Enjekte Ediliyor:").strong().color(theme.ps_cyan));
                                                                ui.add_space(6.0);
                                                                let fraction = (pkg_progress_pct / 100.0).clamp(0.0, 1.0);
                                                                let pb = egui::ProgressBar::new(fraction)
                                                                    .text(format!("%{:.1}", pkg_progress_pct))
                                                                    .corner_radius(CornerRadius::same(5));
                                                                ui.add(pb);
                                                                ui.add_space(6.0);
                                                                ui.label(egui::RichText::new(pkg_task_msg).color(Color32::from_rgb(200, 215, 235)).font(egui::FontId::proportional(11.5)));
                                                            });
                                                        });
                                                    }
                                                } else if is_gow3 {
                                                    Self::render_group_card(ui, Some("HİKAYE ÖZETİ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new(game.story)
                                                                .color(Color32::from_rgb(225, 230, 240))
                                                                .font(egui::FontId::proportional(14.0))
                                                                .line_height(Some(22.0)),
                                                        );
                                                    });

                                                    ui.add_space(8.0);
                                                    if let Ok(mut mgr) = trophy_manager.lock() {
                                                        let mut back_clicked = false;
                                                        crate::trophy::render_trophy_dashboard(ui, &mut mgr, "tr", &mut back_clicked);
                                                    }
                                                } else {
                                                    Self::render_group_card(ui, Some("KUPA İSTATİSTİKLERİ"), |ui| {
                                                        let total_trophies = game.trophies.len();
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new(format!("Toplam {} Kupa", total_trophies)).strong().color(Color32::WHITE));
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("🏆 1 Platinyum").color(Color32::from_rgb(180, 210, 255)).strong());
                                                            ui.add_space(10.0);
                                                            ui.label(egui::RichText::new("🥇 Altın").color(theme.gold).strong());
                                                            ui.add_space(10.0);
                                                            ui.label(egui::RichText::new("🥈 Gümüş").color(Color32::from_rgb(200, 205, 215)).strong());
                                                            ui.add_space(10.0);
                                                            ui.label(egui::RichText::new("🥉 Bronz").color(Color32::from_rgb(205, 127, 50)).strong());
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("KUPA LİSTESİ"), |ui| {
                                                        for trophy in &game.trophies {
                                                            ui.horizontal(|ui| {
                                                                ui.label(
                                                                    egui::RichText::new(trophy.tier.icon_str())
                                                                        .color(trophy.tier.color())
                                                                        .font(egui::FontId::proportional(15.0))
                                                                        .strong(),
                                                                );
                                                                ui.add_space(8.0);
                                                                ui.vertical(|ui| {
                                                                    ui.label(
                                                                        egui::RichText::new(trophy.title)
                                                                            .color(Color32::WHITE)
                                                                            .font(egui::FontId::proportional(13.5))
                                                                            .strong(),
                                                                    );
                                                                    ui.label(
                                                                        egui::RichText::new(trophy.desc)
                                                                            .color(Color32::from_rgb(150, 165, 185))
                                                                            .font(egui::FontId::proportional(11.5)),
                                                                    );
                                                                });
                                                            });
                                                            ui.add_space(6.0);
                                                        }
                                                    });
                                                }
                                            }

                                            // ----------------------------------------------------
                                            // TAB 5: PCSX2 HD DOKU DEĞİŞTİRME VEYA GOW3 MOD YÖNETİCİSİ
                                            // ----------------------------------------------------
                                            5 => {
                                                if is_ascension {
                                                    Self::render_group_card(ui, Some("HİKAYE ÖZETİ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new(game.story)
                                                                .color(Color32::from_rgb(225, 230, 240))
                                                                .font(egui::FontId::proportional(14.0))
                                                                .line_height(Some(22.0)),
                                                        );
                                                    });

                                                    Self::render_group_card(ui, Some("OYUN KÜNYESİ VE PLATFORM"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Platform:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new("PlayStation 3 (RPCS3)").color(theme.ps_cyan).strong());
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("Çıkış Yılı:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new("2013").color(theme.gold).strong());
                                                            ui.add_space(20.0);
                                                            ui.label(egui::RichText::new("Geliştirici:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new("Santa Monica Studio").color(Color32::WHITE));
                                                        });
                                                    });
                                                } else if is_ps2 {
                                                    // PCSX2 HD TEXTURE REPLACEMENT (DOKU DEĞİŞTİRME)
                                                    let p_cfg = pcsx2_configs.entry(game.id.to_string()).or_default();
                                                    let mut p_changed = false;

                                                    Self::render_group_card(ui, Some("PCSX2 HD DOKU DEĞİŞTİRME AYARLARI"), |ui| {
                                                        let is_load_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        if Self::render_focus_toggle_row(ui, "HD Doku Değiştirmeyi Etkinleştir (Load Texture Replacements)", "Orijinal dokuların üzerine replacements klasöründeki yüksek çözünürlüklü dokuları yükler.", &mut p_cfg.load_texture_replacements, is_load_focused) {
                                                            p_changed = true;
                                                        }

                                                        ui.add_space(8.0);
                                                        let is_precache_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                        if Self::render_focus_toggle_row(ui, "Dokuları RAM'e Önceden Yükle (Precache Texture Replacements)", "HD dokuları oyun başlarken belleğe alır; oyun içi kaplama gecikmelerini önler.", &mut p_cfg.precache_texture_replacements, is_precache_focused) {
                                                            p_changed = true;
                                                        }

                                                        ui.add_space(8.0);
                                                        let is_dump_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                        if Self::render_focus_toggle_row(ui, "Orijinal Dokuları Dök (Dump Replaceable Textures)", "Mod yapımcıları için orijinal oyun kaplamalarını 'dumps/' klasörüne aktarır.", &mut p_cfg.dump_replaceable_textures, is_dump_focused) {
                                                            p_changed = true;
                                                        }
                                                    });

                                                    let tex_dir = p_cfg.get_game_textures_dir(game.id);
                                                    let count = p_cfg.count_replacement_textures(game.id);

                                                    Self::render_group_card(ui, Some("DOKU KLASÖR YÖNETİMİ & AKTİF PAKET DURUMU"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Doku Klasörü:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(tex_dir.to_string_lossy()).color(theme.ps_cyan).font(egui::FontId::monospace(11.0)));
                                                        });

                                                        ui.add_space(6.0);

                                                        let is_row3_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 3;
                                                        ui.horizontal(|ui| {
                                                            if count > 0 {
                                                                ui.label(egui::RichText::new(format!("✓ {} adet HD doku dosyası algılandı ve hazır (.png / .dds)", count)).strong().color(Color32::from_rgb(0, 230, 140)));
                                                            } else {
                                                                ui.label(egui::RichText::new("ℹ Henüz bu oyun için HD doku yüklenmedi (0 dosya algılandı).").color(Color32::from_rgb(255, 200, 100)));
                                                            }

                                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                let resp_count = Self::render_focus_button(
                                                                    ui,
                                                                    " ⟳ Yeniden Say ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row3_focused && hub_content_focus_col == 1,
                                                                    false,
                                                                    Vec2::new(130.0, 30.0),
                                                                    theme,
                                                                );
                                                                if resp_count.clicked() {
                                                                    audio.play_confirm();
                                                                    *status_msg = Some((format!("Doku dosyaları güncellendi: {} dosya bulundu.", p_cfg.count_replacement_textures(game.id)), false));
                                                                }

                                                                let resp_open = Self::render_focus_button(
                                                                    ui,
                                                                    " 📁 Doku Klasörünü Aç ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row3_focused && hub_content_focus_col == 0,
                                                                    false,
                                                                    Vec2::new(170.0, 30.0),
                                                                    theme,
                                                                );
                                                                if resp_open.clicked() {
                                                                    audio.play_confirm();
                                                                    p_cfg.open_replacements_dir(game.id);
                                                                }
                                                            });
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("HD DOKU PAKETİ KURULUM REHBERİ"), |ui| {
                                                        ui.label(
                                                            egui::RichText::new(
                                                                "1. God of War 1 / 2 için hazırlanmış bir HD Texture Pack (PNG veya DDS formatında) edinin.\n\
                                                                 2. Yukarıdaki '📁 Doku Klasörünü Aç' butonuna tıklayın ve dokuları doğrudan açılan replacements klasörüne yapıştırın.\n\
                                                                 3. 'HD Doku Değiştirmeyi Etkinleştir' ayarını açık tutun.\n\
                                                                 4. Oyunu başlattığınızda PCSX2 tüm dokuları orijinal modellerin üzerine otomatik olarak giydirecektir."
                                                            )
                                                            .color(theme.text_muted)
                                                            .font(egui::FontId::proportional(12.0))
                                                            .line_height(Some(19.0)),
                                                        );
                                                    });

                                                    if p_changed {
                                                        audio.play_confirm();
                                                        if let Err(e) = p_cfg.save_sync(game.id) {
                                                            *status_msg = Some((format!("PCSX2 doku ayarı kaydedilemedi: {}", e), true));
                                                        } else {
                                                            *status_msg = Some(("PCSX2 HD Doku ayarları kaydedildi ve oyuna uygulandı!".to_string(), false));
                                                        }
                                                    }
                                                } else if is_psp {
                                                    // PPSSPP HD TEXTURE REPLACEMENT (DOKU DEĞİŞTİRME)
                                                    let p_cfg = ppsspp_configs.entry(game.id.to_string()).or_default();
                                                    let mut p_changed = false;

                                                    Self::render_group_card(ui, Some("PPSSPP HD DOKU DEĞİŞTİRME AYARLARI"), |ui| {
                                                        let is_rep_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                        if Self::render_focus_toggle_row(ui, "HD Dokuları Değiştir (Replace Textures)", "TEXTURES/<Serial> klasöründeki yüksek çözünürlüklü dokuları oyuna aktarır.", &mut p_cfg.replace_textures, is_rep_focused) {
                                                            p_changed = true;
                                                        }

                                                        ui.add_space(8.0);
                                                        let is_save_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 1;
                                                        if Self::render_focus_toggle_row(ui, "Yeni Dokuları Diske Kaydet (Save New Textures)", "Mod yapımcıları için oyunun kullandığı yeni dokuları diske döker (dump eder).", &mut p_cfg.save_new_textures, is_save_focused) {
                                                            p_changed = true;
                                                        }
                                                    });

                                                    let tex_dir = crate::ppsspp_config::PpssppConfig::get_game_textures_dir(game.id);
                                                    let count = crate::ppsspp_config::PpssppConfig::count_replacement_textures(game.id);

                                                    Self::render_group_card(ui, Some("DOKU KLASÖR YÖNETİMİ & AKTİF PAKET DURUMU"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            ui.label(egui::RichText::new("Doku Klasörü:").strong().color(Color32::WHITE));
                                                            ui.label(egui::RichText::new(tex_dir.to_string_lossy()).color(theme.ps_cyan).font(egui::FontId::monospace(11.0)));
                                                        });

                                                        ui.add_space(6.0);

                                                        let is_row2_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 2;
                                                        ui.horizontal(|ui| {
                                                            if count > 0 {
                                                                ui.label(egui::RichText::new(format!("✓ {} adet HD doku dosyası algılandı ve hazır (.png / .dds)", count)).strong().color(Color32::from_rgb(0, 230, 140)));
                                                            } else {
                                                                ui.label(egui::RichText::new("ℹ Henüz bu oyun için HD doku yüklenmedi (0 dosya algılandı).").color(Color32::from_rgb(255, 200, 100)));
                                                            }

                                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                let resp_count = Self::render_focus_button(
                                                                    ui,
                                                                    " ⟳ Yeniden Say ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row2_focused && hub_content_focus_col == 1,
                                                                    false,
                                                                    Vec2::new(130.0, 30.0),
                                                                    theme,
                                                                );
                                                                if resp_count.clicked() {
                                                                    audio.play_confirm();
                                                                    *status_msg = Some((format!("Doku dosyaları güncellendi: {} dosya bulundu.", crate::ppsspp_config::PpssppConfig::count_replacement_textures(game.id)), false));
                                                                }

                                                                let resp_open = Self::render_focus_button(
                                                                    ui,
                                                                    " 📁 Doku Klasörünü Aç ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row2_focused && hub_content_focus_col == 0,
                                                                    false,
                                                                    Vec2::new(170.0, 30.0),
                                                                    theme,
                                                                );
                                                                if resp_open.clicked() {
                                                                    audio.play_confirm();
                                                                    let _ = crate::ppsspp_config::PpssppConfig::open_textures_dir(game.id);
                                                                }
                                                            });
                                                        });
                                                    });

                                                    Self::render_group_card(ui, Some("PPSSPP HD DOKU PAKETİ KURULUM REHBERİ"), |ui| {
                                                        let serial = crate::ppsspp_config::PpssppConfig::get_serial_for_game(game.id).unwrap_or("UCUS98653");
                                                        ui.label(
                                                            egui::RichText::new(
                                                                format!(
                                                                    "1. God of War (PSP) için hazırlanmış bir HD Texture Pack (PNG veya DDS) indirin.\n\
                                                                     2. Yukarıdaki '📁 Doku Klasörünü Aç' butonuna tıklayın.\n\
                                                                     3. Dokuların doğrudan '~/.config/ppsspp/PSP/TEXTURES/{}' klasörü içine yerleştiğinden emin olun.\n\
                                                                     4. 'HD Dokuları Değiştir' ayarını açık tutun.\n\
                                                                     5. Oyuna girdiğinizde PPSSPP orijinal dokular yerine yüksek çözünürlüklü dokuları yükleyecektir.",
                                                                    serial
                                                                )
                                                            )
                                                            .color(theme.text_muted)
                                                            .font(egui::FontId::proportional(12.0))
                                                            .line_height(Some(19.0)),
                                                        );
                                                    });

                                                    if p_changed {
                                                        audio.play_confirm();
                                                        if let Err(e) = p_cfg.save_sync(game.id) {
                                                            *status_msg = Some((format!("PPSSPP doku ayarı kaydedilemedi: {}", e), true));
                                                        } else {
                                                            *status_msg = Some(("PPSSPP HD Doku ayarları kaydedildi ve oyuna uygulandı!".to_string(), false));
                                                        }
                                                    }
                                                } else {
                                                    // GOW 3 ENTEGRE MOD YÖNETİCİSİ (DİREKT SENKRONİZASYONLU)
                                                    Self::render_group_card(ui, Some("MOD YÖNETİM MERKEZİ"), |ui| {
                                                        ui.horizontal(|ui| {
                                                            let active_count = installed_mods.iter().filter(|m| m.is_enabled).count();
                                                            ui.label(
                                                                egui::RichText::new(format!("Toplam {} Mod ({} Aktif)", installed_mods.len(), active_count))
                                                                    .color(Color32::WHITE)
                                                                    .strong(),
                                                            );

                                                            let is_row0_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == 0;
                                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                let scan_resp = Self::render_focus_button(
                                                                    ui,
                                                                    " ⟳ Yeniden Tara ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row0_focused && hub_content_focus_col == 1,
                                                                    false,
                                                                    Vec2::new(130.0, 30.0),
                                                                    theme,
                                                                );
                                                                if scan_resp.clicked() {
                                                                    audio.play_confirm();
                                                                    *installed_mods = scan_installed_mods(base_dir, &mods_config.disabled);
                                                                    *status_msg = Some(("Modlar başarıyla güncellendi!".to_string(), false));
                                                                }

                                                                let open_resp = Self::render_focus_button(
                                                                    ui,
                                                                    " 📁 Modlar Klasörünü Aç ",
                                                                    Color32::from_rgb(38, 48, 68),
                                                                    is_row0_focused && hub_content_focus_col == 0,
                                                                    false,
                                                                    Vec2::new(170.0, 30.0),
                                                                    theme,
                                                                );
                                                                if open_resp.clicked() {
                                                                    open_mods_folder(base_dir);
                                                                }
                                                            });
                                                        });
                                                    });

                                                    if installed_mods.is_empty() {
                                                        Self::render_group_card(ui, None, |ui| {
                                                            ui.vertical_centered(|ui| {
                                                                ui.add_space(14.0);
                                                                ui.label(egui::RichText::new("📁 Yüklü Mod Bulunamadı").font(egui::FontId::proportional(16.0)).color(Color32::WHITE));
                                                                ui.add_space(4.0);
                                                                ui.label(
                                                                    egui::RichText::new("God of War III modlarını 'mods/' klasörüne ekleyerek doğrudan bu panelden aktif veya pasif yapabilirsiniz.")
                                                                        .color(theme.text_muted)
                                                                        .font(egui::FontId::proportional(12.0)),
                                                                );
                                                                ui.add_space(10.0);
                                                                if ui.button("Modlar Klasörünü Aç").clicked() {
                                                                    open_mods_folder(base_dir);
                                                                }
                                                                ui.add_space(14.0);
                                                            });
                                                        });
                                                    } else {
                                                        for (m_idx, mod_item) in installed_mods.iter_mut().enumerate() {
                                                            let mut enabled = mod_item.is_enabled;
                                                            let card_title = format!("{}  (v{})", mod_item.title, mod_item.version);
                                                            let mut state_changed = false;
                                                            let is_mod_focused = hub_focus_pane == crate::app::HubFocusPane::RightContent && hub_content_focus_idx == (1 + m_idx);

                                                            Self::render_group_card(ui, Some(&card_title), |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.vertical(|ui| {
                                                                        if !mod_item.author.is_empty() {
                                                                            ui.label(egui::RichText::new(format!("Yazar: {}", mod_item.author)).color(theme.ps_cyan).font(egui::FontId::proportional(11.0)));
                                                                        }
                                                                        if !mod_item.description.is_empty() {
                                                                            ui.label(egui::RichText::new(&mod_item.description).color(Color32::from_rgb(180, 185, 200)).font(egui::FontId::proportional(11.5)));
                                                                        }
                                                                        ui.label(egui::RichText::new(format!("Dosya Sayısı: {} dosya", mod_item.file_count)).color(theme.text_muted).font(egui::FontId::proportional(10.5)));
                                                                    });

                                                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                                        let sw = Self::toggle_switch(ui, &mut enabled);
                                                                        if is_mod_focused {
                                                                            ui.painter().rect_stroke(
                                                                                sw.rect.expand(3.0),
                                                                                CornerRadius::same(12),
                                                                                Stroke::new(2.0, theme.ps_cyan),
                                                                                StrokeKind::Outside,
                                                                            );
                                                                        }
                                                                        if sw.changed() {
                                                                            state_changed = true;
                                                                        }
                                                                    });
                                                                });
                                                            });

                                                            if state_changed {
                                                                audio.play_confirm();
                                                                mod_item.is_enabled = enabled;
                                                                if enabled {
                                                                    mods_config.disabled.retain(|x| x != &mod_item.folder_name);
                                                                } else {
                                                                    if !mods_config.disabled.contains(&mod_item.folder_name) {
                                                                        mods_config.disabled.push(mod_item.folder_name.clone());
                                                                    }
                                                                }
                                                                let _ = mods_config.save(base_dir);

                                                                // CRITICAL: Synchronize GOW3 launcher_config.json so gow3-launcher --play applies the mods!
                                                                if let Some((dir, cfg)) = gow3_cfg {
                                                                    cfg.disabled_mods = mods_config.disabled.clone();
                                                                    let _ = cfg.save_sync(dir);
                                                                }

                                                                *status_msg = Some((format!("Mod '{}' durumu güncellendi ve oyuna enjekte edildi!", mod_item.title), false));
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            _ => {}
                                        }

                                        if let Some((msg, is_err)) = status_msg {
                                            ui.add_space(10.0);
                                            let col = if *is_err { Color32::from_rgb(255, 90, 90) } else { Color32::from_rgb(90, 255, 160) };
                                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col));
                                        }

                                        ui.add_space(24.0);
                                    });
                                    ui.add_space(28.0);
                                });
                            });
                        },
                    );
                }
            }
        });
    }

    /// Render Rich Slide-Down Top Management & Profile Hub Drawer
    pub fn render_top_hub_drawer(
        ui: &mut egui::Ui,
        drawer_rect: Rect,
        config: &mut LauncherConfig,
        _games: &[GameItem],
        base_dir: &Path,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        textures: &TextureStore,
        top_hub_open: &mut bool,
        request_exit: &mut bool,
        status_msg: &mut Option<(String, bool)>,
        trophy_manager: &Arc<std::sync::Mutex<crate::trophy::TrophyManager>>,
        open_trophies: &mut bool,
        open_bios_firmware: &mut bool,
        open_launcher_settings: &mut bool,
        out_request_avatar_picker: &mut bool,
        out_reset_avatar: &mut bool,
        focus_idx: usize,
        focus_col: usize,
    ) {
        if drawer_rect.height() < 50.0 || drawer_rect.width() < 100.0 {
            return;
        }

        let safe_clip = ui.clip_rect().intersect(drawer_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let painter = ui.painter_at(drawer_rect);
        // Deep modern dark acrylic glass background with slight cyan tint
        painter.rect_filled(
            drawer_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(12, 14, 22, 250),
        );
        painter.line_segment(
            [Pos2::new(drawer_rect.min.x, drawer_rect.max.y), Pos2::new(drawer_rect.max.x, drawer_rect.max.y)],
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 120)),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(drawer_rect), |ui| {
            ui.set_clip_rect(safe_clip);
            // Header bar
            let header_h = 56.0;
            let header_rect = Rect::from_min_size(drawer_rect.min, Vec2::new(drawer_rect.width(), header_h));
            let header_painter = ui.painter_at(header_rect);
            header_painter.rect_filled(
                header_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(18, 20, 30, 220),
            );
            header_painter.line_segment(
                [Pos2::new(header_rect.min.x, header_rect.max.y), Pos2::new(header_rect.max.x, header_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        egui::RichText::new("SİSTEM VE KULLANICI PROFİLİ MERKEZİ")
                            .font(egui::FontId::new(20.0, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("TOP HUB & UTILITY DRAWER • v0.6")
                            .font(egui::FontId::proportional(11.5))
                            .color(theme.ps_cyan)
                            .strong(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(28.0);
                        let close_btn = egui::Button::new(
                            egui::RichText::new(" ▼ Kapat ve Ana Ekrana Dön (↓ / Esc) ")
                                .font(egui::FontId::proportional(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgba_unmultiplied(35, 38, 50, 210))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(240.0, 34.0));

                        if ui.add(close_btn).clicked() {
                            audio.play_back();
                            *top_hub_open = false;
                        }
                    });
                });
            });

            // Body Area with 2-Column Grid
            let body_rect = Rect::from_min_max(
                Pos2::new(drawer_rect.min.x, drawer_rect.min.y + header_h),
                drawer_rect.max,
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("top_hub_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(14.0);
                        let compact = drawer_rect.width() < 1180.0;
                        let side_pad = if compact { 16.0 } else { 32.0 };
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            let avail_w = (ui.available_width() - side_pad).max(300.0);
                            let col_w = ((avail_w - 20.0) / 2.0).max(260.0);

                            // LEFT COLUMN: Kullanıcı Profili + Kupa Vitrini
                            ui.allocate_ui_with_layout(
                                Vec2::new(col_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    let (plat_u, plat_t, gold_u, gold_t, silv_u, silv_t, bron_u, bron_t, gow3_u, gow3_t, gow3_p, total_u, total_t, overall_pct) = {
                                        let should_sync = ui.ctx().data_mut(|d| {
                                            let id = egui::Id::new("top_hub_trophy_last_sync");
                                            let prev: Option<std::time::Instant> = d.get_temp(id);
                                            let now = std::time::Instant::now();
                                            let due = prev.map(|t| now.duration_since(t).as_secs_f32() >= 2.0).unwrap_or(true);
                                            if due {
                                                d.insert_temp(id, now);
                                            }
                                            due
                                        });
                                        if let Ok(mut mgr) = trophy_manager.lock() {
                                            if should_sync {
                                                mgr.sync_from_disk();
                                            }
                                            let plat_u = mgr.db.unlocked_by_grade(crate::trophy::TrophyGrade::Platinum);
                                            let plat_t = mgr.db.total_by_grade(crate::trophy::TrophyGrade::Platinum);
                                            let gold_u = mgr.db.unlocked_by_grade(crate::trophy::TrophyGrade::Gold);
                                            let gold_t = mgr.db.total_by_grade(crate::trophy::TrophyGrade::Gold);
                                            let silv_u = mgr.db.unlocked_by_grade(crate::trophy::TrophyGrade::Silver);
                                            let silv_t = mgr.db.total_by_grade(crate::trophy::TrophyGrade::Silver);
                                            let bron_u = mgr.db.unlocked_by_grade(crate::trophy::TrophyGrade::Bronze);
                                            let bron_t = mgr.db.total_by_grade(crate::trophy::TrophyGrade::Bronze);

                                            let g3_u = mgr.db.unlocked_count();
                                            let g3_t = mgr.db.total_count();
                                            let g3_p = mgr.db.percentage();

                                            // Sadece kupa sistemi aktif olan oyunlar gerçek zamanlı dahil edilir (GOW 3)
                                            let t_u = g3_u;
                                            let t_t = g3_t;
                                            let o_pct = if t_t > 0 { (t_u as f32 / t_t as f32) * 100.0 } else { 0.0 };

                                            (plat_u, plat_t, gold_u, gold_t, silv_u, silv_t, bron_u, bron_t, g3_u, g3_t, g3_p, t_u, t_t, o_pct)
                                        } else {
                                            (0, 1, 0, 5, 0, 10, 0, 19, 0, 35, 0.0, 0, 35, 0.0)
                                        }
                                    };

                                    let (player_level, player_rank) = if total_u == 0 {
                                        (1, "Sparta Acemisi")
                                    } else {
                                        let lvl = ((gow3_p / 100.0) * 49.0).round() as u32 + 1;
                                        let rank = match lvl {
                                            1..=9 => "Sparta Askeri",
                                            10..=19 => "Rodos Kuşatmacısı",
                                            20..=34 => "Olimpos Fatihi",
                                            35..=49 => "Titanların Efendisi",
                                            _ => "Savaş Tanrısı",
                                        };
                                        (lvl, rank)
                                    };

                                    // 1. KULLANICI PROFİLİ VE DURUM
                                    Self::render_group_card(ui, Some("KULLANICI PROFİLİ VE DURUM"), |ui| {
                                        ui.horizontal(|ui| {
                                            // Avatar Kolonu (Tıklanabilir Avatar + Değiştir / Sıfırla Butonları)
                                            ui.vertical(|ui| {
                                                let (avatar_rect, avatar_resp) = ui.allocate_exact_size(Vec2::new(56.0, 56.0), egui::Sense::click());
                                                let p = ui.painter();
                                                if let Some(avatar_tex) = textures.get("kratos_avatar") {
                                                    let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
                                                    p.image(avatar_tex.id(), avatar_rect, uv, Color32::WHITE);
                                                }
                                                let border_color = if avatar_resp.hovered() {
                                                    theme.ps_cyan
                                                } else {
                                                    Color32::from_rgba_unmultiplied(255, 255, 255, 45)
                                                };
                                                p.rect_stroke(avatar_rect, CornerRadius::same(8), Stroke::new(1.5, border_color), StrokeKind::Inside);

                                                if avatar_resp.hovered() {
                                                    p.rect_filled(avatar_rect, CornerRadius::same(8), Color32::from_rgba_unmultiplied(0, 0, 0, 150));
                                                    p.text(
                                                        avatar_rect.center(),
                                                        egui::Align2::CENTER_CENTER,
                                                        "📷 Değiştir",
                                                        egui::FontId::proportional(10.5),
                                                        Color32::WHITE,
                                                    );
                                                }

                                                if avatar_resp.clicked() {
                                                    audio.play_confirm();
                                                    *out_request_avatar_picker = true;
                                                }

                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    let change_focused = focus_idx == 0 && focus_col == 0;
                                                    let reset_focused = focus_idx == 0 && focus_col == 1;

                                                    let change_btn = egui::Button::new(
                                                        egui::RichText::new(if change_focused { "▶ 📷 Değiştir" } else { "📷 Değiştir" })
                                                            .font(egui::FontId::proportional(10.5))
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(if change_focused { Color32::from_rgb(0, 110, 220) } else { Color32::from_rgba_unmultiplied(35, 45, 65, 220) })
                                                    .stroke(if change_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 190, 255, 120)) })
                                                    .corner_radius(CornerRadius::same(4));

                                                    if ui.add(change_btn).on_hover_text("Özel bir profil resmi (.png, .jpg, .webp) yükleyin").clicked() {
                                                        audio.play_confirm();
                                                        *out_request_avatar_picker = true;
                                                    }

                                                    if !config.user_avatar_path.is_empty() {
                                                        let reset_btn = egui::Button::new(
                                                            egui::RichText::new(if reset_focused { "▶ ⟳" } else { "⟳" })
                                                                .font(egui::FontId::proportional(11.0))
                                                                .color(Color32::from_rgb(240, 180, 180)),
                                                        )
                                                        .fill(if reset_focused { Color32::from_rgb(180, 40, 40) } else { Color32::from_rgba_unmultiplied(65, 30, 30, 210) })
                                                        .stroke(if reset_focused { Stroke::new(2.5, Color32::from_rgb(255, 100, 100)) } else { Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 100, 100, 90)) })
                                                        .corner_radius(CornerRadius::same(4));

                                                        if ui.add(reset_btn).on_hover_text("Varsayılan Kratos avatarına geri dön").clicked() {
                                                            audio.play_confirm();
                                                            *out_reset_avatar = true;
                                                        }
                                                    }
                                                });
                                            });
                                            ui.add_space(14.0);

                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    let name_focused = focus_idx == 1;
                                                    let label_txt = if name_focused { "▶ Oyuncu Adı:" } else { "Oyuncu Adı:" };
                                                    ui.label(egui::RichText::new(label_txt).strong().color(if name_focused { Color32::from_rgb(0, 245, 255) } else { Color32::WHITE }));
                                                    let mut te = egui::TextEdit::singleline(&mut config.user_profile_name).desired_width(160.0);
                                                    if name_focused {
                                                        te = te.text_color(Color32::from_rgb(0, 245, 255));
                                                    }
                                                    if ui.add(te).changed() {
                                                        let _ = config.save(base_dir);
                                                    }
                                                });
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    ui.label(egui::RichText::new(format!("⭐ Seviye {} — {} • Sürüm v0.6", player_level, player_rank)).color(theme.gold).strong());
                                                    ui.label(egui::RichText::new("•").color(theme.text_muted));
                                                    ui.label(egui::RichText::new("🟢 Çevrim İçi").color(Color32::from_rgb(0, 230, 140)));
                                                    ui.label(egui::RichText::new("•").color(theme.text_muted));
                                                    let os_badge = if crate::platform::is_windows() {
                                                        "🪟 Windows • Dual-Boot"
                                                    } else {
                                                        "🐧 Linux • Dual-Boot"
                                                    };
                                                    ui.label(egui::RichText::new(os_badge).color(theme.ps_cyan).font(egui::FontId::proportional(11.0)));
                                                });
                                                ui.add_space(2.0);
                                                let total_hours = config.total_play_time_seconds / 3600;
                                                let last_game_display = if config.last_played_game.is_empty() {
                                                    "Henüz Oynanmadı".to_string()
                                                } else {
                                                    config.last_played_game.clone()
                                                };
                                                ui.label(
                                                    egui::RichText::new(format!("⏱️ Toplam Oynama Süresi: {} Saat  •  Son: {}", total_hours, last_game_display))
                                                        .color(theme.text_muted)
                                                        .font(egui::FontId::proportional(11.0)),
                                                );
                                            });
                                        });
                                    });

                                    // 2. GENEL KUPA VİTRİNİ (Global Trophy Showcase - Real-time)
                                    Self::render_group_card(ui, Some("GENEL KUPA VİTRİNİ (GLOBAL TROPHY SHOWCASE)"), |ui| {
                                        ui.vertical(|ui| {
                                            ui.horizontal(|ui| {
                                                ui.label(egui::RichText::new(format!("🏆 {} / {} Platinyum", plat_u, plat_t)).color(Color32::from_rgb(180, 220, 255)).strong().font(egui::FontId::proportional(13.5)));
                                                ui.add_space(12.0);
                                                ui.label(egui::RichText::new(format!("🥇 {} / {} Altın", gold_u, gold_t)).color(theme.gold).strong());
                                                ui.add_space(10.0);
                                                ui.label(egui::RichText::new(format!("🥈 {} / {} Gümüş", silv_u, silv_t)).color(Color32::from_rgb(205, 210, 220)).strong());
                                                ui.add_space(10.0);
                                                ui.label(egui::RichText::new(format!("🥉 {} / {} Bronz", bron_u, bron_t)).color(Color32::from_rgb(205, 130, 60)).strong());
                                            });

                                            ui.add_space(10.0);

                                            // Real-time Completion Progress Bar
                                            let fraction = (gow3_p / 100.0).clamp(0.0, 1.0);
                                            let bar_h = 18.0;
                                            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(col_w - 40.0, bar_h), egui::Sense::hover());
                                            let p = ui.painter();
                                            p.rect_filled(bar_rect, CornerRadius::same(5), Color32::from_rgb(24, 26, 36));
                                            let fill_w = bar_rect.width() * fraction;
                                            if fill_w > 0.0 {
                                                let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_h));
                                                let bar_color = if fraction >= 1.0 { Color32::from_rgb(180, 225, 255) } else { theme.ps_cyan };
                                                p.rect_filled(fill_rect, CornerRadius::same(5), bar_color);
                                            }
                                            p.text(
                                                bar_rect.center(),
                                                egui::Align2::CENTER_CENTER,
                                                format!("God of War III İlerlemesi: %{:.1} ({} / {} Kupa)", gow3_p, gow3_u, gow3_t),
                                                egui::FontId::proportional(11.0),
                                                Color32::WHITE,
                                            );

                                            ui.add_space(8.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    egui::RichText::new(format!("👑 Aktif Kupa Koleksiyonu: %{:.1} (Toplam {} / {} Kupa)", overall_pct, total_u, total_t))
                                                        .color(theme.gold)
                                                        .font(egui::FontId::proportional(11.5))
                                                        .strong(),
                                                );
                                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                    let view_focused = focus_idx == 2;
                                                    let view_btn = egui::Button::new(
                                                        egui::RichText::new(if view_focused { "▶ 🏆 Kupa Merkezini Aç" } else { "🏆 Kupa Merkezini Aç" })
                                                            .font(egui::FontId::proportional(12.0))
                                                            .color(Color32::WHITE),
                                                    )
                                                    .fill(if view_focused { Color32::from_rgb(0, 140, 255) } else { Color32::from_rgb(0, 110, 220) })
                                                    .stroke(if view_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::NONE })
                                                    .corner_radius(CornerRadius::same(5));

                                                    if ui.add(view_btn).clicked() {
                                                        audio.play_confirm();
                                                        *open_trophies = true;
                                                    }
                                                });
                                            });

                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new("⚡ Gerçek Zamanlı Kupa Takibi: God of War III (Aktif) • Diğer oyunlar emülatör kupa altyapısı bağlandıkça listelenecektir.")
                                                    .font(egui::FontId::proportional(10.5))
                                                    .color(theme.text_muted),
                                            );
                                        });
                                    });
                                },
                            );

                            ui.add_space(18.0);

                            // RIGHT COLUMN: Hızlı Kısayollar + Sistem & Çıkış (Sadeleştirilmiş Profil Hub)
                            ui.allocate_ui_with_layout(
                                Vec2::new(col_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    // 3. HIZLI SİSTEM KISAYOLLARI
                                    Self::render_group_card(ui, Some("HIZLI SİSTEM KISAYOLLARI"), |ui| {
                                        ui.label(
                                            egui::RichText::new("Tüm ekran, yenileme hızı (Hz), ses ve giriş tercihleri ana raftaki 'Launcher Ayarları' kartına taşındı.")
                                                .color(theme.text_muted)
                                                .font(egui::FontId::proportional(11.5)),
                                        );
                                        ui.add_space(10.0);

                                        ui.horizontal_wrapped(|ui| {
                                            let settings_focused = focus_idx == 3 && focus_col == 0;
                                            let settings_btn = egui::Button::new(
                                                egui::RichText::new(if settings_focused { "▶ ⚙ Launcher Ayarlarını Aç" } else { " ⚙ Launcher Ayarlarını Aç " })
                                                    .font(egui::FontId::proportional(12.5))
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(if settings_focused { Color32::from_rgb(0, 145, 255) } else { Color32::from_rgb(0, 110, 210) })
                                            .stroke(if settings_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, theme.ps_cyan) })
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(Vec2::new(210.0, 34.0));

                                            if ui.add(settings_btn).clicked() {
                                                audio.play_confirm();
                                                *open_launcher_settings = true;
                                            }

                                            ui.add_space(8.0);

                                            let fw_focused = focus_idx == 3 && focus_col == 1;
                                            let fw_open_btn = egui::Button::new(
                                                egui::RichText::new(if fw_focused { "▶ ⚡ BIOS & Firmware Hub" } else { " ⚡ BIOS & Firmware Hub " })
                                                    .font(egui::FontId::proportional(12.5))
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(if fw_focused { Color32::from_rgb(0, 140, 120) } else { Color32::from_rgb(16, 120, 100) })
                                            .stroke(if fw_focused { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(0, 240, 180)) })
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(Vec2::new(200.0, 34.0));

                                            if ui.add(fw_open_btn).clicked() {
                                                audio.play_confirm();
                                                *open_bios_firmware = true;
                                            }
                                        });
                                    });

                                    // 4. OTURUM ÖZETİ VE GÜÇ / ÇIKIŞ
                                    Self::render_group_card(ui, Some("OTURUM ÖZETİ VE GÜÇ"), |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!("🖥️ Mod: {}", config.display_mode))
                                                    .color(Color32::from_rgb(200, 215, 235))
                                                    .font(egui::FontId::proportional(12.0)),
                                            );
                                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                                            ui.label(
                                                egui::RichText::new(format!("🎛️ Sıralama: {}", config.game_sort_mode.label()))
                                                    .color(Color32::from_rgb(200, 215, 235))
                                                    .font(egui::FontId::proportional(12.0)),
                                            );
                                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                                            ui.label(
                                                egui::RichText::new(format!("🔊 BGM {} / SFX {}", if config.music_enabled { "Açık" } else { "Kapalı" }, if config.sound_effects_enabled { "Açık" } else { "Kapalı" }))
                                                    .color(Color32::from_rgb(200, 215, 235))
                                                    .font(egui::FontId::proportional(12.0)),
                                            );
                                        });

                                        if let Some((msg, is_err)) = status_msg {
                                            ui.add_space(6.0);
                                            let col = if *is_err { Color32::from_rgb(255, 95, 95) } else { Color32::from_rgb(95, 245, 165) };
                                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col).font(egui::FontId::proportional(11.5)));
                                        }

                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(10.0);

                                        ui.horizontal_wrapped(|ui| {
                                            let exit_focused = focus_idx == 4;
                                            let exit_btn = egui::Button::new(
                                                egui::RichText::new(if exit_focused { "▶  ⏻  Masaüstüne Dön / Çıkış (Esc)" } else { "  ⏻  Masaüstüne Dön / Çıkış (Esc)  " })
                                                    .font(egui::FontId::proportional(13.5))
                                                    .color(Color32::WHITE)
                                                    .strong(),
                                            )
                                            .fill(if exit_focused { Color32::from_rgb(200, 35, 45) } else { Color32::from_rgb(170, 30, 40) })
                                            .stroke(if exit_focused { Stroke::new(2.5, Color32::from_rgb(255, 230, 0)) } else { Stroke::new(1.0, Color32::from_rgb(255, 80, 90)) })
                                            .corner_radius(CornerRadius::same(6))
                                            .min_size(Vec2::new(240.0, 36.0));

                                            if ui.add(exit_btn).clicked() {
                                                audio.play_back();
                                                *request_exit = true;
                                            }

                                            ui.add_space(12.0);
                                            ui.label(
                                                egui::RichText::new(format!("God of War Collection • v0.6 • {} Native", crate::platform::os_display_name()))
                                                    .color(theme.text_muted)
                                                    .font(egui::FontId::proportional(11.0)),
                                            );
                                        });
                                    });
                                },
                            );
                        });
                        ui.add_space(24.0);
                    });
            });
        });
    }

    /// Render Dedicated PS4-Style Launcher Settings Drawer (Card 3: Ekran, Yenileme Hızı Hz, Ses & Kontrolcü)
    pub fn render_launcher_settings_drawer(
        ui: &mut egui::Ui,
        drawer_rect: Rect,
        config: &mut LauncherConfig,
        hardware: &HardwareProfile,
        gamepad: &mut crate::gamepad::GamepadManager,
        base_dir: &Path,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        launcher_settings_open: &mut bool,
        status_msg: &mut Option<(String, bool)>,
        cycle_sort: &mut bool,
        out_pick_custom_bg: &mut bool,
        out_open_bg_studio: &mut bool,
        out_clear_custom_bg: &mut bool,
        out_backup_export: &mut bool,
        out_backup_import: &mut bool,
        backup_task_active: bool,
        backup_task_name: &str,
        out_request_factory_reset: &mut bool,
        focus_idx: usize,
        focus_col: usize,
    ) {
        if drawer_rect.height() < 50.0 || drawer_rect.width() < 100.0 {
            return;
        }

        let safe_clip = ui.clip_rect().intersect(drawer_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let painter = ui.painter_at(drawer_rect);
        painter.rect_filled(
            drawer_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(11, 14, 24, 250),
        );
        painter.line_segment(
            [Pos2::new(drawer_rect.min.x, drawer_rect.min.y), Pos2::new(drawer_rect.max.x, drawer_rect.min.y)],
            Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 130)),
        );

        ui.scope_builder(egui::UiBuilder::new().max_rect(drawer_rect), |ui| {
            ui.set_clip_rect(safe_clip);
            let header_h = 56.0;
            let header_rect = Rect::from_min_size(drawer_rect.min, Vec2::new(drawer_rect.width(), header_h));
            let header_painter = ui.painter_at(header_rect);
            header_painter.rect_filled(
                header_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(16, 20, 34, 230),
            );
            header_painter.line_segment(
                [Pos2::new(header_rect.min.x, header_rect.max.y), Pos2::new(header_rect.max.x, header_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 18)),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.add_space(28.0);
                    ui.label(
                        egui::RichText::new("LAUNCHER AYARLARI")
                            .font(egui::FontId::new(20.0, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(format!("EKRAN • {} Hz MONİTÖR • SES & KONTROL", hardware.refresh_rate_hz))
                            .font(egui::FontId::proportional(11.5))
                            .color(theme.ps_cyan)
                            .strong(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(28.0);
                        let close_btn = egui::Button::new(
                            egui::RichText::new(" ▲ Ana Menüye Dön (Esc) ")
                                .font(egui::FontId::proportional(13.0))
                                .color(Color32::WHITE),
                        )
                        .fill(Color32::from_rgba_unmultiplied(35, 38, 50, 210))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30)))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(200.0, 34.0));

                        if ui.add(close_btn).clicked() {
                            audio.play_back();
                            *launcher_settings_open = false;
                        }
                    });
                });
            });

            let body_rect = Rect::from_min_max(
                Pos2::new(drawer_rect.min.x, drawer_rect.min.y + header_h),
                drawer_rect.max,
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("launcher_settings_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(14.0);
                        let compact = drawer_rect.width() < 1180.0;
                        let side_pad = if compact { 16.0 } else { 32.0 };
                        ui.horizontal(|ui| {
                            ui.add_space(side_pad);
                            let avail_w = (ui.available_width() - side_pad).max(300.0);
                            let col_w = ((avail_w - 20.0) / 2.0).max(260.0);

                            // LEFT COLUMN: Ekran, Yenileme Hızı (Hz) & Davranış
                            ui.allocate_ui_with_layout(
                                Vec2::new(col_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    Self::render_group_card(ui, Some("GÖRÜNTÜ VE YENİLEME HIZI (HZ)"), |ui| {
                                        // Row 0: Display Mode
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("Görüntüleme Modu:").color(Color32::WHITE).strong());
                                            ui.add_space(8.0);
                                            for (col_idx, mode) in ["Pencereli", "Tam Ekran"].iter().enumerate() {
                                                let is_focused = focus_idx == 0 && focus_col == col_idx;
                                                let is_sel = config.display_mode == *mode;
                                                let resp = Self::render_focus_button(
                                                    ui,
                                                    mode,
                                                    if is_sel { Color32::from_rgb(0, 120, 225) } else { Color32::from_rgb(38, 42, 54) },
                                                    is_focused,
                                                    is_sel,
                                                    Vec2::new(110.0, 30.0),
                                                    theme,
                                                );
                                                if resp.clicked() {
                                                    audio.play_confirm();
                                                    config.display_mode = mode.to_string();
                                                    let _ = config.save(base_dir);
                                                    Self::apply_window_display_mode(ui.ctx(), *mode == "Tam Ekran");
                                                    *status_msg = Some((format!("Görüntüleme modu '{}' olarak ayarlandı.", mode), false));
                                                }
                                            }
                                        });

                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(8.0);

                                        // Row 1: Monitor-Locked Refresh Rate (Hz)
                                        let detected_hz = hardware.refresh_rate_hz.max(60);
                                        let effective_hz = config.effective_refresh_hz(detected_hz);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("Arayüz Yenileme Hızı (Hz):").color(Color32::WHITE).strong());
                                            ui.label(
                                                egui::RichText::new(format!("Algılanan Monitör: {} Hz • Aktif: {} Hz", detected_hz, effective_hz))
                                                    .color(theme.ps_cyan)
                                                    .font(egui::FontId::proportional(11.5))
                                                    .strong(),
                                            );
                                        });
                                        ui.label(
                                            egui::RichText::new("Monitörünüzün desteklediği tazeleme hızları açıktır; üstü seçenekler kilitlidir. Hz yalnızca akıcılığı artırır, animasyon hızını bozmaz.")
                                                .color(theme.text_muted)
                                                .font(egui::FontId::proportional(10.5)),
                                        );
                                        ui.add_space(6.0);

                                        let hz_options = LauncherConfig::available_refresh_options(detected_hz);
                                        ui.horizontal_wrapped(|ui| {
                                            for (col_idx, (hz, unlocked)) in hz_options.iter().enumerate() {
                                                let is_focused = focus_idx == 1 && focus_col == col_idx;
                                                let is_sel = *unlocked && effective_hz == *hz;
                                                let label = if *unlocked {
                                                    format!("{} Hz", hz)
                                                } else {
                                                    format!("🔒 {} Hz", hz)
                                                };
                                                let fill = if !*unlocked {
                                                    Color32::from_rgb(26, 28, 36)
                                                } else if is_sel {
                                                    Color32::from_rgb(0, 125, 225)
                                                } else {
                                                    Color32::from_rgb(40, 44, 58)
                                                };
                                                let text_col = if *unlocked { Color32::WHITE } else { Color32::from_rgb(105, 112, 128) };
                                                let stroke = if is_focused {
                                                    Stroke::new(2.5, Color32::from_rgb(0, 245, 255))
                                                } else if is_sel {
                                                    Stroke::new(1.5, theme.ps_cyan)
                                                } else {
                                                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, if *unlocked { 30 } else { 10 }))
                                                };
                                                let btn = egui::Button::new(
                                                    egui::RichText::new(if is_focused { format!("▶ {}", label) } else { label })
                                                        .color(text_col)
                                                        .font(egui::FontId::proportional(12.0)),
                                                )
                                                .fill(fill)
                                                .stroke(stroke)
                                                .corner_radius(CornerRadius::same(5))
                                                .min_size(Vec2::new(76.0, 30.0));

                                                let resp = ui.add(btn);
                                                if resp.clicked() {
                                                    if *unlocked {
                                                        audio.play_confirm();
                                                        config.target_refresh_hz = *hz;
                                                        let _ = config.save(base_dir);
                                                        *status_msg = Some((format!("Arayüz yenileme hızı {} Hz olarak ayarlandı.", hz), false));
                                                    } else {
                                                        audio.play_back();
                                                        *status_msg = Some((
                                                            format!("{} Hz kilitli: Algılanan ekranınız en fazla {} Hz destekliyor.", hz, detected_hz),
                                                            true,
                                                        ));
                                                    }
                                                }
                                            }
                                        });
                                    });

                                    Self::render_group_card(ui, Some("AÇILIŞ, ÇIKIŞ VE RAF DAVRANIŞI"), |ui| {
                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "Açılış Animasyonu (PS4 Giriş)",
                                            "Başlangıçta SCREAMANGEL logosu ve lisans ekranını gösterir. Kapatıldığında doğrudan ana ekrana girer.",
                                            &mut config.startup_intro_enabled,
                                            focus_idx == 2,
                                        ) {
                                            audio.play_confirm();
                                            let _ = config.save(base_dir);
                                            *status_msg = Some((
                                                format!(
                                                    "Açılış animasyonu {}.",
                                                    if config.startup_intro_enabled { "AÇIK" } else { "KAPALI (Doğrudan Ana Ekran)" }
                                                ),
                                                false,
                                            ));
                                        }

                                        ui.add_space(4.0);
                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "ESC / ○ / B ile direkt kapat",
                                            "Kapalıyken ana ekranda çıkış tuşuna basınca onay menüsü açılır.",
                                            &mut config.direct_exit_enabled,
                                            focus_idx == 3,
                                        ) {
                                            audio.play_confirm();
                                            let _ = config.save(base_dir);
                                            *status_msg = Some((
                                                format!(
                                                    "Doğrudan çıkış {}.",
                                                    if config.direct_exit_enabled { "AÇIK" } else { "KAPALI (Onay Sorulacak)" }
                                                ),
                                                false,
                                            ));
                                        }

                                        ui.add_space(8.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("Oyun Sıralama Modu:").color(Color32::WHITE).strong());
                                            ui.add_space(8.0);
                                            let sort_focused = focus_idx == 4;
                                            let sort_btn = Self::render_focus_button(
                                                ui,
                                                &format!("🔀 {}", config.game_sort_mode.label()),
                                                Color32::from_rgb(28, 48, 84),
                                                sort_focused,
                                                false,
                                                Vec2::new(220.0, 30.0),
                                                theme,
                                            );
                                            if sort_btn.clicked() {
                                                audio.play_confirm();
                                                *cycle_sort = true;
                                            }
                                        });
                                    });
                                },
                            );

                            ui.add_space(18.0);

                            // RIGHT COLUMN: Ses, Kontrolcü İkonları & Donanım
                            ui.allocate_ui_with_layout(
                                Vec2::new(col_w, ui.available_height()),
                                egui::Layout::top_down(egui::Align::Min),
                                |ui| {
                                    Self::render_group_card(ui, Some("SES VE MÜZİK AYARLARI"), |ui| {
                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "Ses Efektleri (SFX)",
                                            "Tıklama ve geçiş seslerini açar/kapatır.",
                                            &mut config.sound_effects_enabled,
                                            focus_idx == 5,
                                        ) {
                                            audio.sfx_enabled = config.sound_effects_enabled;
                                            let _ = config.save(base_dir);
                                        }

                                        let sfx_pct = format!("%{:.0}", config.sfx_volume * 100.0);
                                        if Self::render_focus_slider_row(
                                            ui,
                                            "SFX Ses Seviyesi",
                                            "Menü ses efektleri şiddeti (◄ / ►)",
                                            &sfx_pct,
                                            egui::Slider::new(&mut config.sfx_volume, 0.0..=1.0).show_value(false),
                                            focus_idx == 6,
                                        ) {
                                            audio.set_sfx_volume(config.sfx_volume);
                                            let _ = config.save(base_dir);
                                        }

                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "Arka Plan Müziği (BGM)",
                                            "Sakin PS4 menü müziğini ve oyun temalarını açar/kapatır.",
                                            &mut config.music_enabled,
                                            focus_idx == 7,
                                        ) {
                                            audio.set_music_enabled(config.music_enabled);
                                            let _ = config.save(base_dir);
                                        }

                                        let mus_pct = format!("%{:.0}", config.music_volume * 100.0);
                                        if Self::render_focus_slider_row(
                                            ui,
                                            "Müzik Ses Seviyesi",
                                            "Arka plan müziği seviyesi (◄ / ►)",
                                            &mus_pct,
                                            egui::Slider::new(&mut config.music_volume, 0.0..=1.0).show_value(false),
                                            focus_idx == 8,
                                        ) {
                                            audio.set_music_volume(config.music_volume);
                                            let _ = config.save(base_dir);
                                        }
                                    });

                                    Self::render_group_card(ui, Some("KONTROLCÜ İKONLARI VE DONANIM"), |ui| {
                                        let modes = [
                                            (crate::gamepad::ControllerPromptMode::Auto, "Otomatik"),
                                            (crate::gamepad::ControllerPromptMode::PlayStation, "PlayStation (✕ ○)"),
                                            (crate::gamepad::ControllerPromptMode::Xbox, "Xbox (A B)"),
                                            (crate::gamepad::ControllerPromptMode::Keyboard, "Klavye (Enter/Esc)"),
                                        ];
                                        ui.label(egui::RichText::new("Arayüz Tuş İkonları:").color(Color32::WHITE).strong());
                                        ui.add_space(4.0);
                                        ui.horizontal_wrapped(|ui| {
                                            for (col_idx, (mode_val, label)) in modes.iter().enumerate() {
                                                let is_focused = focus_idx == 9 && focus_col == col_idx;
                                                let is_sel = config.controller_prompt_mode == *mode_val;
                                                let resp = Self::render_focus_button(
                                                    ui,
                                                    label,
                                                    if is_sel { Color32::from_rgb(0, 120, 225) } else { Color32::from_rgb(38, 42, 54) },
                                                    is_focused,
                                                    is_sel,
                                                    Vec2::new(122.0, 28.0),
                                                    theme,
                                                );
                                                if resp.clicked() {
                                                    audio.play_confirm();
                                                    config.controller_prompt_mode = *mode_val;
                                                    gamepad.prompt_mode = *mode_val;
                                                    let _ = config.save(base_dir);
                                                    *status_msg = Some((format!("Kontrolcü ikonları '{}' olarak ayarlandı.", label), false));
                                                }
                                            }
                                        });

                                        ui.add_space(10.0);
                                        ui.separator();
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "🖥️ {} ({} MB VRAM)  •  🧠 {} ({}T)  •  💾 {} MB RAM  •  📺 {} Hz",
                                                hardware.gpu_name,
                                                hardware.vram_mb,
                                                hardware.cpu_name,
                                                hardware.cpu_threads,
                                                hardware.ram_mb,
                                                hardware.refresh_rate_hz
                                            ))
                                            .color(theme.text_muted)
                                            .font(egui::FontId::proportional(11.0)),
                                        );

                                        if let Some((msg, is_err)) = status_msg {
                                            ui.add_space(8.0);
                                            let col = if *is_err { Color32::from_rgb(255, 95, 95) } else { Color32::from_rgb(95, 245, 165) };
                                            ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col).font(egui::FontId::proportional(11.5)));
                                        }
                                    });

                                    Self::render_group_card(ui, Some("🎨 ARKA PLAN VE TEMA ÖZELLEŞTİRME"), |ui| {
                                        ui.label(
                                            egui::RichText::new("Arka plan rengini seçin, dalga/PS sembol efektlerini yönetin veya önizlemeli kendi görselinizi yükleyin:")
                                                .color(theme.text_muted)
                                                .font(egui::FontId::proportional(10.8)),
                                        );
                                        ui.add_space(6.0);

                                        // Row 10: Built-in color presets + custom RGB
                                        ui.horizontal_wrapped(|ui| {
                                            for (col_idx, &(id, label, base_rgb, _accent)) in crate::config::BackgroundThemeConfig::PRESETS.iter().enumerate() {
                                                let is_focused = focus_idx == 10 && focus_col == col_idx;
                                                let is_sel = config.background_theme.color_preset == id;
                                                let swatch = Color32::from_rgb(base_rgb[0], base_rgb[1], base_rgb[2]);
                                                let resp = Self::render_focus_button(
                                                    ui,
                                                    label,
                                                    if is_sel { Color32::from_rgb(0, 120, 225) } else { swatch },
                                                    is_focused,
                                                    is_sel,
                                                    Vec2::new(118.0, 28.0),
                                                    theme,
                                                );
                                                if resp.clicked() {
                                                    audio.play_confirm();
                                                    config.background_theme.color_preset = id.to_string();
                                                    let _ = config.save(base_dir);
                                                    *status_msg = Some((format!("Arka plan teması '{}' olarak ayarlandı.", label), false));
                                                }
                                            }
                                            let is_custom = config.background_theme.color_preset == "custom_rgb";
                                            let custom_focused = focus_idx == 10 && focus_col == crate::config::BackgroundThemeConfig::PRESETS.len();
                                            let custom_btn = Self::render_focus_button(
                                                ui,
                                                "Özel RGB",
                                                if is_custom { Color32::from_rgb(0, 120, 225) } else { Color32::from_rgb(38, 42, 54) },
                                                custom_focused,
                                                is_custom,
                                                Vec2::new(88.0, 28.0),
                                                theme,
                                            );
                                            if custom_btn.clicked() {
                                                audio.play_confirm();
                                                config.background_theme.color_preset = "custom_rgb".to_string();
                                                let _ = config.save(base_dir);
                                            }
                                        });

                                        ui.add_space(6.0);
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(egui::RichText::new("Arka Plan Rengi:").color(Color32::WHITE).font(egui::FontId::proportional(11.5)));
                                            if ui.color_edit_button_srgb(&mut config.background_theme.custom_bg_rgb).changed() {
                                                config.background_theme.color_preset = "custom_rgb".to_string();
                                                let _ = config.save(base_dir);
                                            }
                                            ui.add_space(10.0);
                                            ui.label(egui::RichText::new("Dalga Rengi:").color(Color32::WHITE).font(egui::FontId::proportional(11.5)));
                                            if ui.color_edit_button_srgb(&mut config.background_theme.custom_wave_rgb).changed() {
                                                config.background_theme.color_preset = "custom_rgb".to_string();
                                                let _ = config.save(base_dir);
                                            }
                                        });

                                        ui.add_space(6.0);
                                        // Row 11: Normal Waves toggle
                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "Dalga Efektleri (Normal Arka Plan)",
                                            "Ana sistem ekranındaki akıcı şerit dalga animasyonunu açar/kapatır.",
                                            &mut config.background_theme.normal_waves_enabled,
                                            focus_idx == 11,
                                        ) {
                                            audio.play_confirm();
                                            let _ = config.save(base_dir);
                                        }
                                        // Row 12: Normal PS symbols toggle
                                        if Self::render_focus_toggle_row(
                                            ui,
                                            "PS Logo / Sembol Efektleri (✕ ○ △ □)",
                                            "Süzülen PlayStation sembolleri ve parıltı efektlerini açar/kapatır.",
                                            &mut config.background_theme.normal_ps_symbols_enabled,
                                            focus_idx == 12,
                                        ) {
                                            audio.play_confirm();
                                            let _ = config.save(base_dir);
                                        }

                                        ui.add_space(8.0);
                                        // Row 13: Upload Custom Image (opens live preview popup) / Theme Preview Studio / Clear
                                        ui.horizontal_wrapped(|ui| {
                                            let pick_focused = focus_idx == 13 && focus_col == 0;
                                            let pick_resp = Self::render_focus_button(
                                                ui,
                                                "🖼️ Kendi Görselini Yükle (Önizlemeli)...",
                                                Color32::from_rgb(0, 120, 215),
                                                pick_focused,
                                                false,
                                                Vec2::new(240.0, 32.0),
                                                theme,
                                            );
                                            if pick_resp.clicked() {
                                                audio.play_confirm();
                                                *out_pick_custom_bg = true;
                                            }

                                            let studio_focused = focus_idx == 13 && focus_col == 1;
                                            let studio_resp = Self::render_focus_button(
                                                ui,
                                                "🎨 Önizleme & Gereksinimler Teması",
                                                Color32::from_rgb(32, 48, 82),
                                                studio_focused,
                                                false,
                                                Vec2::new(220.0, 32.0),
                                                theme,
                                            );
                                            if studio_resp.clicked() {
                                                audio.play_confirm();
                                                *out_open_bg_studio = true;
                                            }

                                            if !config.background_theme.custom_image_path.trim().is_empty() {
                                                let clr_focused = focus_idx == 13 && focus_col == 2;
                                                let clr_resp = Self::render_focus_button(
                                                    ui,
                                                    "🗑️ Görseli Kaldır",
                                                    Color32::from_rgb(120, 34, 42),
                                                    clr_focused,
                                                    false,
                                                    Vec2::new(130.0, 32.0),
                                                    theme,
                                                );
                                                if clr_resp.clicked() {
                                                    audio.play_back();
                                                    *out_clear_custom_bg = true;
                                                }
                                            }
                                        });
                                    });

                                    Self::render_group_card(ui, Some("💾 KAYIT (SAVE) VE SHADER YEDEKLEME (ZIP)"), |ui| {
                                        ui.label(
                                            egui::RichText::new("Tüm emülatörlerin (PCSX2, PPSSPP, RPCS3, GoW III) save dosyalarını, shader önbelleklerini ve kupaları tek ZIP arşiviyle yedekleyin veya geri yükleyin:")
                                                .color(theme.text_muted)
                                                .font(egui::FontId::proportional(10.8)),
                                        );
                                        ui.add_space(8.0);
                                        if backup_task_active {
                                            ui.horizontal(|ui| {
                                                ui.spinner();
                                                ui.label(
                                                    egui::RichText::new(backup_task_name)
                                                        .color(theme.ps_cyan)
                                                        .font(egui::FontId::proportional(12.0))
                                                        .strong(),
                                                );
                                            });
                                        } else {
                                            ui.horizontal_wrapped(|ui| {
                                                let exp_btn = Self::render_focus_button(
                                                    ui,
                                                    "📤 Tüm Save & Shader'ları Yedekle (.zip)...",
                                                    Color32::from_rgb(18, 128, 88),
                                                    focus_idx == 14 && focus_col == 0,
                                                    false,
                                                    Vec2::new(265.0, 32.0),
                                                    theme,
                                                );
                                                if exp_btn.clicked() {
                                                    audio.play_confirm();
                                                    *out_backup_export = true;
                                                }

                                                let imp_btn = Self::render_focus_button(
                                                    ui,
                                                    "📥 Yedekten Geri Yükle (.zip)...",
                                                    Color32::from_rgb(0, 112, 205),
                                                    focus_idx == 14 && focus_col == 1,
                                                    false,
                                                    Vec2::new(210.0, 32.0),
                                                    theme,
                                                );
                                                if imp_btn.clicked() {
                                                    audio.play_confirm();
                                                    *out_backup_import = true;
                                                }
                                            });
                                        }
                                    });

                                    Self::render_group_card(ui, Some("🔄 FABRİKA AYARLARINA SIFIRLAMA"), |ui| {
                                        ui.label(
                                            egui::RichText::new("Tüm ayarları, profili, temayı, bağlı oyun yollarını ve kupaları silerek launcher'ı ilk kurulum ekranına döndürür (Oyun ISO/dosyalarınız diskten silinmez).")
                                                .color(theme.text_muted)
                                                .font(egui::FontId::proportional(10.8)),
                                        );
                                        ui.add_space(8.0);
                                        let reset_btn = Self::render_focus_button(
                                            ui,
                                            "🔄 Fabrika Ayarlarına Sıfırla...",
                                            Color32::from_rgb(148, 34, 44),
                                            focus_idx == 15,
                                            false,
                                            Vec2::new(245.0, 34.0),
                                            theme,
                                        );
                                        if reset_btn.clicked() {
                                            audio.play_back();
                                            *out_request_factory_reset = true;
                                        }
                                    });
                                },
                            );
                        });
                        ui.add_space(24.0);
                    });
            });
        });
    }

    /// Interactive 16:9 Screen-Region Crop / Pan / Zoom Pop-up Modal shown before Background Preview Studio
    /// when a user picks a custom wallpaper, allowing oversized or differently aspected images to be framed cleanly.
    pub fn render_image_crop_modal(
        ctx: &egui::Context,
        modal: &mut ImageCropModalState,
        textures: &TextureStore,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_action: &mut ImageCropModalAction,
    ) {
        if !modal.open {
            return;
        }

        let screen_rect = ctx.content_rect();
        let win_w = 760.0_f32.min((screen_rect.width() - 32.0).max(460.0));
        let win_h = 640.0_f32.min((screen_rect.height() - 32.0).max(380.0));

        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(14, 18, 28))
            .stroke(Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 145)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16));

        egui::Window::new("##custom_bg_crop_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("✂️ ARKA PLAN GÖRSEL BÖLGESİ SEÇİMİ")
                            .font(egui::FontId::new(17.0, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let file_lbl = modal
                            .image_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Özel Görsel");
                        ui.label(
                            egui::RichText::new(file_lbl)
                                .color(Color32::from_rgb(165, 225, 255))
                                .font(egui::FontId::proportional(11.0)),
                        );
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Launcher ekranında (16:9) görünecek kısmı seçin: Fare ile sürükleyin / kaydırın ya da ok tuşları / D-Pad ile yakınlaştırıp konumlandırın.",
                    )
                    .color(theme.ps_cyan)
                    .font(egui::FontId::proportional(11.0)),
                );
                ui.add_space(8.0);

                // Visual Crop Box showing the full uploaded image (contain) + darkened outer area + glowing 16:9 viewport frame
                let box_w = ui.available_width().max(320.0);
                let box_h = (box_w * 0.44).clamp(185.0, 295.0);
                let (box_rect, box_resp) = ui.allocate_exact_size(Vec2::new(box_w, box_h), egui::Sense::click_and_drag());
                let painter = ui.painter_at(box_rect);
                painter.rect_filled(box_rect, CornerRadius::same(8), Color32::from_rgb(8, 11, 18));

                let tex_opt = textures.get("custom_user_bg_preview").or_else(|| textures.get("custom_user_bg"));
                if let Some(tex) = tex_opt {
                    let tsize = tex.size_vec2();
                    let pad = 8.0_f32;
                    let inner_w = (box_rect.width() - pad * 2.0).max(40.0);
                    let inner_h = (box_rect.height() - pad * 2.0).max(40.0);
                    let tex_aspect = if tsize.y > 0.0 { tsize.x / tsize.y } else { 16.0 / 9.0 };
                    let box_aspect = inner_w / inner_h;

                    let (draw_w, draw_h) = if tex_aspect > box_aspect {
                        (inner_w, inner_w / tex_aspect)
                    } else {
                        (inner_h * tex_aspect, inner_h)
                    };
                    let img_rect = Rect::from_center_size(box_rect.center(), Vec2::new(draw_w, draw_h));

                    // Handle mouse drag panning + scroll zoom inside image frame
                    if box_resp.dragged() {
                        let d = box_resp.drag_delta();
                        if draw_w > 1.0 && draw_h > 1.0 {
                            let speed = 2.0 / modal.crop_zoom.max(1.0);
                            modal.crop_offset_x = (modal.crop_offset_x - (d.x / draw_w) * speed).clamp(-1.0, 1.0);
                            modal.crop_offset_y = (modal.crop_offset_y - (d.y / draw_h) * speed).clamp(-1.0, 1.0);
                        }
                    }
                    if box_resp.hovered() {
                        let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
                        if scroll_y.abs() > 0.5 {
                            modal.crop_zoom = (modal.crop_zoom + scroll_y * 0.0025).clamp(1.0, 3.0);
                        }
                    }

                    // Draw full uncropped reference texture
                    let mut full_mesh = egui::Mesh::with_texture(tex.id());
                    full_mesh.add_rect_with_uv(
                        img_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                    painter.add(egui::Shape::mesh(full_mesh));

                    // Compute the exact 16:9 launcher viewport UV & project back onto img_rect
                    let uv = Self::compute_cover_crop_uv(
                        tsize,
                        Vec2::new(16.0, 9.0),
                        modal.crop_zoom,
                        modal.crop_offset_x,
                        modal.crop_offset_y,
                    );
                    let crop_min = Pos2::new(
                        img_rect.min.x + uv.min.x * img_rect.width(),
                        img_rect.min.y + uv.min.y * img_rect.height(),
                    );
                    let crop_max = Pos2::new(
                        img_rect.min.x + uv.max.x * img_rect.width(),
                        img_rect.min.y + uv.max.y * img_rect.height(),
                    );
                    let crop_rect = Rect::from_min_max(crop_min, crop_max);

                    // Dim regions outside the 16:9 selected region
                    let dim_col = Color32::from_rgba_unmultiplied(4, 8, 16, 172);
                    if crop_rect.min.y > img_rect.min.y {
                        painter.rect_filled(
                            Rect::from_min_max(img_rect.min, Pos2::new(img_rect.max.x, crop_rect.min.y)),
                            CornerRadius::ZERO,
                            dim_col,
                        );
                    }
                    if crop_rect.max.y < img_rect.max.y {
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(img_rect.min.x, crop_rect.max.y), img_rect.max),
                            CornerRadius::ZERO,
                            dim_col,
                        );
                    }
                    if crop_rect.min.x > img_rect.min.x {
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(img_rect.min.x, crop_rect.min.y), Pos2::new(crop_rect.min.x, crop_rect.max.y)),
                            CornerRadius::ZERO,
                            dim_col,
                        );
                    }
                    if crop_rect.max.x < img_rect.max.x {
                        painter.rect_filled(
                            Rect::from_min_max(Pos2::new(crop_rect.max.x, crop_rect.min.y), Pos2::new(img_rect.max.x, crop_rect.max.y)),
                            CornerRadius::ZERO,
                            dim_col,
                        );
                    }

                    // Subtle rule-of-thirds guides inside active region
                    let guide_col = Color32::from_rgba_unmultiplied(0, 225, 255, 65);
                    for f in [1.0 / 3.0, 2.0 / 3.0] {
                        let gx = crop_rect.min.x + crop_rect.width() * f;
                        let gy = crop_rect.min.y + crop_rect.height() * f;
                        painter.line_segment(
                            [Pos2::new(gx, crop_rect.min.y), Pos2::new(gx, crop_rect.max.y)],
                            Stroke::new(1.0, guide_col),
                        );
                        painter.line_segment(
                            [Pos2::new(crop_rect.min.x, gy), Pos2::new(crop_rect.max.x, gy)],
                            Stroke::new(1.0, guide_col),
                        );
                    }

                    // Active 16:9 selection border
                    painter.rect_stroke(
                        crop_rect,
                        CornerRadius::same(2),
                        Stroke::new(2.2, Color32::from_rgb(0, 240, 255)),
                        StrokeKind::Inside,
                    );
                    let badge_r = Rect::from_min_size(
                        Pos2::new(crop_rect.min.x + 6.0, crop_rect.min.y + 6.0),
                        Vec2::new(145.0, 18.0),
                    );
                    painter.rect_filled(badge_r, CornerRadius::same(3), Color32::from_rgba_unmultiplied(0, 110, 185, 210));
                    painter.text(
                        badge_r.center(),
                        egui::Align2::CENTER_CENTER,
                        format!("16:9 GÖRÜNÜM ({:.2}x)", modal.crop_zoom),
                        egui::FontId::proportional(10.0),
                        Color32::WHITE,
                    );
                } else {
                    painter.text(
                        box_rect.center(),
                        egui::Align2::CENTER_CENTER,
                        "Görsel önizlemesi yükleniyor...",
                        egui::FontId::proportional(14.0),
                        theme.text_muted,
                    );
                }
                painter.rect_stroke(
                    box_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
                    StrokeKind::Inside,
                );

                ui.add_space(8.0);

                // Keyboard & Gamepad friendly Sliders (rows 0..=2)
                Self::render_group_card(ui, Some("KONUM VE YAKINLAŞTIRMA AYARLARI (◀ / ▶ İLE DEĞİŞTİR)"), |ui| {
                    let zoom_lbl = format!("{:.2}x", modal.crop_zoom);
                    Self::render_focus_slider_row(
                        ui,
                        "🔍 Yakınlaştırma (Zoom)",
                        "Görselin belirli bir kısmına odaklanmak için büyütme oranı.",
                        &zoom_lbl,
                        egui::Slider::new(&mut modal.crop_zoom, 1.0..=3.0).show_value(false),
                        modal.focus_idx == 0,
                    );

                    let x_lbl = format!("{:+.0}%", modal.crop_offset_x * 100.0);
                    Self::render_focus_slider_row(
                        ui,
                        "↔ Yatay Konum (Sol / Sağ)",
                        "Geniş görsellerde veya yakınlaştırmada yatay kadrajı kaydırır.",
                        &x_lbl,
                        egui::Slider::new(&mut modal.crop_offset_x, -1.0..=1.0).show_value(false),
                        modal.focus_idx == 1,
                    );

                    let y_lbl = format!("{:+.0}%", modal.crop_offset_y * 100.0);
                    Self::render_focus_slider_row(
                        ui,
                        "↕ Dikey Konum (Yukarı / Aşağı)",
                        "Dikey görsellerde veya yakınlaştırmada dikey kadrajı kaydırır.",
                        &y_lbl,
                        egui::Slider::new(&mut modal.crop_offset_y, -1.0..=1.0).show_value(false),
                        modal.focus_idx == 2,
                    );
                });

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "▲/▼: Satır Seç   •   ◀/▶: Ayarla / Seç   •   {}: {}   •   {}: İptal",
                        glyphs.confirm_icon, glyphs.confirm_label, glyphs.cancel_icon
                    ))
                    .color(theme.text_muted)
                    .font(egui::FontId::proportional(10.8)),
                );

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Row 3: Action buttons (0 = Confirm & Open Preview, 1 = Center/Reset, 2 = Cancel)
                ui.horizontal(|ui| {
                    let reset_resp = Self::render_focus_button(
                        ui,
                        "⟳ Ortala / Sıfırla",
                        Color32::from_rgb(44, 48, 60),
                        modal.focus_idx == 3 && modal.focus_col == 1,
                        false,
                        Vec2::new(150.0, 32.0),
                        theme,
                    );
                    if reset_resp.clicked() {
                        audio.play_nav();
                        modal.crop_zoom = 1.0;
                        modal.crop_offset_x = 0.0;
                        modal.crop_offset_y = 0.0;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let confirm_resp = Self::render_focus_button(
                            ui,
                            "✓ Alanı Onayla ve Önizlemeye Geç",
                            Color32::from_rgb(16, 155, 115),
                            modal.focus_idx == 3 && modal.focus_col == 0,
                            true,
                            Vec2::new(245.0, 32.0),
                            theme,
                        );
                        if confirm_resp.clicked() {
                            audio.play_confirm();
                            *out_action = ImageCropModalAction::ConfirmAndOpenPreview;
                        }

                        ui.add_space(8.0);
                        let cancel_resp = Self::render_focus_button(
                            ui,
                            "İptal",
                            Color32::from_rgb(42, 46, 58),
                            modal.focus_idx == 3 && modal.focus_col == 2,
                            false,
                            Vec2::new(90.0, 32.0),
                            theme,
                        );
                        if cancel_resp.clicked() {
                            audio.play_back();
                            *out_action = ImageCropModalAction::Cancel;
                        }
                    });
                });
            });

        ctx.request_repaint();
    }

    /// Pre-apply square (1:1) region selector + live circular avatar preview modal
    /// so non-square profile pictures are never stretched or distorted.
    pub fn render_avatar_crop_modal(
        ctx: &egui::Context,
        modal: &mut AvatarCropModalState,
        textures: &TextureStore,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_action: &mut AvatarCropModalAction,
    ) {
        if !modal.open {
            return;
        }

        let screen_rect = ctx.content_rect();
        let win_w = 780.0_f32.min((screen_rect.width() - 32.0).max(480.0));
        let win_h = 650.0_f32.min((screen_rect.height() - 32.0).max(400.0));

        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(14, 18, 28))
            .stroke(Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 145)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16));

        // Dim & block clicks on underlying windows (including OOBE Initial Setup Wizard in Order::Tooltip)
        egui::Area::new(egui::Id::new("gow_avatar_crop_scrim"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                let (_, _) = ui.allocate_exact_size(screen_rect.size(), egui::Sense::click());
                ui.painter().rect_filled(
                    screen_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(2, 6, 14, 155),
                );
            });

        egui::Window::new("##avatar_crop_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Debug)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("✂️ PROFİL FOTOĞRAFI BÖLGESİ SEÇİMİ")
                            .font(egui::FontId::new(17.0, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let file_lbl = modal
                            .image_path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Profil Resmi");
                        ui.label(
                            egui::RichText::new(file_lbl)
                                .color(Color32::from_rgb(165, 225, 255))
                                .font(egui::FontId::proportional(11.0)),
                        );
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Resim oranları bozulmadan korunur: Kare (1:1) alanı sürükleyip yakınlaştırarak yuvarlak profil ikonunuza gelecek bölümü seçin.",
                    )
                    .color(theme.ps_cyan)
                    .font(egui::FontId::proportional(11.0)),
                );
                ui.add_space(8.0);

                let tex_opt = textures
                    .get("custom_avatar_preview")
                    .or_else(|| textures.get("kratos_avatar"));
                let mut computed_uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));

                let preview_col_w = 166.0_f32;
                let total_w = ui.available_width().max(420.0);
                let box_w = (total_w - preview_col_w - 12.0).max(240.0);
                let box_h = 264.0_f32.min((win_h * 0.42).max(190.0));

                ui.horizontal(|ui| {
                    // Left: Full un-stretched original photo + 1:1 square crop box + inscribed circle guide
                    let (box_rect, box_resp) =
                        ui.allocate_exact_size(Vec2::new(box_w, box_h), egui::Sense::click_and_drag());
                    let painter = ui.painter_at(box_rect);
                    painter.rect_filled(box_rect, CornerRadius::same(8), Color32::from_rgb(8, 11, 18));

                    if let Some(tex) = tex_opt {
                        let tsize = tex.size_vec2();
                        let pad = 8.0_f32;
                        let inner_w = (box_rect.width() - pad * 2.0).max(40.0);
                        let inner_h = (box_rect.height() - pad * 2.0).max(40.0);
                        let tex_aspect = if tsize.y > 0.0 { tsize.x / tsize.y } else { 1.0 };
                        let box_aspect = inner_w / inner_h;

                        let (draw_w, draw_h) = if tex_aspect > box_aspect {
                            (inner_w, inner_w / tex_aspect)
                        } else {
                            (inner_h * tex_aspect, inner_h)
                        };
                        let img_rect = Rect::from_center_size(box_rect.center(), Vec2::new(draw_w, draw_h));

                        if box_resp.dragged() {
                            let d = box_resp.drag_delta();
                            if draw_w > 1.0 && draw_h > 1.0 {
                                let speed = 2.0 / modal.crop_zoom.max(1.0);
                                modal.crop_offset_x =
                                    (modal.crop_offset_x - (d.x / draw_w) * speed).clamp(-1.0, 1.0);
                                modal.crop_offset_y =
                                    (modal.crop_offset_y - (d.y / draw_h) * speed).clamp(-1.0, 1.0);
                            }
                        }
                        if box_resp.hovered() {
                            let scroll_y = ctx.input(|i| i.smooth_scroll_delta.y);
                            if scroll_y.abs() > 0.5 {
                                modal.crop_zoom =
                                    (modal.crop_zoom + scroll_y * 0.0025).clamp(1.0, 4.0);
                            }
                        }

                        let mut full_mesh = egui::Mesh::with_texture(tex.id());
                        full_mesh.add_rect_with_uv(
                            img_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        painter.add(egui::Shape::mesh(full_mesh));

                        let uv = Self::compute_cover_crop_uv(
                            tsize,
                            Vec2::new(1.0, 1.0),
                            modal.crop_zoom,
                            modal.crop_offset_x,
                            modal.crop_offset_y,
                        );
                        computed_uv = uv;

                        let crop_min = Pos2::new(
                            img_rect.min.x + uv.min.x * img_rect.width(),
                            img_rect.min.y + uv.min.y * img_rect.height(),
                        );
                        let crop_max = Pos2::new(
                            img_rect.min.x + uv.max.x * img_rect.width(),
                            img_rect.min.y + uv.max.y * img_rect.height(),
                        );
                        let crop_rect = Rect::from_min_max(crop_min, crop_max);

                        let dim_col = Color32::from_rgba_unmultiplied(4, 8, 16, 178);
                        if crop_rect.min.y > img_rect.min.y {
                            painter.rect_filled(
                                Rect::from_min_max(img_rect.min, Pos2::new(img_rect.max.x, crop_rect.min.y)),
                                CornerRadius::ZERO,
                                dim_col,
                            );
                        }
                        if crop_rect.max.y < img_rect.max.y {
                            painter.rect_filled(
                                Rect::from_min_max(Pos2::new(img_rect.min.x, crop_rect.max.y), img_rect.max),
                                CornerRadius::ZERO,
                                dim_col,
                            );
                        }
                        if crop_rect.min.x > img_rect.min.x {
                            painter.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(img_rect.min.x, crop_rect.min.y),
                                    Pos2::new(crop_rect.min.x, crop_rect.max.y),
                                ),
                                CornerRadius::ZERO,
                                dim_col,
                            );
                        }
                        if crop_rect.max.x < img_rect.max.x {
                            painter.rect_filled(
                                Rect::from_min_max(
                                    Pos2::new(crop_rect.max.x, crop_rect.min.y),
                                    Pos2::new(img_rect.max.x, crop_rect.max.y),
                                ),
                                CornerRadius::ZERO,
                                dim_col,
                            );
                        }

                        // 1:1 Square selection frame + inscribed circular avatar guide
                        painter.rect_stroke(
                            crop_rect,
                            CornerRadius::same(2),
                            Stroke::new(1.8, Color32::from_rgb(0, 240, 255)),
                            StrokeKind::Inside,
                        );
                        let circle_r = (crop_rect.width().min(crop_rect.height()) * 0.5).max(4.0);
                        painter.circle_stroke(
                            crop_rect.center(),
                            circle_r,
                            Stroke::new(2.0, Color32::from_rgb(245, 200, 75)),
                        );

                        let badge_r = Rect::from_min_size(
                            Pos2::new(crop_rect.min.x + 6.0, crop_rect.min.y + 6.0),
                            Vec2::new(124.0, 18.0),
                        );
                        painter.rect_filled(
                            badge_r,
                            CornerRadius::same(3),
                            Color32::from_rgba_unmultiplied(0, 110, 185, 210),
                        );
                        painter.text(
                            badge_r.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("1:1 KARE ({:.2}x)", modal.crop_zoom),
                            egui::FontId::proportional(10.0),
                            Color32::WHITE,
                        );
                    } else {
                        painter.text(
                            box_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Profil görseli yükleniyor...",
                            egui::FontId::proportional(14.0),
                            theme.text_muted,
                        );
                    }
                    painter.rect_stroke(
                        box_rect,
                        CornerRadius::same(8),
                        Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)),
                        StrokeKind::Inside,
                    );

                    ui.add_space(10.0);

                    // Right: Live circular avatar preview
                    egui::Frame::new()
                        .fill(Color32::from_rgb(18, 24, 36))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 28)))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(preview_col_w - 20.0);
                            ui.set_min_height((box_h - 20.0).max(160.0));
                            ui.vertical_centered(|ui| {
                                ui.add_space(6.0);
                                ui.label(
                                    egui::RichText::new("YUVARLAK ÖNİZLEME")
                                        .font(egui::FontId::proportional(11.0))
                                        .strong()
                                        .color(theme.gold),
                                );
                                ui.add_space(12.0);

                                let circle_sz = 112.0_f32;
                                let (circ_rect, _) = ui.allocate_exact_size(
                                    Vec2::splat(circle_sz),
                                    egui::Sense::hover(),
                                );
                                let cp = ui.painter_at(circ_rect);
                                cp.circle_filled(
                                    circ_rect.center(),
                                    circle_sz * 0.5,
                                    Color32::from_rgb(10, 14, 22),
                                );
                                if let Some(tex) = tex_opt {
                                    ui.put(
                                        circ_rect,
                                        egui::Image::new(tex)
                                            .uv(computed_uv)
                                            .fit_to_exact_size(Vec2::splat(circle_sz))
                                            .corner_radius(CornerRadius::same(56)),
                                    );
                                }
                                cp.circle_stroke(
                                    circ_rect.center(),
                                    circle_sz * 0.5,
                                    Stroke::new(2.2, theme.gold),
                                );

                                ui.add_space(12.0);
                                ui.label(
                                    egui::RichText::new("512×512 Kare Kesim\nYuvarlak İkona Uyumlu")
                                        .font(egui::FontId::proportional(10.5))
                                        .color(theme.text_muted),
                                );
                            });
                        });
                });

                ui.add_space(8.0);

                Self::render_group_card(ui, Some("KONUM VE YAKINLAŞTIRMA AYARLARI (◀ / ▶ İLE DEĞİŞTİR)"), |ui| {
                    let zoom_lbl = format!("{:.2}x", modal.crop_zoom);
                    Self::render_focus_slider_row(
                        ui,
                        "🔍 Yakınlaştırma (Zoom)",
                        "Yüz veya istediğiniz odak noktasını kare içine yakınlaştırın.",
                        &zoom_lbl,
                        egui::Slider::new(&mut modal.crop_zoom, 1.0..=4.0).show_value(false),
                        modal.focus_idx == 0,
                    );

                    let x_lbl = format!("{:+.0}%", modal.crop_offset_x * 100.0);
                    Self::render_focus_slider_row(
                        ui,
                        "↔ Yatay Konum (Sol / Sağ)",
                        "Geniş fotoğraflarda veya yakınlaştırmada yatay kadrajı kaydırır.",
                        &x_lbl,
                        egui::Slider::new(&mut modal.crop_offset_x, -1.0..=1.0).show_value(false),
                        modal.focus_idx == 1,
                    );

                    let y_lbl = format!("{:+.0}%", modal.crop_offset_y * 100.0);
                    Self::render_focus_slider_row(
                        ui,
                        "↕ Dikey Konum (Yukarı / Aşağı)",
                        "Dikey fotoğraflarda veya yakınlaştırmada dikey kadrajı kaydırır.",
                        &y_lbl,
                        egui::Slider::new(&mut modal.crop_offset_y, -1.0..=1.0).show_value(false),
                        modal.focus_idx == 2,
                    );
                });

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!(
                        "▲/▼: Satır Seç   •   ◀/▶: Ayarla / Seç   •   {}: {}   •   {}: İptal",
                        glyphs.confirm_icon, glyphs.confirm_label, glyphs.cancel_icon
                    ))
                    .color(theme.text_muted)
                    .font(egui::FontId::proportional(10.8)),
                );

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Row 3: Action buttons (0 = Confirm & Apply, 1 = Center/Reset, 2 = Cancel)
                ui.horizontal(|ui| {
                    let reset_resp = Self::render_focus_button(
                        ui,
                        "⟳ Ortala / Sıfırla",
                        Color32::from_rgb(44, 48, 60),
                        modal.focus_idx == 3 && modal.focus_col == 1,
                        false,
                        Vec2::new(150.0, 32.0),
                        theme,
                    );
                    if reset_resp.clicked() {
                        audio.play_nav();
                        modal.crop_zoom = 1.0;
                        modal.crop_offset_x = 0.0;
                        modal.crop_offset_y = 0.0;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let confirm_resp = Self::render_focus_button(
                            ui,
                            "✓ Bölgeyi Onayla ve Uygula",
                            Color32::from_rgb(16, 155, 115),
                            modal.focus_idx == 3 && modal.focus_col == 0,
                            true,
                            Vec2::new(225.0, 32.0),
                            theme,
                        );
                        if confirm_resp.clicked() {
                            audio.play_confirm();
                            *out_action = AvatarCropModalAction::ConfirmAndApply;
                        }

                        ui.add_space(8.0);
                        let cancel_resp = Self::render_focus_button(
                            ui,
                            "İptal",
                            Color32::from_rgb(42, 46, 58),
                            modal.focus_idx == 3 && modal.focus_col == 2,
                            false,
                            Vec2::new(90.0, 32.0),
                            theme,
                        );
                        if cancel_resp.clicked() {
                            audio.play_back();
                            *out_action = AvatarCropModalAction::Cancel;
                        }
                    });
                });
            });

        ctx.request_repaint();
    }

    /// Live-preview Pop-up Modal for customizing background image, colors, wave/PS-symbol toggles,
    /// and separate Discovery ("Gereksinimler") background preferences before saving.
    /// Supports full mouse, keyboard, and gamepad navigation across `focus_idx` 0..=8.
    pub fn render_background_theme_modal(
        ctx: &egui::Context,
        modal: &mut BackgroundThemeModalState,
        elapsed_sec: f32,
        textures: &TextureStore,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_action: &mut BackgroundThemeModalAction,
    ) {
        if !modal.open {
            return;
        }

        let screen_rect = ctx.content_rect();
        let win_w = 780.0_f32.min((screen_rect.width() - 32.0).max(460.0));
        let win_h = 685.0_f32.min((screen_rect.height() - 32.0).max(400.0));

        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(16, 20, 30))
            .stroke(Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 130)))
            .corner_radius(CornerRadius::same(12))
            .inner_margin(egui::Margin::same(16));

        egui::Window::new("##background_theme_preview_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([win_w, win_h])
            .frame(frame)
            .show(ctx, |ui| {
                // Row 0: Header Preview Mode Switcher (col 0 = Normal, col 1 = Discovery)
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("🎨 ARKA PLAN VE TEMA ÖNİZLEME STÜDYOSU")
                            .font(egui::FontId::new(16.5, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let disc_focused = modal.focus_idx == 0 && modal.focus_col == 1;
                        let tab_disc_btn = Self::render_focus_button(
                            ui,
                            "📦 Gereksinimler Önizlemesi",
                            if modal.preview_discovery { Color32::from_rgb(0, 135, 215) } else { Color32::from_rgb(32, 36, 48) },
                            disc_focused,
                            modal.preview_discovery,
                            Vec2::new(178.0, 26.0),
                            theme,
                        );
                        if tab_disc_btn.clicked() {
                            audio.play_nav();
                            modal.preview_discovery = true;
                            modal.focus_idx = 0;
                            modal.focus_col = 1;
                        }

                        let norm_focused = modal.focus_idx == 0 && modal.focus_col == 0;
                        let tab_norm_btn = Self::render_focus_button(
                            ui,
                            "🖥️ Normal Arka Plan",
                            if !modal.preview_discovery { Color32::from_rgb(0, 135, 215) } else { Color32::from_rgb(32, 36, 48) },
                            norm_focused,
                            !modal.preview_discovery,
                            Vec2::new(146.0, 26.0),
                            theme,
                        );
                        if tab_norm_btn.clicked() {
                            audio.play_nav();
                            modal.preview_discovery = false;
                            modal.focus_idx = 0;
                            modal.focus_col = 0;
                        }
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(if modal.preview_discovery {
                        "Önizleme: 'Gereksinimler' kartına gelindiğinde launcher arka planı böyle görünecek"
                    } else {
                        "Önizleme: Ana sistem kartlarında (Güncellemeler, BIOS, Launcher Ayarları) arka plan böyle görünecek"
                    })
                    .color(theme.ps_cyan)
                    .font(egui::FontId::proportional(11.0)),
                );
                ui.add_space(6.0);

                // LIVE ANIMATED 16:9 LAUNCHER PREVIEW BOX
                let preview_w = (ui.available_width()).max(320.0);
                let preview_h = (preview_w * 0.36).clamp(150.0, 232.0);
                let (preview_rect, _) = ui.allocate_exact_size(Vec2::new(preview_w, preview_h), egui::Sense::hover());
                let preview_key = if modal.has_unsaved_preview_tex {
                    "custom_user_bg_preview"
                } else {
                    "custom_user_bg"
                };

                {
                    let mut p_ui = ui.new_child(egui::UiBuilder::new().max_rect(preview_rect));
                    p_ui.set_clip_rect(preview_rect);
                    Self::render_themed_system_background(
                        &mut p_ui,
                        preview_rect,
                        elapsed_sec,
                        modal.preview_discovery,
                        1.0,
                        textures,
                        &modal.draft,
                        preview_key,
                    );

                    // Miniature PS4 Shelf Chrome inside Preview
                    let painter = p_ui.painter_at(preview_rect);
                    painter.rect_filled(
                        Rect::from_min_size(preview_rect.min, Vec2::new(preview_rect.width(), 22.0)),
                        CornerRadius::ZERO,
                        Color32::from_rgba_unmultiplied(10, 14, 24, 150),
                    );
                    painter.text(
                        Pos2::new(preview_rect.min.x + 12.0, preview_rect.min.y + 11.0),
                        egui::Align2::LEFT_CENTER,
                        "God of War Collection  •  Canlı Launcher Önizlemesi",
                        egui::FontId::proportional(10.5),
                        Color32::from_rgb(220, 232, 248),
                    );

                    let card_labels: &[&str] = if modal.preview_discovery {
                        &["AYARLAR", "GEREKSİNİMLER", "GOW 1", "GOW 2", "GOW 3"]
                    } else {
                        &["SİSTEM", "BİOS", "AYARLAR", "GEREKSİNİM", "GOW 1"]
                    };
                    let active_slot = if modal.preview_discovery { 1 } else { 2 };
                    let card_top = preview_rect.min.y + 34.0;
                    let mut cx = preview_rect.min.x + 24.0;
                    for (idx, lbl) in card_labels.iter().enumerate() {
                        let is_act = idx == active_slot;
                        let cw = if is_act { 68.0 } else { 54.0 };
                        let ch = if is_act { 68.0 } else { 54.0 };
                        let crect = Rect::from_min_size(Pos2::new(cx, card_top), Vec2::new(cw, ch));
                        painter.rect_filled(
                            crect,
                            CornerRadius::same(7),
                            if is_act {
                                Color32::from_rgba_unmultiplied(18, 48, 96, 225)
                            } else {
                                Color32::from_rgba_unmultiplied(18, 24, 38, 175)
                            },
                        );
                        painter.rect_stroke(
                            crect,
                            CornerRadius::same(7),
                            Stroke::new(
                                if is_act { 2.0 } else { 1.0 },
                                if is_act { theme.ps_cyan } else { Color32::from_rgba_unmultiplied(255, 255, 255, 45) },
                            ),
                            StrokeKind::Outside,
                        );
                        painter.text(
                            crect.center(),
                            egui::Align2::CENTER_CENTER,
                            *lbl,
                            egui::FontId::proportional(if is_act { 9.5 } else { 8.0 }),
                            Color32::WHITE,
                        );
                        cx += cw + 10.0;
                    }
                    painter.text(
                        Pos2::new(preview_rect.min.x + 24.0, preview_rect.max.y - 20.0),
                        egui::Align2::LEFT_CENTER,
                        if modal.preview_discovery {
                            "GEREKSİNİMLER  •  Emülatörler, Oyun Motorları & Shader Merkezi"
                        } else {
                            "LAUNCHER AYARLARI  •  Görüntü, Yenileme Hızı, Ses & Tema"
                        },
                        egui::FontId::proportional(11.0),
                        Color32::from_rgb(235, 242, 255),
                    );
                }
                ui.painter().rect_stroke(
                    preview_rect,
                    CornerRadius::same(8),
                    Stroke::new(1.5, Color32::from_rgba_unmultiplied(0, 215, 255, 110)),
                    StrokeKind::Outside,
                );

                ui.add_space(8.0);

                // SETTINGS BELOW PREVIEW (Scrollable for small windows, full keyboard/gamepad focus support)
                let avail_body_h = (ui.available_height() - 68.0).max(115.0);
                let preset_count = crate::config::BackgroundThemeConfig::PRESETS.len();
                let has_img = !modal.draft.custom_image_path.trim().is_empty();
                egui::ScrollArea::vertical()
                    .id_salt("bg_theme_modal_scroll")
                    .max_height(avail_body_h)
                    .show(ui, |ui| {
                        // A. NORMAL ARKA PLAN AYARLARI
                        Self::render_group_card(ui, Some("🖥️ NORMAL ARKA PLAN AYARLARI (ANA SİSTEM)"), |ui| {
                            // Row 1: Presets (0..=4) + Custom RGB (5)
                            ui.horizontal_wrapped(|ui| {
                                for (col_idx, &(id, label, base_rgb, _)) in crate::config::BackgroundThemeConfig::PRESETS.iter().enumerate() {
                                    let sel = modal.draft.color_preset == id;
                                    let focused = modal.focus_idx == 1 && modal.focus_col == col_idx;
                                    let swatch = Color32::from_rgb(base_rgb[0], base_rgb[1], base_rgb[2]);
                                    let btn = Self::render_focus_button(
                                        ui,
                                        label,
                                        if sel { Color32::from_rgb(0, 125, 225) } else { swatch },
                                        focused,
                                        sel,
                                        Vec2::new(112.0, 26.0),
                                        theme,
                                    );
                                    if focused {
                                        btn.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if btn.clicked() {
                                        audio.play_confirm();
                                        modal.draft.color_preset = id.to_string();
                                        modal.preview_discovery = false;
                                        modal.focus_idx = 1;
                                        modal.focus_col = col_idx;
                                    }
                                }
                                let is_custom = modal.draft.color_preset == "custom_rgb";
                                let custom_focused = modal.focus_idx == 1 && modal.focus_col == preset_count;
                                let cbtn = Self::render_focus_button(
                                    ui,
                                    "Özel RGB",
                                    if is_custom { Color32::from_rgb(0, 125, 225) } else { Color32::from_rgb(42, 46, 58) },
                                    custom_focused,
                                    is_custom,
                                    Vec2::new(82.0, 26.0),
                                    theme,
                                );
                                if custom_focused {
                                    cbtn.scroll_to_me(Some(egui::Align::Center));
                                }
                                if cbtn.clicked() {
                                    audio.play_confirm();
                                    modal.draft.color_preset = "custom_rgb".to_string();
                                    modal.preview_discovery = false;
                                    modal.focus_idx = 1;
                                    modal.focus_col = preset_count;
                                }
                            });

                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("Arka Plan:").color(Color32::WHITE).font(egui::FontId::proportional(11.0)));
                                if ui.color_edit_button_srgb(&mut modal.draft.custom_bg_rgb).changed() {
                                    modal.draft.color_preset = "custom_rgb".to_string();
                                    modal.preview_discovery = false;
                                }
                                ui.add_space(6.0);
                                ui.label(egui::RichText::new("Dalga:").color(Color32::WHITE).font(egui::FontId::proportional(11.0)));
                                if ui.color_edit_button_srgb(&mut modal.draft.custom_wave_rgb).changed() {
                                    modal.draft.color_preset = "custom_rgb".to_string();
                                    modal.preview_discovery = false;
                                }
                            });

                            ui.add_space(6.0);
                            // Row 2: Image Picker (col 0), Adjust Region (col 1 if has_img), Clear (col 2 if has_img)
                            ui.horizontal_wrapped(|ui| {
                                let pick_focused = modal.focus_idx == 2 && modal.focus_col == 0;
                                let pick_btn = Self::render_focus_button(
                                    ui,
                                    "📁 Özel Görsel Seç (.png/.jpg/.webp)",
                                    Color32::from_rgb(0, 115, 210),
                                    pick_focused,
                                    false,
                                    Vec2::new(230.0, 28.0),
                                    theme,
                                );
                                if pick_focused {
                                    pick_btn.scroll_to_me(Some(egui::Align::Center));
                                }
                                if pick_btn.clicked() {
                                    audio.play_confirm();
                                    modal.preview_discovery = false;
                                    modal.focus_idx = 2;
                                    modal.focus_col = 0;
                                    *out_action = BackgroundThemeModalAction::PickImage;
                                }

                                if has_img {
                                    let crop_focused = modal.focus_idx == 2 && modal.focus_col == 1;
                                    let crop_btn = Self::render_focus_button(
                                        ui,
                                        "✂️ Bölgeyi Ayarla",
                                        Color32::from_rgb(28, 72, 128),
                                        crop_focused,
                                        false,
                                        Vec2::new(132.0, 28.0),
                                        theme,
                                    );
                                    if crop_focused {
                                        crop_btn.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if crop_btn.clicked() {
                                        audio.play_confirm();
                                        modal.focus_idx = 2;
                                        modal.focus_col = 1;
                                        *out_action = BackgroundThemeModalAction::OpenCrop;
                                    }

                                    let clr_focused = modal.focus_idx == 2 && modal.focus_col == 2;
                                    let clr_btn = Self::render_focus_button(
                                        ui,
                                        "🗑️ Görseli Kaldır",
                                        Color32::from_rgb(130, 35, 42),
                                        clr_focused,
                                        false,
                                        Vec2::new(132.0, 28.0),
                                        theme,
                                    );
                                    if clr_focused {
                                        clr_btn.scroll_to_me(Some(egui::Align::Center));
                                    }
                                    if clr_btn.clicked() {
                                        audio.play_back();
                                        modal.draft.custom_image_path.clear();
                                        modal.draft.custom_image_crop_zoom = 1.0;
                                        modal.draft.custom_image_crop_offset_x = 0.0;
                                        modal.draft.custom_image_crop_offset_y = 0.0;
                                        modal.has_unsaved_preview_tex = false;
                                        modal.focus_col = 0;
                                        *out_action = BackgroundThemeModalAction::ClearImage;
                                    }

                                    let file_lbl = Path::new(&modal.draft.custom_image_path)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(&modal.draft.custom_image_path);
                                    ui.label(
                                        egui::RichText::new(format!(
                                            "Seçili: {} ({:.2}x)",
                                            file_lbl, modal.draft.custom_image_crop_zoom
                                        ))
                                        .color(Color32::from_rgb(150, 235, 190))
                                        .font(egui::FontId::proportional(10.8)),
                                    );
                                }
                            });

                            ui.add_space(6.0);
                            // Row 3: Normal Waves
                            if Self::render_focus_toggle_row(
                                ui,
                                "Dalga Efektlerini Göster (Normal Arka Plan)",
                                "Ana sistem arka planındaki veya özel görsel üzerindeki akıcı PS4 dalgalarını açar/kapatır.",
                                &mut modal.draft.normal_waves_enabled,
                                modal.focus_idx == 3,
                            ) {
                                audio.play_confirm();
                                modal.preview_discovery = false;
                                modal.focus_idx = 3;
                            }
                            // Row 4: Normal PS Symbols
                            if Self::render_focus_toggle_row(
                                ui,
                                "PS Logo / Sembol Efektlerini Göster (✕ ○ △ □)",
                                "Yüzen PlayStation sembollerini ve ortam parıltılarını açar/kapatır.",
                                &mut modal.draft.normal_ps_symbols_enabled,
                                modal.focus_idx == 4,
                            ) {
                                audio.play_confirm();
                                modal.preview_discovery = false;
                                modal.focus_idx = 4;
                            }
                        });

                        // B. GEREKSİNİMLER ARKA PLANI AYARLARI
                        Self::render_group_card(ui, Some("📦 GEREKSİNİMLER ARKA PLANI AYARLARI"), |ui| {
                            // Row 5: Apply Custom Image to Discovery
                            if Self::render_focus_toggle_row(
                                ui,
                                "Özel Görseli Gereksinimler Arka Planına da Uygula",
                                "Kapalıyken Gereksinimler kartı kendi keşif arka planını korur; açıldığında özel görseliniz buraya da uygulanır.",
                                &mut modal.draft.apply_image_to_discovery,
                                modal.focus_idx == 5,
                            ) {
                                audio.play_confirm();
                                modal.preview_discovery = true;
                                modal.focus_idx = 5;
                            }
                            // Row 6: Discovery Waves
                            if Self::render_focus_toggle_row(
                                ui,
                                "Dalga Efektlerini Göster (Gereksinimler)",
                                "Gereksinimler ekranındaki akıcı camgöbeği/amber dalga şeritlerini açar/kapatır.",
                                &mut modal.draft.discovery_waves_enabled,
                                modal.focus_idx == 6,
                            ) {
                                audio.play_confirm();
                                modal.preview_discovery = true;
                                modal.focus_idx = 6;
                            }
                            // Row 7: Discovery PS Symbols
                            if Self::render_focus_toggle_row(
                                ui,
                                "PS Logo / Sembol Efektlerini Göster (Gereksinimler)",
                                "Gereksinimler ekranındaki yüzen PlayStation sembollerini açar/kapatır.",
                                &mut modal.draft.discovery_ps_symbols_enabled,
                                modal.focus_idx == 7,
                            ) {
                                audio.play_confirm();
                                modal.preview_discovery = true;
                                modal.focus_idx = 7;
                            }
                        });
                    });

                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(format!(
                        "▲/▼/◀/▶: Gezin   •   L1/R1: Önizleme Değiştir   •   {}: Seç / Değiştir   •   {}: İptal",
                        glyphs.confirm_icon, glyphs.cancel_icon
                    ))
                    .color(theme.text_muted)
                    .font(egui::FontId::proportional(10.5)),
                );

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(6.0);
                // Row 8: Footer Buttons (col 0 = SaveAndApply, col 1 = Reset, col 2 = Cancel)
                ui.horizontal(|ui| {
                    let reset_btn = Self::render_focus_button(
                        ui,
                        "⟳ Varsayılana Sıfırla",
                        Color32::from_rgb(44, 48, 60),
                        modal.focus_idx == 8 && modal.focus_col == 1,
                        false,
                        Vec2::new(155.0, 32.0),
                        theme,
                    );
                    if reset_btn.clicked() {
                        audio.play_back();
                        modal.draft = crate::config::BackgroundThemeConfig::default();
                        modal.has_unsaved_preview_tex = false;
                        *out_action = BackgroundThemeModalAction::ClearImage;
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let save_btn = Self::render_focus_button(
                            ui,
                            "💾 Uygula ve Kaydet",
                            Color32::from_rgb(16, 155, 115),
                            modal.focus_idx == 8 && modal.focus_col == 0,
                            true,
                            Vec2::new(165.0, 32.0),
                            theme,
                        );
                        if save_btn.clicked() {
                            audio.play_confirm();
                            *out_action = BackgroundThemeModalAction::SaveAndApply;
                        }

                        ui.add_space(8.0);
                        let cancel_btn = Self::render_focus_button(
                            ui,
                            "İptal",
                            Color32::from_rgb(38, 42, 52),
                            modal.focus_idx == 8 && modal.focus_col == 2,
                            false,
                            Vec2::new(90.0, 32.0),
                            theme,
                        );
                        if cancel_btn.clicked() {
                            audio.play_back();
                            *out_action = BackgroundThemeModalAction::Cancel;
                        }
                    });
                });
            });

        ctx.request_repaint();
    }

    /// Render PS4-Style Dedicated Requirements Hub Drawer (Bottom slide-up, responsive + manual exe/repo picker)
    pub fn render_requirements_hub(
        ui: &mut egui::Ui,
        hub_rect: Rect,
        selected_item: &mut usize,
        cache: &crate::dependency_manager::RequirementsStatusCache,
        custom_tool_bins: &HashMap<String, String>,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        hub_open: &mut bool,
        status_msg: &Option<(String, bool)>,
        _dependency_tx: &std::sync::mpsc::Sender<Result<String, String>>,
        is_task_active: bool,
        active_task_name: &str,
        out_req_action: &mut RequirementsHubAction,
        requirements_focus_pane: crate::app::HubFocusPane,
        requirements_focus_col: usize,
    ) {
        if hub_rect.height() < 50.0 || hub_rect.width() < 100.0 {
            return;
        }

        let safe_clip = ui.clip_rect().intersect(hub_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let painter = ui.painter_at(hub_rect);
        painter.rect_filled(
            hub_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(10, 14, 22, 248),
        );
        painter.rect_stroke(
            hub_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14)),
            StrokeKind::Inside,
        );
        painter.line_segment(
            [Pos2::new(hub_rect.min.x, hub_rect.min.y), Pos2::new(hub_rect.max.x, hub_rect.min.y)],
            Stroke::new(2.5, Color32::from_rgb(0, 215, 255)),
        );

        let header_h = 56.0;
        let header_rect = Rect::from_min_size(hub_rect.min, Vec2::new(hub_rect.width(), header_h));
        let header_clip = safe_clip.intersect(header_rect);
        if header_clip.is_positive() {
            let header_painter = ui.painter_at(header_rect);
            header_painter.rect_filled(
                header_rect,
                CornerRadius::ZERO,
                Color32::from_rgba_unmultiplied(18, 20, 28, 220),
            );
            header_painter.line_segment(
                [Pos2::new(header_rect.min.x, header_rect.max.y), Pos2::new(header_rect.max.x, header_rect.max.y)],
                Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 16)),
            );

            ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
                ui.set_clip_rect(header_clip);
                ui.horizontal_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(egui::RichText::new("📦").font(egui::FontId::proportional(22.0)));
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new("GEREKSİNİMLER MERKEZİ")
                                .font(egui::FontId::new(20.0, egui::FontFamily::Name("GodOfWar".into())))
                                .color(theme.white),
                        );
                        ui.label(
                            egui::RichText::new("Emülatörler, Oyun Motorları, Hazır .exe / Çalıştırıcı Seçimi ve Shader Paketleri")
                                .font(egui::FontId::proportional(11.0))
                                .color(Color32::from_rgb(0, 215, 255)),
                        );
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(20.0);
                        let close_btn = egui::Button::new(
                            egui::RichText::new(format!("  {} {} Ana Menüye Dön  ", glyphs.cancel_icon, glyphs.cancel_label))
                                .font(egui::FontId::proportional(12.5))
                                .color(Color32::WHITE)
                                .strong(),
                        )
                        .fill(Color32::from_rgba_unmultiplied(28, 34, 48, 220))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(0, 215, 255)))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(175.0, 32.0));

                        if ui.add(close_btn).clicked() {
                            audio.play_back();
                            *hub_open = false;
                        }
                    });
                });
            });
        }

        let body_rect = Rect::from_min_max(
            Pos2::new(hub_rect.min.x, hub_rect.min.y + header_h),
            hub_rect.max,
        );
        let body_clip = safe_clip.intersect(body_rect);

        if body_clip.is_positive() && body_rect.height() > 30.0 {
            let sidebar_w = (hub_rect.width() * 0.28).clamp(220.0, 330.0);
            let sidebar_rect = Rect::from_min_size(body_rect.min, Vec2::new(sidebar_w, body_rect.height()));
            let sb_clip = body_clip.intersect(sidebar_rect);

            let items = [
                ("🎮", "PCSX2 Emülatörü", "God of War 1 & 2 (PS2)", matches!(cache.pcsx2, crate::dependency_manager::DependencyStatus::Ready(_))),
                ("🕹️", "PPSSPP Emülatörü", "Chains of Olympus & Ghost of Sparta (PSP)", matches!(cache.ppsspp, crate::dependency_manager::DependencyStatus::Ready(_))),
                ("🚀", "ScreamAngel GOW3 Launcher", "God of War III Remastered (PS4)", matches!(cache.gow3_launcher, crate::dependency_manager::DependencyStatus::Ready(_))),
                ("🐍", "Python 3 Taşınabilir Paket", "GOW3 Çalışma Ortamı & Yamalar", matches!(cache.python, crate::dependency_manager::DependencyStatus::Ready(_))),
                ("⚙️", "GOW3 Oyun Motoru", "gow3-probe / Engine Yürütücü", matches!(cache.engine, crate::dependency_manager::DependencyStatus::Ready(_))),
                ("✨", "Vulkan Shader Önbelleği", "God of War III Remastered", cache.shader_count > 100),
                ("⚡", "RPCS3 Emülatörü", "God of War: Ascension (PS3)", matches!(cache.rpcs3, crate::dependency_manager::DependencyStatus::Ready(_))),
            ];

            if sb_clip.is_positive() {
                let sb_painter = ui.painter_at(sidebar_rect);
                sb_painter.rect_filled(
                    sidebar_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(16, 18, 26, 180),
                );
                sb_painter.line_segment(
                    [Pos2::new(sidebar_rect.max.x, sidebar_rect.min.y), Pos2::new(sidebar_rect.max.x, sidebar_rect.max.y)],
                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 12)),
                );

                ui.scope_builder(egui::UiBuilder::new().max_rect(sidebar_rect), |ui| {
                    ui.set_clip_rect(sb_clip);
                    egui::ScrollArea::vertical()
                        .id_salt("req_sidebar_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.add_space(12.0);
                            ui.horizontal(|ui| {
                                ui.add_space(14.0);
                                ui.label(
                                    egui::RichText::new("BİLEŞENLER VE BAĞIMLILIKLAR")
                                        .font(egui::FontId::proportional(10.5))
                                        .color(Color32::from_rgb(130, 140, 160))
                                        .strong(),
                                );
                            });
                            ui.add_space(6.0);

                            for (idx, (icon, title, desc, ready)) in items.iter().enumerate() {
                                let is_sel = *selected_item == idx;
                                let is_focused = requirements_focus_pane == crate::app::HubFocusPane::LeftTabs && is_sel;
                                let bg = if is_focused {
                                    Color32::from_rgba_unmultiplied(0, 130, 240, 120)
                                } else if is_sel {
                                    Color32::from_rgba_unmultiplied(0, 110, 200, 75)
                                } else {
                                    Color32::from_rgba_unmultiplied(20, 24, 34, 180)
                                };
                                let stroke = if is_focused {
                                    Stroke::new(2.5, Color32::from_rgb(0, 245, 255))
                                } else if is_sel {
                                    Stroke::new(1.8, Color32::from_rgb(0, 215, 255))
                                } else {
                                    Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14))
                                };

                                let item_resp = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(stroke)
                                    .corner_radius(CornerRadius::same(8))
                                    .inner_margin(egui::Margin::symmetric(10, 8))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            let display_icon = if is_focused { format!("▶ {}", icon) } else { icon.to_string() };
                                            ui.label(egui::RichText::new(display_icon).font(egui::FontId::proportional(18.0)));
                                            ui.add_space(6.0);
                                            ui.vertical(|ui| {
                                                ui.label(
                                                    egui::RichText::new(*title)
                                                        .font(egui::FontId::proportional(12.5))
                                                        .color(if is_sel { Color32::WHITE } else { Color32::from_rgb(220, 220, 230) })
                                                        .strong(),
                                                );
                                                ui.label(
                                                    egui::RichText::new(*desc)
                                                        .font(egui::FontId::proportional(10.0))
                                                        .color(Color32::from_rgb(140, 150, 170)),
                                                );
                                            });

                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if *ready {
                                                    ui.label(egui::RichText::new("●").color(Color32::from_rgb(0, 230, 140)).font(egui::FontId::proportional(13.0)));
                                                } else {
                                                    ui.label(egui::RichText::new("○").color(Color32::from_rgb(255, 180, 0)).font(egui::FontId::proportional(13.0)));
                                                }
                                            });
                                        });
                                    });

                                if item_resp.response.interact(egui::Sense::click()).clicked() {
                                    if *selected_item != idx {
                                        *selected_item = idx;
                                        audio.play_nav();
                                    }
                                }
                                ui.add_space(5.0);
                            }
                        });
                });
            }

            let right_rect = Rect::from_min_max(
                Pos2::new(sidebar_rect.max.x + 16.0, body_rect.min.y + 14.0),
                Pos2::new(body_rect.max.x - 18.0, (body_rect.max.y - 14.0).max(body_rect.min.y + 100.0)),
            );
            let dt_clip = body_clip.intersect(right_rect);

            if dt_clip.is_positive() {
                ui.scope_builder(egui::UiBuilder::new().max_rect(right_rect), |ui| {
                    ui.set_clip_rect(dt_clip);
                    egui::ScrollArea::vertical()
                        .id_salt("req_detail_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::new()
                                .fill(Color32::from_rgba_unmultiplied(16, 20, 30, 200))
                                .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 20)))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(egui::Margin::same(20))
                                .show(ui, |ui| {
                                    let is_action_focused = requirements_focus_pane == crate::app::HubFocusPane::RightContent;
                                    let is_col = |c: usize| is_action_focused && requirements_focus_col == c;
                                    let act_fill = |c: usize| {
                                        if is_col(c) { Color32::from_rgb(0, 145, 255) } else { Color32::from_rgb(0, 110, 220) }
                                    };
                                    let act_stroke = |c: usize| {
                                        if is_col(c) { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { Stroke::new(1.0, Color32::from_rgb(0, 215, 255)) }
                                    };
                                    let sec_fill = |c: usize, base: Color32| {
                                        if is_col(c) { Color32::from_rgb(0, 130, 235) } else { base }
                                    };
                                    let sec_stroke = |c: usize, base: Stroke| {
                                        if is_col(c) { Stroke::new(2.5, Color32::from_rgb(0, 245, 255)) } else { base }
                                    };

                                    let custom_key_opt = match *selected_item {
                                        0 => Some("pcsx2"),
                                        1 => Some("ppsspp"),
                                        2 => Some("gow3_launcher"),
                                        4 => Some("gow3_engine"),
                                        6 => Some("rpcs3"),
                                        _ => None,
                                    };
                                    let has_custom = custom_key_opt
                                        .and_then(|k| custom_tool_bins.get(k))
                                        .map(|s| !s.trim().is_empty())
                                        .unwrap_or(false);

                                    let picker_label = if crate::platform::is_windows() {
                                        "📂 Hazır .exe / Çalıştırıcı Seç..."
                                    } else {
                                        "📂 Çalıştırılabilir Dosya Seç..."
                                    };

                                    let emu_install_label = if crate::platform::is_windows() {
                                        format!("  🌐 Resmi İndirme Sayfasını Aç ({})  ", glyphs.confirm_icon)
                                    } else {
                                        format!("  ⚡ Resmi Depodan Kur (paru / yay / pacman / flatpak) ({})  ", glyphs.confirm_icon)
                                    };

                                    match *selected_item {
                                        0 => {
                                            ui.heading(egui::RichText::new("🎮 PCSX2 — PlayStation 2 Emülasyon Motoru").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("God of War ve God of War II oyunlarını yüksek çözünürlükte çalıştırmak için gereklidir.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("MEVCUT DURUM VE TESPİT"), |ui| {
                                                match &cache.pcsx2 {
                                                    crate::dependency_manager::DependencyStatus::Ready(path) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 KURULU VE HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(path).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("Sistemde PCSX2 bulunamadı. Kurabilir veya hazır çalıştırıcı seçebilirsiniz.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(&emu_install_label).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(240.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(0);
                                                }
                                                let mut next_c = 1;
                                                if !crate::platform::is_windows() {
                                                    let tc = next_c;
                                                    if ui.add(egui::Button::new(egui::RichText::new("📋 Terminal Komutları").color(Color32::WHITE)).fill(sec_fill(tc, Color32::from_rgb(24, 34, 52))).stroke(sec_stroke(tc, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(165.0, 36.0))).clicked() {
                                                        audio.play_confirm();
                                                        *out_req_action = RequirementsHubAction::ShowInstallCommands(0);
                                                    }
                                                    next_c += 1;
                                                }
                                                let pc = next_c;
                                                if ui.add(egui::Button::new(egui::RichText::new(picker_label).color(Color32::WHITE).strong()).fill(sec_fill(pc, Color32::from_rgb(36, 62, 110))).stroke(sec_stroke(pc, Stroke::new(1.0, theme.ps_cyan))).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(210.0, 36.0))).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::PickCustomBinary(0);
                                                }
                                                next_c += 1;
                                                if has_custom && ui.add(egui::Button::new(egui::RichText::new("🗑️ Özel Yolu Sıfırla").color(Color32::from_rgb(255, 130, 130))).fill(sec_fill(next_c, Color32::from_rgb(50, 20, 24))).stroke(sec_stroke(next_c, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(150.0, 36.0))).clicked() {
                                                    audio.play_back();
                                                    *out_req_action = RequirementsHubAction::ResetCustomBinary(0);
                                                }
                                            });
                                        }
                                        1 => {
                                            ui.heading(egui::RichText::new("🕹️ PPSSPP — PlayStation Portable Emülasyon Motoru").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("God of War: Chains of Olympus ve God of War: Ghost of Sparta için gereklidir.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("MEVCUT DURUM VE TESPİT"), |ui| {
                                                match &cache.ppsspp {
                                                    crate::dependency_manager::DependencyStatus::Ready(path) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 KURULU VE HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(path).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("Sistemde PPSSPP bulunamadı. Kurabilir veya hazır çalıştırıcı seçebilirsiniz.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(&emu_install_label).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(240.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(1);
                                                }
                                                let mut next_c = 1;
                                                if !crate::platform::is_windows() {
                                                    let tc = next_c;
                                                    if ui.add(egui::Button::new(egui::RichText::new("📋 Terminal Komutları").color(Color32::WHITE)).fill(sec_fill(tc, Color32::from_rgb(24, 34, 52))).stroke(sec_stroke(tc, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(165.0, 36.0))).clicked() {
                                                        audio.play_confirm();
                                                        *out_req_action = RequirementsHubAction::ShowInstallCommands(1);
                                                    }
                                                    next_c += 1;
                                                }
                                                let pc = next_c;
                                                if ui.add(egui::Button::new(egui::RichText::new(picker_label).color(Color32::WHITE).strong()).fill(sec_fill(pc, Color32::from_rgb(36, 62, 110))).stroke(sec_stroke(pc, Stroke::new(1.0, theme.ps_cyan))).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(210.0, 36.0))).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::PickCustomBinary(1);
                                                }
                                                next_c += 1;
                                                if has_custom && ui.add(egui::Button::new(egui::RichText::new("🗑️ Özel Yolu Sıfırla").color(Color32::from_rgb(255, 130, 130))).fill(sec_fill(next_c, Color32::from_rgb(50, 20, 24))).stroke(sec_stroke(next_c, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(150.0, 36.0))).clicked() {
                                                    audio.play_back();
                                                    *out_req_action = RequirementsHubAction::ResetCustomBinary(1);
                                                }
                                            });
                                        }
                                        2 => {
                                            ui.heading(egui::RichText::new("🚀 ScreamAngel GOW3 Launcher — Harici Başlatıcı").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("God of War III Remastered için özel yapılandırma, modlar ve başlatma yardımcısı.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("MEVCUT DURUM VE KONUM"), |ui| {
                                                match &cache.gow3_launcher {
                                                    crate::dependency_manager::DependencyStatus::Ready(meta) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 KURULU:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(meta).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("Harici gow3-launcher dosyası bulunamadı. İndirebilir veya elinizdeki dosyayı seçebilirsiniz.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(format!("  ⬇ GitHub'dan İndir / Senkronize Et ({})  ", glyphs.confirm_icon)).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(260.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(2);
                                                }
                                                if ui.add(egui::Button::new(egui::RichText::new(picker_label).color(Color32::WHITE).strong()).fill(sec_fill(1, Color32::from_rgb(36, 62, 110))).stroke(sec_stroke(1, Stroke::new(1.0, theme.ps_cyan))).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(210.0, 36.0))).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::PickCustomBinary(2);
                                                }
                                                if has_custom && ui.add(egui::Button::new(egui::RichText::new("🗑️ Özel Yolu Sıfırla").color(Color32::from_rgb(255, 130, 130))).fill(sec_fill(2, Color32::from_rgb(50, 20, 24))).stroke(sec_stroke(2, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(150.0, 36.0))).clicked() {
                                                    audio.play_back();
                                                    *out_req_action = RequirementsHubAction::ResetCustomBinary(2);
                                                }
                                            });
                                        }
                                        3 => {
                                            ui.heading(egui::RichText::new("🐍 Bağımsız Taşınabilir Python 3.11 Ortamı").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("GOW3 dinamik yamaları, mod motoru ve script yürütücüleri için gereklidir.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("PYTHON ÇALIŞMA ORTAMI"), |ui| {
                                                match &cache.python {
                                                    crate::dependency_manager::DependencyStatus::Ready(ver) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(ver).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("Python ortamı bulunamadı.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(format!("  ⬇ Python 3 Taşınabilir Paketi İndir ve Kur ({})  ", glyphs.confirm_icon)).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(280.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(3);
                                                }
                                            });
                                        }
                                        4 => {
                                            ui.heading(egui::RichText::new("⚙️ GOW3 Oyun Motoru & Yürütücü (gow3-probe)").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("God of War III Remastered'ın doğrudan render edilmesini sağlayan motor ikilisi.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("MOTOR DOSYASI DURUMU"), |ui| {
                                                match &cache.engine {
                                                    crate::dependency_manager::DependencyStatus::Ready(meta) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(meta).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("bin/gow3-probe veya motor dosyası bulunamadı. İndirebilir veya elinizdeki motoru seçebilirsiniz.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(format!("  ⬇ GOW3 Motorunu İndir ve Kur ({})  ", glyphs.confirm_icon)).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(250.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(4);
                                                }
                                                if ui.add(egui::Button::new(egui::RichText::new(picker_label).color(Color32::WHITE).strong()).fill(sec_fill(1, Color32::from_rgb(36, 62, 110))).stroke(sec_stroke(1, Stroke::new(1.0, theme.ps_cyan))).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(210.0, 36.0))).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::PickCustomBinary(4);
                                                }
                                                if has_custom && ui.add(egui::Button::new(egui::RichText::new("🗑️ Özel Yolu Sıfırla").color(Color32::from_rgb(255, 130, 130))).fill(sec_fill(2, Color32::from_rgb(50, 20, 24))).stroke(sec_stroke(2, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(150.0, 36.0))).clicked() {
                                                    audio.play_back();
                                                    *out_req_action = RequirementsHubAction::ResetCustomBinary(4);
                                                }
                                            });
                                        }
                                        5 => {
                                            ui.heading(egui::RichText::new("✨ God of War III Optimize Vulkan Shader Paketi").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("Oyun içi donma ve shader derleme takılmalarını önleyen önbellek paketi.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("SHADER ÖNBELLEK DURUMU"), |ui| {
                                                match &cache.shader_status {
                                                    crate::dependency_manager::DependencyStatus::Ready(msg) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(msg).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 ÖNBELLEK BOŞ:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new(format!("{} shader mevcut, paket indirilmesi önerilir.", cache.shader_count)).color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(format!("  ⬇ Shader Paketini İndir ve Çıkart ({})  ", glyphs.confirm_icon)).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(260.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(5);
                                                }
                                            });
                                        }
                                        6 => {
                                            ui.heading(egui::RichText::new("⚡ RPCS3 — PlayStation 3 Emülasyon Motoru").color(theme.white).font(egui::FontId::proportional(16.0)));
                                            ui.label(egui::RichText::new("God of War: Ascension ve God of War III için PlayStation 3 emülatörü.").color(Color32::from_rgb(160, 170, 190)).font(egui::FontId::proportional(12.0)));
                                            ui.add_space(12.0);
                                            Self::render_group_card(ui, Some("RPCS3 DURUMU"), |ui| {
                                                match &cache.rpcs3 {
                                                    crate::dependency_manager::DependencyStatus::Ready(path) => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟢 KURULU VE HAZIR:").color(Color32::from_rgb(0, 230, 140)).strong());
                                                            ui.label(egui::RichText::new(path).color(theme.white));
                                                        });
                                                    }
                                                    _ => {
                                                        ui.horizontal_wrapped(|ui| {
                                                            ui.label(egui::RichText::new("🟡 EKSİK:").color(Color32::from_rgb(255, 180, 0)).strong());
                                                            ui.label(egui::RichText::new("Sistemde RPCS3 bulunamadı. Kurabilir veya hazır çalıştırıcı seçebilirsiniz.").color(theme.white));
                                                        });
                                                    }
                                                }
                                            });
                                            ui.add_space(10.0);
                                            ui.horizontal_wrapped(|ui| {
                                                let btn = egui::Button::new(egui::RichText::new(&emu_install_label).color(Color32::WHITE).font(egui::FontId::proportional(12.5)).strong())
                                                    .fill(act_fill(0)).stroke(act_stroke(0)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(240.0, 36.0));
                                                if ui.add_enabled(!is_task_active, btn).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::InstallOrDownload(6);
                                                }
                                                let mut next_c = 1;
                                                if !crate::platform::is_windows() {
                                                    let tc = next_c;
                                                    if ui.add(egui::Button::new(egui::RichText::new("📋 Terminal Komutları").color(Color32::WHITE)).fill(sec_fill(tc, Color32::from_rgb(24, 34, 52))).stroke(sec_stroke(tc, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(165.0, 36.0))).clicked() {
                                                        audio.play_confirm();
                                                        *out_req_action = RequirementsHubAction::ShowInstallCommands(6);
                                                    }
                                                    next_c += 1;
                                                }
                                                let pc = next_c;
                                                if ui.add(egui::Button::new(egui::RichText::new(picker_label).color(Color32::WHITE).strong()).fill(sec_fill(pc, Color32::from_rgb(36, 62, 110))).stroke(sec_stroke(pc, Stroke::new(1.0, theme.ps_cyan))).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(210.0, 36.0))).clicked() {
                                                    audio.play_confirm();
                                                    *out_req_action = RequirementsHubAction::PickCustomBinary(6);
                                                }
                                                next_c += 1;
                                                if has_custom && ui.add(egui::Button::new(egui::RichText::new("🗑️ Özel Yolu Sıfırla").color(Color32::from_rgb(255, 130, 130))).fill(sec_fill(next_c, Color32::from_rgb(50, 20, 24))).stroke(sec_stroke(next_c, Stroke::NONE)).corner_radius(CornerRadius::same(6)).min_size(Vec2::new(150.0, 36.0))).clicked() {
                                                    audio.play_back();
                                                    *out_req_action = RequirementsHubAction::ResetCustomBinary(6);
                                                }
                                            });
                                        }
                                        _ => {}
                                    }

                                    if is_task_active {
                                        ui.add_space(16.0);
                                        ui.horizontal(|ui| {
                                            ui.spinner();
                                            ui.add_space(8.0);
                                            ui.label(
                                                egui::RichText::new(format!("⏳ {} indiriliyor / kuruluyor... Lütfen bekleyin.", active_task_name))
                                                    .color(Color32::from_rgb(0, 215, 255))
                                                    .strong(),
                                            );
                                        });
                                    } else if let Some((msg, is_err)) = status_msg {
                                        ui.add_space(14.0);
                                        let col = if *is_err { Color32::from_rgb(255, 110, 115) } else { Color32::from_rgb(100, 245, 175) };
                                        ui.label(egui::RichText::new(format!("🔔 {}", msg)).color(col).font(egui::FontId::proportional(12.5)));
                                    }
                                });
                        });
                });
            }
        }
    }

    /// Render PS4 Home-Style 2x3 Game Library Screen (larger game logos arranged 3x2 inside body_rect)
    fn mul_alpha(c: Color32, factor: f32) -> Color32 {
        let a = ((c.a() as f32) * factor.clamp(0.0, 1.0)).round() as u8;
        Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
    }

    pub fn render_library_grid_screen(
        ui: &mut egui::Ui,
        body_rect: Rect,
        displayed_games: &[GameItem],
        selected_item: &mut usize,
        config: &LauncherConfig,
        base_dir: &Path,
        textures: &TextureStore,
        emulator_checks: &[Result<String, (usize, String)>],
        ready_count: usize,
        total_catalog_count: usize,
        filter_mode: LibraryFilterMode,
        entry_timer: f32,
        card_launch: &LibraryCardLaunchAnim,
        elapsed_sec: f32,
        interactive: bool,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        header_focus: Option<usize>,
        out_action: &mut LibraryHubAction,
        out_launched_card_rect: &mut Option<Rect>,
    ) {
        if body_rect.height() < 120.0 || body_rect.width() < 240.0 {
            return;
        }
        if !displayed_games.is_empty() && *selected_item >= displayed_games.len() {
            *selected_item = 0;
        }

        let safe_clip = ui.clip_rect().intersect(body_rect);
        if !safe_clip.is_positive() {
            return;
        }

        let launch_grid_alpha = card_launch.grid_alpha();
        let header_alpha = ((entry_timer / 0.22).clamp(0.0, 1.0)) * launch_grid_alpha;
        if launch_grid_alpha <= 0.005 {
            return;
        }

        let compact = body_rect.width() < 1240.0 || body_rect.height() < 560.0;
        let header_h = if compact { 46.0 } else { 54.0 };
        let header_rect = Rect::from_min_size(body_rect.min, Vec2::new(body_rect.width(), header_h));

        ui.scope_builder(egui::UiBuilder::new().max_rect(header_rect), |ui| {
            ui.set_clip_rect(safe_clip.intersect(header_rect));
            if header_alpha < 0.999 {
                ui.multiply_opacity(header_alpha);
            }
            let pad_x = (body_rect.width() * 0.045).clamp(20.0, 68.0);
            ui.horizontal_centered(|ui| {
                ui.add_space(pad_x);
                ui.label(
                    egui::RichText::new("OYUN KÜTÜPHANESİ")
                        .font(egui::FontId::new(if compact { 18.5 } else { 22.0 }, egui::FontFamily::Name("GodOfWar".into())))
                        .color(theme.gold),
                );
                if body_rect.width() >= 1580.0 {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("Bir oyun seçerek dosyalarını tanımlayın veya kurulum durumunu görün")
                            .font(egui::FontId::proportional(12.5))
                            .color(theme.ps_cyan),
                    );
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(pad_x);
                    // Col 3: Ana Menüye Dön
                    let back_focused = header_focus == Some(3);
                    let back_btn = egui::Button::new(
                        egui::RichText::new(format!(" {} {} Ana Menüye Dön ", glyphs.cancel_icon, glyphs.cancel_label))
                            .font(egui::FontId::proportional(11.8))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(if back_focused { Color32::from_rgb(0, 125, 220) } else { Color32::from_rgba_unmultiplied(16, 26, 46, 215) })
                    .stroke(Stroke::new(if back_focused { 2.4 } else { 1.2 }, if back_focused { theme.ps_cyan } else { theme.gold }))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(152.0, 30.0));

                    if ui.add(back_btn).clicked() && interactive {
                        audio.play_back();
                        *out_action = LibraryHubAction::CloseLibrary;
                    }

                    ui.add_space(7.0);
                    // Col 2: Klasörden Toplu Tara
                    let scan_focused = header_focus == Some(2);
                    let bulk_scan_btn = egui::Button::new(
                        egui::RichText::new(" 🔍 Toplu Tara ")
                            .font(egui::FontId::proportional(11.8))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(if scan_focused { Color32::from_rgb(0, 150, 195) } else { Color32::from_rgb(18, 125, 92) })
                    .stroke(Stroke::new(if scan_focused { 2.4 } else { 1.2 }, theme.ps_cyan))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(118.0, 30.0));

                    if ui.add(bulk_scan_btn).clicked() && interactive {
                        audio.play_confirm();
                        *out_action = LibraryHubAction::BulkScanLibrary;
                    }

                    ui.add_space(7.0);
                    // Col 1: Özel Oyun Sıralaması (Ana Menü sıralamasıyla senkron)
                    let sort_focused = header_focus == Some(1);
                    let sort_btn = egui::Button::new(
                        egui::RichText::new(format!(" 🔀 Sırala: {} ", config.game_sort_mode.label()))
                            .font(egui::FontId::proportional(11.8))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(if sort_focused { Color32::from_rgb(0, 130, 215) } else { Color32::from_rgba_unmultiplied(18, 36, 68, 225) })
                    .stroke(Stroke::new(if sort_focused { 2.4 } else { 1.2 }, if sort_focused { Color32::WHITE } else { theme.ps_cyan }))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(146.0, 30.0));

                    if ui.add(sort_btn).clicked() && interactive {
                        audio.play_confirm();
                        *out_action = LibraryHubAction::CycleSort;
                    }

                    ui.add_space(7.0);
                    // Col 0: Kütüphane Filtresi (Tümü / Yüklü / Yüklü Değil)
                    let filter_focused = header_focus == Some(0);
                    let filter_fill = match filter_mode {
                        LibraryFilterMode::All => Color32::from_rgba_unmultiplied(18, 34, 62, 225),
                        LibraryFilterMode::Installed => Color32::from_rgba_unmultiplied(16, 86, 64, 230),
                        LibraryFilterMode::Missing => Color32::from_rgba_unmultiplied(88, 56, 18, 230),
                    };
                    let filter_btn = egui::Button::new(
                        egui::RichText::new(format!(" 🔎 Filtre: {} ", filter_mode.label()))
                            .font(egui::FontId::proportional(11.8))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(if filter_focused { Color32::from_rgb(0, 130, 215) } else { filter_fill })
                    .stroke(Stroke::new(if filter_focused { 2.4 } else { 1.2 }, if filter_focused { Color32::WHITE } else { theme.gold }))
                    .corner_radius(CornerRadius::same(7))
                    .min_size(Vec2::new(128.0, 30.0));

                    if ui.add(filter_btn).clicked() && interactive {
                        audio.play_confirm();
                        *out_action = LibraryHubAction::CycleFilter;
                    }

                    ui.add_space(8.0);
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(12, 34, 62, 200))
                        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 220, 140, 140)))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(egui::Margin::symmetric(9, 5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(format!("{}/{} Hazır", ready_count, total_catalog_count))
                                    .font(egui::FontId::proportional(11.2))
                                    .color(Color32::from_rgb(0, 235, 150))
                                    .strong(),
                            );
                        });
                });
            });
        });

        let grid_area = Rect::from_min_max(
            Pos2::new(body_rect.min.x, body_rect.min.y + header_h + 4.0),
            Pos2::new(body_rect.max.x, (body_rect.max.y - 10.0).max(body_rect.min.y + header_h + 80.0)),
        );

        // Empty filtered state (e.g., "Yüklü" selected while 0 games installed, or "Yüklü Değil" when all installed)
        if displayed_games.is_empty() {
            ui.scope_builder(egui::UiBuilder::new().max_rect(grid_area), |ui| {
                ui.set_clip_rect(safe_clip.intersect(grid_area));
                ui.centered_and_justified(|ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgba_unmultiplied(12, 20, 38, 230))
                        .stroke(Stroke::new(1.4, theme.ps_cyan))
                        .corner_radius(CornerRadius::same(14))
                        .inner_margin(egui::Margin::symmetric(28, 24))
                        .show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.label(
                                    egui::RichText::new(format!("'{}' Filtresinde Oyun Bulunamadı", filter_mode.label()))
                                        .font(egui::FontId::new(18.0, egui::FontFamily::Name("GodOfWar".into())))
                                        .color(theme.gold),
                                );
                                ui.add_space(6.0);
                                let hint = match filter_mode {
                                    LibraryFilterMode::Installed => "Henüz kurulu ve ana menüye hazır bir oyun yok.",
                                    LibraryFilterMode::Missing => "Harika! Kütüphanedeki tüm oyunlar zaten kurulu ve oynanmaya hazır.",
                                    LibraryFilterMode::All => "Gösterilecek oyun bulunamadı.",
                                };
                                ui.label(
                                    egui::RichText::new(hint)
                                        .font(egui::FontId::proportional(13.0))
                                        .color(Color32::from_rgb(205, 220, 240)),
                                );
                                ui.add_space(14.0);
                                let reset_btn = egui::Button::new(
                                    egui::RichText::new("  🔎 Tüm Oyunları Göster (Tümü)  ")
                                        .font(egui::FontId::proportional(13.0))
                                        .color(Color32::WHITE)
                                        .strong(),
                                )
                                .fill(Color32::from_rgb(0, 120, 210))
                                .stroke(Stroke::new(1.5, theme.ps_cyan))
                                .corner_radius(CornerRadius::same(8))
                                .min_size(Vec2::new(220.0, 34.0));
                                if ui.add(reset_btn).clicked() && interactive {
                                    audio.play_confirm();
                                    *out_action = LibraryHubAction::ResetFilter;
                                }
                            });
                        });
                });
            });
            return;
        }

        let cols = 3_usize;
        let rows = 2_usize;
        let gap_x = (grid_area.width() * 0.028).clamp(18.0, 38.0);
        let gap_y = (grid_area.height() * 0.052).clamp(20.0, 38.0);
        let pad_x = (grid_area.width() * 0.06).clamp(28.0, 110.0);
        let avail_w = (grid_area.width() - pad_x * 2.0).max(240.0);
        let avail_h = (grid_area.height() - 44.0).max(160.0); // room for selected start bar on row 1

        let max_by_w = (avail_w - gap_x * (cols as f32 - 1.0)) / cols as f32;
        let max_by_h = (avail_h - gap_y * (rows as f32 - 1.0)) / rows as f32;
        let card_size = max_by_w.min(max_by_h).clamp(130.0, 325.0);

        let total_grid_w = card_size * cols as f32 + gap_x * (cols as f32 - 1.0);
        let total_grid_h = card_size * rows as f32 + gap_y * (rows as f32 - 1.0);
        let start_x = grid_area.center().x - total_grid_w * 0.5;
        let start_y = (grid_area.center().y - total_grid_h * 0.5 - 8.0).max(grid_area.min.y + 8.0);

        // Draw non-selected cards first, selected card last so its cyan glow & ripples pop above neighbors
        let mut draw_order: Vec<usize> = (0..displayed_games.len()).filter(|&i| i != *selected_item).collect();
        if *selected_item < displayed_games.len() {
            draw_order.push(*selected_item);
        }

        ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
            ui.set_clip_rect(safe_clip);
            for i in draw_order {
                let game = &displayed_games[i];
                let row = i / cols;
                let col = i % cols;
                let is_selected = header_focus.is_none() && i == *selected_item;

                // PS4-style staggered 2x3 card entrance animation (scale + slide-in + fade-in)
                let delay = (i as f32) * 0.048;
                let raw_t = ((entry_timer - delay) / 0.34).clamp(0.0, 1.0);
                let ease_in = 1.0 - (1.0 - raw_t).powi(3);
                let anim_scale = (0.78 + 0.22 * ease_in) * card_launch.card_scale(i);
                let slide_offset = Vec2::new((1.0 - ease_in) * 14.0, (1.0 - ease_in) * 26.0);
                let ease = ease_in * launch_grid_alpha;

                if ease <= 0.01 {
                    continue;
                }

                let base_rect = Rect::from_min_size(
                    Pos2::new(
                        start_x + col as f32 * (card_size + gap_x),
                        start_y + row as f32 * (card_size + gap_y),
                    ),
                    Vec2::new(card_size, card_size),
                );
                let sel_scale = if is_selected { 1.06 } else { 0.97 };
                let item_rect = Rect::from_center_size(
                    base_rect.center() + slide_offset,
                    base_rect.size() * (sel_scale * anim_scale),
                );
                if card_launch.active && card_launch.card_idx == i {
                    *out_launched_card_rect = Some(item_rect);
                }

                let resp = ui.allocate_rect(
                    item_rect,
                    if interactive { egui::Sense::click() } else { egui::Sense::hover() },
                );
                if interactive && resp.clicked() {
                    *selected_item = i;
                    audio.play_confirm();
                    *out_action = LibraryHubAction::SelectGameCard(i);
                }

                let painter = ui.painter_at(item_rect.expand(36.0));
                if is_selected {
                    let ripple_period = 2.4_f32;
                    for wave_i in 0..2 {
                        let p = ((elapsed_sec / ripple_period) + wave_i as f32 * 0.5) % 1.0;
                        let wave_ease = 1.0 - (1.0 - p).powi(2);
                        let expand = 3.0 + 20.0 * wave_ease;
                        let wave_alpha = ((1.0 - p).powi(2) * 0.50 * ease * 255.0).clamp(0.0, 255.0) as u8;
                        if wave_alpha > 2 {
                            let wave_rect = item_rect.expand(expand);
                            let wave_r = (16.0 + expand * 0.45).round().min(36.0) as u8;
                            painter.rect_stroke(
                                wave_rect,
                                CornerRadius::same(wave_r),
                                Stroke::new(2.2 - 1.2 * wave_ease, Color32::from_rgba_unmultiplied(0, 222, 255, wave_alpha)),
                                StrokeKind::Outside,
                            );
                        }
                    }

                    let breath = 0.5 + 0.5 * (elapsed_sec * 2.4).sin();
                    let flash = card_launch.flash_intensity(i);
                    let glow_rect = item_rect.expand(7.0 + 2.0 * breath + flash * 8.0);
                    let glow_alpha = ((54.0 + 18.0 * breath + flash * 125.0) * ease).clamp(0.0, 255.0) as u8;
                    painter.rect_filled(
                        glow_rect,
                        CornerRadius::same(20),
                        Color32::from_rgba_unmultiplied(
                            (flash * 120.0) as u8,
                            (215.0 + flash * 40.0).min(255.0) as u8,
                            255,
                            glow_alpha,
                        ),
                    );
                    painter.rect_stroke(
                        item_rect,
                        CornerRadius::same(16),
                        Stroke::new(
                            3.0 + flash * 2.0,
                            Self::mul_alpha(
                                Self::lerp_color(theme.ps_cyan, Color32::WHITE, flash * 0.85 + breath * 0.20),
                                ease,
                            ),
                        ),
                        StrokeKind::Outside,
                    );
                } else if interactive && resp.hovered() {
                    painter.rect_stroke(
                        item_rect,
                        CornerRadius::same(16),
                        Stroke::new(2.0, Color32::from_rgba_unmultiplied(255, 255, 255, (165.0 * ease) as u8)),
                        StrokeKind::Outside,
                    );
                }

                let default_cfg = GameConfig::default();
                let game_cfg = config.games.get(game.id).unwrap_or(&default_cfg);
                let link_ok = game.link_status(game_cfg, base_dir) == GameLinkStatus::Ready;
                let emu_ok = emulator_checks.get(i).map(|r| r.is_ok()).unwrap_or(false);
                let is_installed = link_ok && emu_ok;

                let cover_key = format!("{}_cover", game.id);
                let base_tint = if is_selected {
                    Color32::WHITE
                } else if is_installed {
                    Color32::from_rgba_unmultiplied(220, 226, 238, 230)
                } else {
                    Color32::from_rgba_unmultiplied(170, 180, 198, 195)
                };
                let tint = Self::mul_alpha(base_tint, ease);

                if let Some(tex) = textures.get(&cover_key) {
                    egui::Image::new(tex)
                        .fit_to_exact_size(item_rect.size())
                        .corner_radius(CornerRadius::same(16))
                        .tint(tint)
                        .paint_at(ui, item_rect);
                } else {
                    painter.rect_filled(item_rect, CornerRadius::same(16), Self::mul_alpha(Color32::from_rgb(18, 24, 40), ease));
                }

                // Bottom frosted gradient band inside the card with Title & Year
                let cap_h = (item_rect.height() * 0.23).clamp(36.0, 54.0);
                let cap_rect = Rect::from_min_max(
                    Pos2::new(item_rect.min.x, item_rect.max.y - cap_h),
                    item_rect.max,
                );
                painter.rect_filled(
                    cap_rect,
                    CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 16,
                        se: 16,
                    },
                    Self::mul_alpha(Color32::from_rgba_unmultiplied(6, 10, 20, if is_selected { 220 } else { 195 }), ease),
                );
                painter.text(
                    Pos2::new(cap_rect.min.x + 12.0, cap_rect.min.y + cap_h * 0.36),
                    egui::Align2::LEFT_CENTER,
                    game.title,
                    egui::FontId::proportional((item_rect.width() * 0.058).clamp(11.5, 15.5)),
                    Self::mul_alpha(Color32::WHITE, ease),
                );
                painter.text(
                    Pos2::new(cap_rect.min.x + 12.0, cap_rect.min.y + cap_h * 0.72),
                    egui::Align2::LEFT_CENTER,
                    format!("{} • {}", game.release_year, game.developer),
                    egui::FontId::proportional((item_rect.width() * 0.044).clamp(9.5, 12.0)),
                    Self::mul_alpha(if is_selected { theme.ps_cyan } else { Color32::from_rgb(170, 185, 208) }, ease),
                );

                // Top-left Platform Badge
                let badge_rect = Rect::from_min_size(
                    Pos2::new(item_rect.min.x + 10.0, item_rect.min.y + 10.0),
                    Vec2::new(48.0, 22.0),
                );
                painter.rect_filled(badge_rect, CornerRadius::same(4), Self::mul_alpha(game.platform.badge_color(), ease));
                painter.text(
                    badge_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    game.platform.badge_text(),
                    egui::FontId::proportional(11.5),
                    Self::mul_alpha(Color32::WHITE, ease),
                );

                // Top-right Installation / Readiness Pill
                let (pill_txt, pill_w, pill_fg, pill_bg) = if is_installed {
                    ("✓ YÜKLÜ", 72.0, Color32::from_rgb(0, 240, 150), Color32::from_rgba_unmultiplied(8, 36, 26, 225))
                } else if link_ok {
                    ("⚠ EMÜLATÖR", 96.0, theme.gold, Color32::from_rgba_unmultiplied(40, 28, 8, 225))
                } else {
                    ("+ EKLE", 68.0, theme.ps_cyan, Color32::from_rgba_unmultiplied(10, 24, 46, 225))
                };
                let pill_rect = Rect::from_min_size(
                    Pos2::new(item_rect.max.x - pill_w - 10.0, item_rect.min.y + 10.0),
                    Vec2::new(pill_w, 22.0),
                );
                painter.rect_filled(pill_rect, CornerRadius::same(4), Self::mul_alpha(pill_bg, ease));
                painter.rect_stroke(pill_rect, CornerRadius::same(4), Stroke::new(1.0, Self::mul_alpha(pill_fg, ease)), StrokeKind::Outside);
                painter.text(
                    pill_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    pill_txt,
                    egui::FontId::proportional(10.5),
                    Self::mul_alpha(pill_fg, ease),
                );

                // Selected Card Start / Select Action Strip right below the card
                if is_selected {
                    let bar_rect = Rect::from_min_size(
                        Pos2::new(item_rect.min.x + 8.0, item_rect.max.y + 8.0),
                        Vec2::new(item_rect.width() - 16.0, 28.0),
                    );
                    let bar_painter = ui.painter_at(bar_rect);
                    bar_painter.rect_filled(
                        bar_rect,
                        CornerRadius::same(7),
                        Self::mul_alpha(Color32::from_rgba_unmultiplied(8, 18, 36, 235), ease),
                    );
                    bar_painter.rect_stroke(
                        bar_rect,
                        CornerRadius::same(7),
                        Stroke::new(1.2, Self::mul_alpha(Color32::from_rgba_unmultiplied(0, 225, 255, 165), ease)),
                        StrokeKind::Inside,
                    );
                    let glyph_col = if glyphs.confirm_icon == "A" {
                        Color32::from_rgb(16, 210, 80)
                    } else if glyphs.confirm_icon == "✕" {
                        theme.ps_cyan
                    } else {
                        Color32::WHITE
                    };
                    let lbl = if is_installed { "Yüklü Durumu Gör" } else { "Oyunu Kur / Dosya Seç" };
                    bar_painter.text(
                        Pos2::new(bar_rect.center().x - 10.0, bar_rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        lbl,
                        egui::FontId::proportional(12.5),
                        Self::mul_alpha(Color32::WHITE, ease),
                    );
                    bar_painter.text(
                        Pos2::new(bar_rect.max.x - 18.0, bar_rect.center().y),
                        egui::Align2::CENTER_CENTER,
                        glyphs.confirm_icon,
                        egui::FontId::proportional(if glyphs.confirm_icon.len() > 1 { 10.5 } else { 13.5 }),
                        Self::mul_alpha(glyph_col, ease),
                    );
                }
            }
        });
    }

    /// Centered PS4-glass Game Library Setup Pop-up for linking a game file & checking its emulator/launcher.
    pub fn render_library_game_setup_modal(
        ctx: &egui::Context,
        game: &GameItem,
        game_cfg: &GameConfig,
        base_dir: &Path,
        textures: &TextureStore,
        emulator_check: &Result<String, (usize, String)>,
        focus_row: usize,
        focus_col: usize,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_action: &mut LibraryHubAction,
    ) {
        let content_rect = ctx.content_rect();
        egui::Area::new(egui::Id::new("gow_library_setup_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    content_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 8, 18, 185),
                );
                if ui.allocate_rect(content_rect, egui::Sense::click()).clicked() {
                    audio.play_back();
                    *out_action = LibraryHubAction::CloseModal;
                }
            });

        let modal_w = (content_rect.width() - 48.0).clamp(360.0, 650.0);
        egui::Window::new("gow_library_setup_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([modal_w, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(13, 19, 32, 250))
                    .stroke(Stroke::new(1.8, theme.ps_cyan))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                // 1. TOP SECTION: Small Logo + Game Metadata (Title, Year, Platform, Developer)
                ui.horizontal(|ui| {
                    let cover_key = format!("{}_cover", game.id);
                    if let Some(tex) = textures.get(&cover_key) {
                        ui.add(
                            egui::Image::new(tex)
                                .fit_to_exact_size(Vec2::new(92.0, 92.0))
                                .corner_radius(CornerRadius::same(10)),
                        );
                        ui.add_space(14.0);
                    }
                    ui.vertical(|ui| {
                        ui.label(
                            egui::RichText::new(game.title)
                                .font(egui::FontId::new(22.0, egui::FontFamily::Name("GodOfWar".into())))
                                .color(Color32::WHITE),
                        );
                        ui.label(
                            egui::RichText::new(game.subtitle)
                                .font(egui::FontId::proportional(12.0))
                                .color(theme.ps_cyan),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                egui::RichText::new(format!("🗓 {}", game.release_year))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold)
                                    .strong(),
                            );
                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                            ui.label(
                                egui::RichText::new(format!("🎮 {} ({})", game.platform.name(), game.platform.badge_text()))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(Color32::from_rgb(205, 225, 250))
                                    .strong(),
                            );
                            ui.label(egui::RichText::new("•").color(theme.text_muted));
                            ui.label(
                                egui::RichText::new(format!("🏢 {}", game.developer))
                                    .font(egui::FontId::proportional(12.5))
                                    .color(Color32::from_rgb(220, 228, 240)),
                            );
                        });
                    });
                });

                ui.add_space(14.0);

                // 2. MIDDLE SECTION: Game File / Folder Picker
                let link_status = game.link_status(game_cfg, base_dir);
                let has_path = !game_cfg.game_path.trim().is_empty();
                let expected_fmt = match game.id {
                    "gow1" | "gow2" => "PS2 Disk İmajı (.iso, .chd, .bin)",
                    "gow_coo" | "gow_gos" => "PSP Disk İmajı (.iso, .cso)",
                    "gow3" => "PS4 EBOOT.BIN veya CUSA01715 Klasörü",
                    "gow_a" => "PS3 Oyun Klasörü (PS3_GAME / PS3_DISC.SFB) veya ISO",
                    _ => "Oyun Dosyası",
                };

                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(18, 26, 42, 220))
                    .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(0, 195, 255, 70)))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("📁 OYUN DOSYASI SEÇİMİ")
                                    .font(egui::FontId::proportional(12.5))
                                    .color(theme.gold)
                                    .strong(),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(
                                    egui::RichText::new(format!("{} {}", link_status.icon(), link_status.text()))
                                        .font(egui::FontId::proportional(11.5))
                                        .color(link_status.color())
                                        .strong(),
                                );
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!("Beklenen Format: {}", expected_fmt))
                                .font(egui::FontId::proportional(11.5))
                                .color(theme.text_muted),
                        );
                        ui.add_space(6.0);

                        egui::Frame::canvas(ui.style())
                            .fill(Color32::from_rgba_unmultiplied(8, 12, 22, 235))
                            .stroke(Stroke::new(1.0, link_status.color()))
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(egui::Margin::symmetric(10, 7))
                            .show(ui, |ui| {
                                let p_lbl = if has_path {
                                    game_cfg.game_path.as_str()
                                } else {
                                    "Henüz oyun dosyası seçilmedi."
                                };
                                ui.label(
                                    egui::RichText::new(p_lbl)
                                        .monospace()
                                        .font(egui::FontId::monospace(11.5))
                                        .color(if has_path { Color32::WHITE } else { theme.text_muted }),
                                );
                            });

                        ui.add_space(10.0);
                        let browse_lbl = if game.id == "gow_a" {
                            "📂 Klasör / ISO Seç..."
                        } else if has_path {
                            "📂 Dosyayı Değiştir..."
                        } else {
                            "📂 Oyun Dosyası Seç..."
                        };
                        ui.horizontal_wrapped(|ui| {
                            let b0 = Self::render_focus_button(
                                ui,
                                browse_lbl,
                                Color32::from_rgb(0, 118, 222),
                                focus_row == 0 && focus_col == 0,
                                false,
                                Vec2::new(190.0, 34.0),
                                theme,
                            );
                            if b0.clicked() {
                                audio.play_confirm();
                                *out_action = LibraryHubAction::BrowseGame(game.id.to_string());
                            }

                            let mut next_col = 1;
                            if game.id == "gow3" {
                                let b_scan = Self::render_focus_button(
                                    ui,
                                    "🔍 Otomatik Tara",
                                    Color32::from_rgb(20, 128, 92),
                                    focus_row == 0 && focus_col == next_col,
                                    false,
                                    Vec2::new(150.0, 34.0),
                                    theme,
                                );
                                if b_scan.clicked() {
                                    audio.play_confirm();
                                    *out_action = LibraryHubAction::AutoScanGow3;
                                }
                                next_col += 1;
                            }

                            if has_path {
                                let b_clr = Self::render_focus_button(
                                    ui,
                                    "🗑️ Temizle",
                                    Color32::from_rgb(120, 34, 44),
                                    focus_row == 0 && focus_col == next_col,
                                    false,
                                    Vec2::new(120.0, 34.0),
                                    theme,
                                );
                                if b_clr.clicked() {
                                    audio.play_back();
                                    *out_action = LibraryHubAction::ResetGame(game.id.to_string());
                                }
                            }
                        });
                    });

                ui.add_space(12.0);

                // 3. BOTTOM SECTION: Emulator / Launcher Presence Check
                let req_idx_for_platform = match game.platform {
                    crate::game::Platform::PS2 => 0,
                    crate::game::Platform::PSP => 1,
                    crate::game::Platform::PS4 => 2,
                    crate::game::Platform::PS3 => 6,
                };
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(18, 26, 42, 220))
                    .stroke(Stroke::new(
                        1.0,
                        if emulator_check.is_ok() {
                            Color32::from_rgba_unmultiplied(0, 225, 140, 110)
                        } else {
                            Color32::from_rgba_unmultiplied(245, 120, 45, 150)
                        },
                    ))
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(egui::Margin::same(14))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("⚙ EMÜLATÖR / LAUNCHER KONTROLÜ")
                                .font(egui::FontId::proportional(12.5))
                                .color(theme.gold)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        match emulator_check {
                            Ok(tool_path) => {
                                ui.label(
                                    egui::RichText::new("✅ Emülatör / Launcher Sistemde Hazır")
                                        .font(egui::FontId::proportional(12.5))
                                        .color(Color32::from_rgb(0, 235, 145))
                                        .strong(),
                                );
                                ui.label(
                                    egui::RichText::new(tool_path)
                                        .monospace()
                                        .font(egui::FontId::monospace(11.0))
                                        .color(Color32::from_rgb(195, 215, 240)),
                                );
                            }
                            Err((_, err_msg)) => {
                                ui.label(
                                    egui::RichText::new(format!("⛔ {}", err_msg))
                                        .font(egui::FontId::proportional(12.0))
                                        .color(Color32::from_rgb(255, 125, 115)),
                                );
                            }
                        }
                    });

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    let (req_idx, req_lbl, req_fill) = match emulator_check {
                        Err((idx, _)) => (*idx, "📦 Gereksinimler Merkezini Aç (Kur / Seç)", Color32::from_rgb(188, 102, 16)),
                        Ok(_) => (req_idx_for_platform, "⚙ Emülatör / Launcher Ayarı", Color32::from_rgb(36, 52, 82)),
                    };
                    let b_req = Self::render_focus_button(
                        ui,
                        req_lbl,
                        req_fill,
                        focus_row == 1 && focus_col == 0,
                        false,
                        Vec2::new(280.0, 34.0),
                        theme,
                    );
                    if b_req.clicked() {
                        audio.play_confirm();
                        *out_action = LibraryHubAction::OpenRequirements(req_idx);
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let b_close = Self::render_focus_button(
                            ui,
                            &format!("{} {} Kapat", glyphs.cancel_icon, glyphs.cancel_label),
                            Color32::from_rgb(44, 54, 74),
                            focus_row == 1 && focus_col == 1,
                            false,
                            Vec2::new(135.0, 34.0),
                            theme,
                        );
                        if b_close.clicked() {
                            audio.play_back();
                            *out_action = LibraryHubAction::CloseModal;
                        }
                    });
                });
            });
    }

    /// Two-step PS4-style Factory Reset confirmation pop-ups:
    /// Step 1: Pre-reset checklist ("Devam" / "İptal")
    /// Step 2: Final destructive confirmation ("Sıfırla" / "İptal")
    pub fn render_factory_reset_confirm_modal(
        ctx: &egui::Context,
        step: &mut FactoryResetModalStep,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_execute_reset: &mut bool,
    ) {
        let (is_step2, focus_col) = match *step {
            FactoryResetModalStep::None => return,
            FactoryResetModalStep::Step1Checklist { focus_col } => (false, focus_col),
            FactoryResetModalStep::Step2FinalConfirm { focus_col } => (true, focus_col),
        };

        let content_rect = ctx.content_rect();
        egui::Area::new(egui::Id::new("gow_factory_reset_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    content_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 6, 14, 195),
                );
                let _ = ui.allocate_rect(content_rect, egui::Sense::click());
            });

        let accent = if is_step2 {
            Color32::from_rgb(245, 70, 82)
        } else {
            theme.gold
        };
        let modal_w = (content_rect.width() - 48.0).clamp(340.0, 580.0);

        egui::Window::new("gow_factory_reset_modal")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([modal_w, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(14, 18, 28, 252))
                    .stroke(Stroke::new(1.8, accent))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                if !is_step2 {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("📋").font(egui::FontId::proportional(24.0)));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Sıfırlama Öncesi Yapılması Gerekenler")
                                .font(egui::FontId::proportional(17.5))
                                .color(theme.gold)
                                .strong(),
                        );
                    });
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "Fabrika ayarlarına sıfırlamadan önce şu adımları kontrol edin:\n\n\
                            1. Kayıt (Save) veya derlenmiş Shader'larınızı kaybetmemek için Launcher Ayarlarından ZIP yedeği alabilirsiniz.\n\
                            2. Arka planda çalışan bir oyun veya emülatör varsa kapatın.\n\
                            3. Bu işlem oyun ISO/klasör dosyalarınızı diskten SİLMEZ; ancak launcher yapılandırması, bağlı yollar, tema ve kupa durumunu temizler.",
                        )
                        .font(egui::FontId::proportional(13.0))
                        .color(Color32::from_rgb(232, 238, 248)),
                    );
                } else {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("⚠️").font(egui::FontId::proportional(24.0)));
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Son Onay: Tüm Veriler Temizlenecek")
                                .font(egui::FontId::proportional(17.5))
                                .color(accent)
                                .strong(),
                        );
                    });
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new(
                            "Onayladığınızda tüm launcher verileri, önbellek, özel profil resmi/arka plan, kupa kayıtları ve ayarlar tamamen temizlenecektir.\n\n\
                            Launcher kapanmadan sıfırlanıp yeniden başlatılacak ve ilk açılıştaki kurulum ekranına dönecektir. Devam edilsin mi?",
                        )
                        .font(egui::FontId::proportional(13.0))
                        .color(Color32::from_rgb(240, 235, 238)),
                    );
                }

                ui.add_space(18.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let cancel_focused = focus_col == 1;
                    let cancel_btn = egui::Button::new(
                        egui::RichText::new(format!("İptal ({})", glyphs.cancel_icon))
                            .color(Color32::WHITE)
                            .strong(),
                    )
                    .fill(if cancel_focused { Color32::from_rgb(0, 118, 210) } else { Color32::from_rgb(38, 46, 62) })
                    .stroke(Stroke::new(if cancel_focused { 1.8 } else { 1.0 }, if cancel_focused { theme.ps_cyan } else { Color32::from_rgba_unmultiplied(255, 255, 255, 35) }))
                    .corner_radius(CornerRadius::same(6))
                    .min_size(Vec2::new(125.0, 34.0));
                    if ui.add(cancel_btn).clicked() {
                        audio.play_back();
                        *step = FactoryResetModalStep::None;
                    }

                    ui.add_space(10.0);
                    let action_focused = focus_col == 0;
                    let (act_label, act_fill, act_stroke) = if !is_step2 {
                        ("Devam Et ▶", Color32::from_rgb(175, 115, 22), theme.gold)
                    } else {
                        ("⚠ Sıfırla", Color32::from_rgb(178, 36, 46), accent)
                    };
                    let act_btn = egui::Button::new(egui::RichText::new(act_label).color(Color32::WHITE).strong())
                        .fill(if action_focused { act_fill } else { Color32::from_rgb(48, 36, 38) })
                        .stroke(Stroke::new(if action_focused { 2.0 } else { 1.0 }, act_stroke))
                        .corner_radius(CornerRadius::same(6))
                        .min_size(Vec2::new(135.0, 34.0));
                    if ui.add(act_btn).clicked() {
                        audio.play_confirm();
                        if !is_step2 {
                            *step = FactoryResetModalStep::Step2FinalConfirm { focus_col: 1 };
                        } else {
                            *step = FactoryResetModalStep::None;
                            *out_execute_reset = true;
                        }
                    }
                });
            });
    }

    /// Full-screen PS-console Factory Reset & Tapered Light-Bar Reboot Animation.
    /// Runs seamlessly in-process without closing the window before handing off to Boot Intro -> Initial Setup.
    pub fn render_factory_reset_sequence(ctx: &egui::Context, anim: &FactoryResetAnim) {
        if !anim.is_active() {
            return;
        }
        let content_rect = ctx.content_rect();
        egui::Area::new(egui::Id::new("gow_factory_reset_fullscreen"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                let _ = ui.allocate_rect(content_rect, egui::Sense::click_and_drag());
                let painter = ui.painter_at(content_rect);
                painter.rect_filled(content_rect, CornerRadius::ZERO, Color32::BLACK);
                let c = content_rect.center();

                match anim.phase {
                    FactoryResetPhase::Inactive | FactoryResetPhase::PreLineBlack | FactoryResetPhase::PostLineBlack => {}
                    FactoryResetPhase::Wiping => {
                        let pct = anim.wiping_percent();
                        painter.text(
                            Pos2::new(c.x, c.y - 26.0),
                            egui::Align2::CENTER_CENTER,
                            "Launcher Sıfırlanıyor, Lütfen bekleyin...",
                            egui::FontId::proportional(22.0),
                            Color32::from_rgb(235, 244, 255),
                        );

                        let bar_w = (content_rect.width() * 0.34).clamp(240.0, 440.0);
                        let bar_rect = Rect::from_center_size(Pos2::new(c.x, c.y + 10.0), Vec2::new(bar_w, 6.0));
                        painter.rect_filled(bar_rect, CornerRadius::same(3), Color32::from_rgb(26, 32, 44));
                        let fill_w = (bar_w * (pct as f32 / 100.0)).max(4.0);
                        let fill_rect = Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, 6.0));
                        painter.rect_filled(fill_rect, CornerRadius::same(3), Color32::from_rgb(0, 200, 255));

                        painter.text(
                            Pos2::new(c.x, c.y + 38.0),
                            egui::Align2::CENTER_CENTER,
                            format!("%{}", pct),
                            egui::FontId::monospace(18.0),
                            Color32::from_rgb(130, 232, 255),
                        );
                    }
                    FactoryResetPhase::Restarting => {
                        let u = (anim.timer / FactoryResetAnim::RESTARTING_SEC).clamp(0.0, 1.0);
                        let fade = if u < 0.25 {
                            u / 0.25
                        } else if u > 0.72 {
                            (1.0 - u) / 0.28
                        } else {
                            1.0
                        };
                        let alpha = (fade.clamp(0.0, 1.0) * 255.0) as u8;
                        painter.text(
                            c,
                            egui::Align2::CENTER_CENTER,
                            "Yeniden Başlatılıyor...",
                            egui::FontId::proportional(24.0),
                            Color32::from_rgba_unmultiplied(230, 242, 255, alpha),
                        );
                    }
                    FactoryResetPhase::LightBarLine => {
                        let t = anim.timer;
                        let target_half_len = (content_rect.width() * 0.24).clamp(150.0, 320.0);

                        // Global fade-out at end of sequence
                        let global_alpha = if t > FactoryResetAnim::LINE_SWEEPS_END_SEC {
                            let u = ((t - FactoryResetAnim::LINE_SWEEPS_END_SEC)
                                / (FactoryResetAnim::LINE_FADE_END_SEC - FactoryResetAnim::LINE_SWEEPS_END_SEC))
                                .clamp(0.0, 1.0);
                            1.0 - (u * u * (3.0 - 2.0 * u))
                        } else {
                            1.0
                        };

                        if t < FactoryResetAnim::LINE_DOT_END_SEC {
                            // 1. Center glowing point emerges and pulses brightly
                            let u = (t / FactoryResetAnim::LINE_DOT_END_SEC).clamp(0.0, 1.0);
                            let ease = u * u * (3.0 - 2.0 * u);
                            painter.circle_filled(
                                c,
                                18.0 * ease,
                                Color32::from_rgba_unmultiplied(0, 195, 255, (55.0 * ease) as u8),
                            );
                            painter.circle_filled(
                                c,
                                8.0 * ease,
                                Color32::from_rgba_unmultiplied(120, 238, 255, (140.0 * ease) as u8),
                            );
                            painter.circle_filled(
                                c,
                                3.2 * (0.4 + 0.6 * ease),
                                Color32::from_rgba_unmultiplied(245, 252, 255, (255.0 * ease) as u8),
                            );
                        } else {
                            // 2. Smoothly expand from center point -> sleek tapered glowing line,
                            //    followed by 5 smooth left-to-right light shimmer sweeps!
                            let half_len = if t < FactoryResetAnim::LINE_EXPAND_END_SEC {
                                let u = ((t - FactoryResetAnim::LINE_DOT_END_SEC)
                                    / (FactoryResetAnim::LINE_EXPAND_END_SEC - FactoryResetAnim::LINE_DOT_END_SEC))
                                    .clamp(0.0, 1.0);
                                let ease = 1.0 - (1.0 - u).powi(3);
                                4.0 + (target_half_len - 4.0) * ease
                            } else {
                                target_half_len
                            };

                            // Active traveling sweep pulse (-1.15 .. +1.15 in normalized [-1, 1] x coordinates)
                            let mut sweep_norm_x: Option<f32> = None;
                            if t >= FactoryResetAnim::LINE_EXPAND_END_SEC && t < FactoryResetAnim::LINE_SWEEPS_END_SEC {
                                let sweep_elapsed = t - FactoryResetAnim::LINE_EXPAND_END_SEC;
                                let local_u = (sweep_elapsed % FactoryResetAnim::SWEEP_EACH_SEC)
                                    / FactoryResetAnim::SWEEP_EACH_SEC;
                                let eased_x = local_u * local_u * (3.0 - 2.0 * local_u);
                                sweep_norm_x = Some(-1.18 + 2.36 * eased_x);
                            }

                            // Draw tapered horizontal ribbon with fine sub-segments so tips taper smoothly to sharp points
                            let steps = 72_usize;
                            for s in 0..steps {
                                let u0 = (s as f32 / steps as f32) * 2.0 - 1.0;
                                let u1 = ((s + 1) as f32 / steps as f32) * 2.0 - 1.0;
                                let u_mid = 0.5 * (u0 + u1);

                                // Taper profile: 1.0 in center, razor-sharp 0.0 at left (-1) and right (+1) tips
                                let profile = (1.0 - u_mid * u_mid).max(0.0).powf(1.35);
                                if profile <= 0.002 {
                                    continue;
                                }

                                let x0 = c.x + u0 * half_len;
                                let x1 = c.x + u1 * half_len;

                                let pulse = if let Some(sx) = sweep_norm_x {
                                    let dist = (u_mid - sx) / 0.16;
                                    (-dist * dist).exp()
                                } else {
                                    0.0
                                };

                                // Outer cyan halo
                                let halo_w = (10.0 * profile + 12.0 * pulse * profile).max(0.5);
                                let halo_a = ((42.0 * profile + 130.0 * pulse * profile) * global_alpha).clamp(0.0, 255.0) as u8;
                                if halo_a > 1 {
                                    painter.line_segment(
                                        [Pos2::new(x0, c.y), Pos2::new(x1, c.y)],
                                        Stroke::new(halo_w, Color32::from_rgba_unmultiplied(0, 195, 255, halo_a)),
                                    );
                                }

                                // Bright crisp tapered core
                                let core_w = (3.4 * profile + 2.4 * pulse * profile).max(0.4);
                                let core_r = (130.0 + 125.0 * pulse).clamp(0.0, 255.0) as u8;
                                let core_g = (225.0 + 30.0 * pulse).clamp(0.0, 255.0) as u8;
                                let core_a = ((185.0 * profile + 70.0 * pulse) * global_alpha).clamp(0.0, 255.0) as u8;
                                if core_a > 1 {
                                    painter.line_segment(
                                        [Pos2::new(x0, c.y), Pos2::new(x1, c.y)],
                                        Stroke::new(core_w, Color32::from_rgba_unmultiplied(core_r, core_g, 255, core_a)),
                                    );
                                }
                            }
                        }
                    }
                }
            });
    }

    /// First-Time Initial Setup Wizard shown after Boot Intro whenever `config.first_run_completed` is false.
    /// Closing before completion leaves `first_run_completed = false` so setup restarts from Step 0 next launch.
    pub fn render_initial_setup_wizard(
        ctx: &egui::Context,
        screen_rect: Rect,
        wizard: &mut InitialSetupWizardState,
        config: &mut LauncherConfig,
        hardware: &HardwareProfile,
        textures: &TextureStore,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
        out_action: &mut InitialSetupAction,
    ) {
        if !wizard.active {
            return;
        }

        let card_w = (screen_rect.width() - 64.0).clamp(500.0, 760.0);
        egui::Area::new(egui::Id::new("gow_oobe_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    screen_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(4, 10, 24, 125),
                );
            });

        egui::Window::new("gow_initial_setup_wizard")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .fixed_size([card_w, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(12, 18, 34, 246))
                    .stroke(Stroke::new(1.8, theme.ps_cyan))
                    .corner_radius(CornerRadius::same(14))
                    .inner_margin(egui::Margin::same(24)),
            )
            .show(ctx, |ui| {
                let step_titles = [
                    "1 / 4  •  Hesap Oluşturma",
                    "2 / 4  •  Tema ve Efekt Seçimi",
                    "3 / 4  •  Ekran Modu & Yenileme Hızı (Hz)",
                    "4 / 4  •  Temel Sistem Ayarları",
                ];
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("HOŞ GELDİNİZ — İLK KURULUM")
                            .font(egui::FontId::new(20.0, egui::FontFamily::Name("GodOfWar".into())))
                            .color(theme.gold),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(step_titles[wizard.step.min(3)])
                                .font(egui::FontId::proportional(12.5))
                                .color(theme.ps_cyan)
                                .strong(),
                        );
                    });
                });
                ui.add_space(6.0);
                // Progress pills
                ui.horizontal(|ui| {
                    let pill_w = ((card_w - 64.0) / 4.0).max(60.0);
                    for s in 0..4 {
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(pill_w, 5.0), egui::Sense::hover());
                        let col = if s <= wizard.step {
                            theme.ps_cyan
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 32)
                        };
                        ui.painter().rect_filled(rect, CornerRadius::same(2), col);
                        if s < 3 {
                            ui.add_space(4.0);
                        }
                    }
                });

                ui.add_space(16.0);

                match wizard.step {
                    0 => {
                        // STEP 0: Account Creation (Username + Profile Picture)
                        ui.label(
                            egui::RichText::new("Kullanıcı adınızı belirleyin ve profil resminizi seçin:")
                                .font(egui::FontId::proportional(13.5))
                                .color(Color32::from_rgb(225, 234, 248)),
                        );
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let avatar_size = Vec2::new(82.0, 82.0);
                            let (av_rect, _) = ui.allocate_exact_size(avatar_size, egui::Sense::hover());
                            if let Some(tex) = textures.get("kratos_avatar") {
                                egui::Image::new(tex)
                                    .fit_to_exact_size(avatar_size)
                                    .corner_radius(CornerRadius::same(41))
                                    .paint_at(ui, av_rect);
                            } else {
                                ui.painter().circle_filled(av_rect.center(), 40.0, Color32::from_rgb(22, 42, 80));
                            }
                            ui.painter().circle_stroke(av_rect.center(), 41.0, Stroke::new(2.0, theme.ps_cyan));

                            ui.add_space(16.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new("Kullanıcı Adı:").color(theme.gold).strong());
                                ui.add_space(4.0);
                                let te = egui::TextEdit::singleline(&mut config.user_profile_name)
                                    .desired_width(280.0)
                                    .char_limit(24)
                                    .hint_text("Örn: ScreamAngel / Kratos");
                                ui.add(te);

                                ui.add_space(10.0);
                                ui.horizontal_wrapped(|ui| {
                                    let b_av = Self::render_focus_button(
                                        ui,
                                        "🖼️ Profil Resmi Seç...",
                                        Color32::from_rgb(0, 120, 215),
                                        wizard.focus_idx == 0 && wizard.focus_col == 0,
                                        false,
                                        Vec2::new(175.0, 32.0),
                                        theme,
                                    );
                                    if b_av.clicked() {
                                        audio.play_confirm();
                                        *out_action = InitialSetupAction::PickAvatar;
                                    }

                                    if !config.user_avatar_path.trim().is_empty() {
                                        let b_rst = Self::render_focus_button(
                                            ui,
                                            "↺ Varsayılan Avatar",
                                            Color32::from_rgb(65, 52, 62),
                                            wizard.focus_idx == 0 && wizard.focus_col == 1,
                                            false,
                                            Vec2::new(150.0, 32.0),
                                            theme,
                                        );
                                        if b_rst.clicked() {
                                            audio.play_back();
                                            *out_action = InitialSetupAction::ResetAvatar;
                                        }
                                    }
                                });
                            });
                        });
                    }
                    1 => {
                        // STEP 1: Theme Preset & Visual Effects (updates live background behind wizard!)
                        ui.label(
                            egui::RichText::new("Launcher arka plan temasını ve görsel efektleri seçin (arka planda canlı önizlenir):")
                                .font(egui::FontId::proportional(13.0))
                                .color(Color32::from_rgb(225, 234, 248)),
                        );
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            for (idx, &(id, label, rgb, _)) in crate::config::BackgroundThemeConfig::PRESETS.iter().enumerate() {
                                let is_sel = config.background_theme.color_preset == id;
                                let is_foc = wizard.focus_idx == 0 && wizard.focus_col == idx;
                                let swatch = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                                let b = Self::render_focus_button(
                                    ui,
                                    label,
                                    if is_sel { Color32::from_rgb(0, 122, 224) } else { swatch },
                                    is_foc,
                                    is_sel,
                                    Vec2::new(135.0, 34.0),
                                    theme,
                                );
                                if b.clicked() {
                                    audio.play_confirm();
                                    config.background_theme.color_preset = id.to_string();
                                }
                            }
                        });
                        ui.add_space(12.0);
                        if Self::render_focus_toggle_row(
                            ui,
                            "Dalga Efektleri",
                            "Ana sistem arka planındaki akıcı dalga şeritlerini açar/kapatır.",
                            &mut config.background_theme.normal_waves_enabled,
                            wizard.focus_idx == 1,
                        ) {
                            audio.play_confirm();
                        }
                        if Self::render_focus_toggle_row(
                            ui,
                            "PS Logo / Sembol Efektleri (✕ ○ △ □)",
                            "Süzülen PlayStation sembolü efektlerini açar/kapatır.",
                            &mut config.background_theme.normal_ps_symbols_enabled,
                            wizard.focus_idx == 2,
                        ) {
                            audio.play_confirm();
                        }
                    }
                    2 => {
                        // STEP 2: Display Mode & Refresh Rate (Hz)
                        ui.label(
                            egui::RichText::new("Ekran modunu ve monitörünüzle uyumlu yenileme hızını (Hz) seçin:")
                                .font(egui::FontId::proportional(13.0))
                                .color(Color32::from_rgb(225, 234, 248)),
                        );
                        ui.add_space(10.0);
                        ui.label(egui::RichText::new("Görüntüleme Modu:").color(theme.gold).strong());
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let b_win = Self::render_focus_button(
                                ui,
                                "Pencereli (1280x720)",
                                if config.display_mode != "Tam Ekran" { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(36, 44, 62) },
                                wizard.focus_idx == 0 && wizard.focus_col == 0,
                                config.display_mode != "Tam Ekran",
                                Vec2::new(190.0, 34.0),
                                theme,
                            );
                            if b_win.clicked() {
                                audio.play_confirm();
                                *out_action = InitialSetupAction::SetDisplayMode("Pencereli".to_string());
                            }

                            let b_fs = Self::render_focus_button(
                                ui,
                                "Tam Ekran (Önerilen)",
                                if config.display_mode == "Tam Ekran" { Color32::from_rgb(0, 120, 220) } else { Color32::from_rgb(36, 44, 62) },
                                wizard.focus_idx == 0 && wizard.focus_col == 1,
                                config.display_mode == "Tam Ekran",
                                Vec2::new(190.0, 34.0),
                                theme,
                            );
                            if b_fs.clicked() {
                                audio.play_confirm();
                                *out_action = InitialSetupAction::SetDisplayMode("Tam Ekran".to_string());
                            }
                        });

                        ui.add_space(12.0);
                        let detected_hz = hardware.refresh_rate_hz.max(60);
                        let active_hz = config.effective_refresh_hz(detected_hz);
                        ui.label(
                            egui::RichText::new(format!("Yenileme Hızı (Algılanan Monitör: {} Hz):", detected_hz))
                                .color(theme.gold)
                                .strong(),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let opts = LauncherConfig::available_refresh_options(detected_hz);
                            for (col_i, &(hz, unlocked)) in opts.iter().enumerate() {
                                let is_sel = unlocked && active_hz == hz;
                                let lbl = if unlocked { format!("{} Hz", hz) } else { format!("🔒 {} Hz", hz) };
                                let b = Self::render_focus_button(
                                    ui,
                                    &lbl,
                                    if !unlocked {
                                        Color32::from_rgb(24, 28, 38)
                                    } else if is_sel {
                                        Color32::from_rgb(0, 125, 225)
                                    } else {
                                        Color32::from_rgb(36, 44, 62)
                                    },
                                    wizard.focus_idx == 1 && wizard.focus_col == col_i,
                                    is_sel,
                                    Vec2::new(92.0, 32.0),
                                    theme,
                                );
                                if b.clicked() {
                                    if unlocked {
                                        audio.play_confirm();
                                        config.target_refresh_hz = hz;
                                    } else {
                                        audio.play_back();
                                    }
                                }
                            }
                        });
                    }
                    _ => {
                        // STEP 3: Basic System Preferences
                        ui.label(
                            egui::RichText::new("Temel ses ve sistem davranışlarını seçip kurulumu tamamlayın:")
                                .font(egui::FontId::proportional(13.0))
                                .color(Color32::from_rgb(225, 234, 248)),
                        );
                        ui.add_space(10.0);
                        if Self::render_focus_toggle_row(
                            ui,
                            "Menü Ses Efektleri",
                            "Gezinme ve seçim ses efektlerini açar/kapatır.",
                            &mut config.sound_effects_enabled,
                            wizard.focus_idx == 0,
                        ) {
                            audio.sfx_enabled = config.sound_effects_enabled;
                            audio.play_confirm();
                        }
                        if Self::render_focus_toggle_row(
                            ui,
                            "Oyun & Sistem Arka Plan Müziği",
                            "Seçili oyunun temasına uygun müziği çalar.",
                            &mut config.music_enabled,
                            wizard.focus_idx == 1,
                        ) {
                            audio.set_music_enabled(config.music_enabled);
                            audio.play_confirm();
                        }
                        if Self::render_focus_toggle_row(
                            ui,
                            "Doğrudan Çıkış (Onay Sormadan)",
                            "Kapalıyken ana ekranda ESC / ○ / B'ye basınca çıkış onayı sorulur.",
                            &mut config.direct_exit_enabled,
                            wizard.focus_idx == 2,
                        ) {
                            audio.play_confirm();
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Varsayılan Oyun Sıralaması:").color(theme.gold).strong());
                            ui.add_space(8.0);
                            let sort_btn = Self::render_focus_button(
                                ui,
                                &format!("🔀 {}", config.game_sort_mode.label()),
                                Color32::from_rgb(32, 46, 76),
                                wizard.focus_idx == 3,
                                false,
                                Vec2::new(190.0, 32.0),
                                theme,
                            );
                            if sort_btn.clicked() {
                                audio.play_nav();
                                config.game_sort_mode = config.game_sort_mode.next();
                            }
                        });
                    }
                }

                ui.add_space(18.0);
                ui.separator();
                ui.add_space(10.0);

                // Bottom navigation bar inside wizard
                let nav_row_idx = match wizard.step {
                    0 => 1,
                    1 => 3,
                    2 => 2,
                    _ => 4,
                };
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!("Kurulum bitirilmeden kapatılırsa baştan başlar  •  ▲/▼ ◄/►: Gezin  •  {}: Seç", glyphs.confirm_icon))
                            .font(egui::FontId::proportional(11.0))
                            .color(theme.text_muted),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let is_last = wizard.step >= 3;
                        let next_col = if wizard.step > 0 { 1 } else { 0 };
                        let next_lbl = if is_last { "🚀 Kurulumu Tamamla" } else { "İleri ▶" };
                        let b_next = Self::render_focus_button(
                            ui,
                            next_lbl,
                            if is_last { Color32::from_rgb(16, 152, 108) } else { Color32::from_rgb(0, 122, 224) },
                            wizard.focus_idx == nav_row_idx && wizard.focus_col == next_col,
                            is_last,
                            Vec2::new(if is_last { 190.0 } else { 125.0 }, 34.0),
                            theme,
                        );
                        if b_next.clicked() {
                            audio.play_confirm();
                            if is_last {
                                *out_action = InitialSetupAction::Complete;
                            } else {
                                wizard.step += 1;
                                wizard.focus_idx = 0;
                                wizard.focus_col = 0;
                            }
                        }

                        if wizard.step > 0 {
                            ui.add_space(8.0);
                            let b_prev = Self::render_focus_button(
                                ui,
                                "◀ Geri",
                                Color32::from_rgb(42, 50, 68),
                                wizard.focus_idx == nav_row_idx && wizard.focus_col == 0,
                                false,
                                Vec2::new(110.0, 34.0),
                                theme,
                            );
                            if b_prev.clicked() {
                                audio.play_back();
                                wizard.step -= 1;
                                wizard.focus_idx = 0;
                                wizard.focus_col = 0;
                            }
                        }
                    });
                });
            });
    }

    /// Fast, punchy, skippable PS4 Home Tour shown right after First-Time Setup completes.
    pub fn render_home_tour_overlay(
        ctx: &egui::Context,
        screen_rect: Rect,
        tour: &mut HomeTourState,
        audio: &mut AudioEngine,
        theme: &Ps4Theme,
        glyphs: &crate::gamepad::PromptGlyphs,
    ) {
        if !tour.active {
            return;
        }

        egui::Area::new(egui::Id::new("gow_home_tour_backdrop"))
            .fixed_pos(Pos2::ZERO)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.painter().rect_filled(
                    screen_rect,
                    CornerRadius::ZERO,
                    Color32::from_rgba_unmultiplied(2, 6, 16, 138),
                );
                let _ = ui.allocate_rect(screen_rect, egui::Sense::click());
            });

        let steps = [
            (
                "📚 1/4 — Kütüphane (Oyun Ekleme)",
                "Ana menüde sadece kurulu oyunlar görünür. Oyunlarınızı tek tek ya da 'Klasörden Toplu Tara' ile ana menüye eklemek için en sondaki Kütüphane kartına girin.",
            ),
            (
                "📦 2/4 — Gereksinimler Merkezi",
                "PCSX2, PPSSPP, RPCS3 ve GoW III motorunu buradan indirip kurabilir veya sisteminizde hazır olan .exe / ikili dosyayı doğrudan seçebilirsiniz.",
            ),
            (
                "⚙️ 3/4 — BİOS & Launcher Ayarları",
                "PS2 BIOS & PS3 yazılımını 'BİOS & Firmware' kartından; tema, Hz, kontrolcü ve tek tıkla Save/Shader ZIP yedeklerini 'Launcher Ayarları'ndan yönetebilirsiniz.",
            ),
            (
                "🎮 4/4 — Üst Panel & Game Hub",
                "Ana ekranda Yukarı tuşuyla Profil/Kupa paneline, eklediğiniz bir oyunun üzerinde Aşağı tuşuyla Game Hub ve mod ayarlarına hızla erişebilirsiniz.",
            ),
        ];
        let (title, body) = steps[tour.step.min(steps.len() - 1)];
        let is_last = tour.step + 1 >= steps.len();
        let card_w = (screen_rect.width() - 64.0).clamp(380.0, 590.0);

        egui::Window::new("gow_home_tour_card")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Tooltip)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -56.0])
            .fixed_size([card_w, 0.0])
            .frame(
                egui::Frame::new()
                    .fill(Color32::from_rgba_unmultiplied(11, 18, 34, 248))
                    .stroke(Stroke::new(1.8, theme.gold))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(title)
                            .font(egui::FontId::proportional(16.0))
                            .color(theme.gold)
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let skip_btn = Self::render_focus_button(
                            ui,
                            &format!("⏭ Eğitimi Atla ({})", glyphs.cancel_icon),
                            Color32::from_rgb(48, 54, 72),
                            tour.focus_col == 1,
                            false,
                            Vec2::new(150.0, 28.0),
                            theme,
                        );
                        if skip_btn.clicked() {
                            audio.play_back();
                            tour.active = false;
                        }
                    });
                });
                ui.add_space(8.0);
                ui.label(
                    egui::RichText::new(body)
                        .font(egui::FontId::proportional(13.0))
                        .color(Color32::from_rgb(232, 240, 250)),
                );
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    if tour.step > 0 {
                        let back_btn = Self::render_focus_button(
                            ui,
                            "◀ Geri",
                            Color32::from_rgb(38, 46, 66),
                            tour.focus_col == 0,
                            false,
                            Vec2::new(96.0, 32.0),
                            theme,
                        );
                        if back_btn.clicked() {
                            audio.play_nav();
                            tour.step -= 1;
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let next_lbl = if is_last { "✓ Anladım, Başlayalım!" } else { "Hızlı İleri ▶" };
                        let next_btn = Self::render_focus_button(
                            ui,
                            next_lbl,
                            if is_last { Color32::from_rgb(16, 150, 108) } else { Color32::from_rgb(0, 122, 224) },
                            tour.focus_col == 2,
                            is_last,
                            Vec2::new(if is_last { 185.0 } else { 130.0 }, 32.0),
                            theme,
                        );
                        if next_btn.clicked() {
                            audio.play_confirm();
                            if is_last {
                                tour.active = false;
                            } else {
                                tour.step += 1;
                            }
                        }
                    });
                });
            });
    }
}
