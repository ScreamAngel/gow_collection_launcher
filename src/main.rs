#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod audio;
pub mod bios_firmware_manager;
mod config;
mod dependency_manager;
mod discord_rpc;
mod game;
pub mod game_music;
pub mod gamepad;
mod gow3_config;
pub mod gow3_importer;
mod hardware;
mod logger;
mod mod_manager;
pub mod param_sfo;
mod pcsx2_config;
pub mod platform;
pub mod ppsspp_config;
mod ps4_ui;
pub mod rpcs3_config;
pub mod save_backup;
mod scanner;
mod shader_splash;
mod textures;
pub mod trophy;

use app::LauncherHubApp;
use eframe::egui;
use std::path::{Path, PathBuf};

fn main() -> eframe::Result<()> {
    // Determine base_dir
    let base_dir = if let Ok(appimage) = std::env::var("APPIMAGE") {
        PathBuf::from(appimage).parent().unwrap_or(&PathBuf::from(".")).to_path_buf()
    } else if let Ok(exe_path) = std::env::current_exe() {
        let exe_dir = exe_path.parent().unwrap_or(&PathBuf::from(".")).to_path_buf();
        let cur = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        if cur.ends_with("GOW-Genel-launcher") {
            cur
        } else if exe_dir.ends_with("target/release") || exe_dir.ends_with("target/debug") {
            cur
        } else {
            exe_dir
        }
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    };

    // Initialize robust logger and panic hook
    logger::init_logging(&base_dir);
    log_info!("Antigravity GOW Collection Hub Engine başlatılıyor...");

    let initial_config = config::LauncherConfig::load(&base_dir);
    let is_fullscreen = initial_config.display_mode == "Tam Ekran";

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("God of War Collection")
        .with_min_inner_size([1024.0, 576.0])
        .with_resizable(true)
        .with_fullscreen(is_fullscreen);

    #[cfg(not(target_os = "windows"))]
    {
        viewport = viewport
            .with_decorations(!is_fullscreen)
            .with_maximized(is_fullscreen);
    }

    #[cfg(target_os = "windows")]
    if !is_fullscreen {
        viewport = viewport
            .with_decorations(true)
            .with_maximized(false);
    }

    if !is_fullscreen {
        viewport = viewport.with_inner_size([1280.0, 720.0]);
    }

    if let Some(icon) = load_window_icon(&base_dir) {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let base_dir_clone = base_dir.clone();
    eframe::run_native(
        "God of War Collection",
        native_options,
        Box::new(move |cc| {
            egui_extras::install_image_loaders(&cc.egui_ctx);

            let mut fonts = egui::FontDefinitions::default();

            // Load DejaVuSans for full Unicode & PlayStation geometric symbols (✕, △, ○, □, etc.)
            let dejavu_path = base_dir_clone.join("assets/fonts/DejaVuSans.ttf");
            if dejavu_path.exists() {
                if let Ok(bytes) = std::fs::read(&dejavu_path) {
                    fonts.font_data.insert(
                        "DejaVuSans".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(bytes)),
                    );
                    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                        prop.insert(0, "DejaVuSans".to_owned());
                    }
                }
            }

            // Register God of War Spartan Font with safe fallback
            let font_path = base_dir_clone.join("assets/fonts/godofwar.ttf");
            let mut gow_loaded = false;
            if font_path.exists() {
                if let Ok(font_bytes) = std::fs::read(&font_path) {
                    fonts.font_data.insert(
                        "GodOfWar".to_owned(),
                        std::sync::Arc::new(egui::FontData::from_owned(font_bytes)),
                    );
                    gow_loaded = true;
                }
            }

            let mut family_chain = Vec::new();
            if gow_loaded {
                family_chain.push("GodOfWar".to_owned());
            }
            if fonts.font_data.contains_key("DejaVuSans") {
                family_chain.push("DejaVuSans".to_owned());
            }
            if let Some(prop) = fonts.families.get(&egui::FontFamily::Proportional) {
                for f in prop {
                    if !family_chain.contains(f) {
                        family_chain.push(f.clone());
                    }
                }
            }
            fonts.families.insert(
                egui::FontFamily::Name("GodOfWar".into()),
                family_chain,
            );
            cc.egui_ctx.set_fonts(fonts);

            Ok(Box::new(LauncherHubApp::new(cc, base_dir_clone)))
        }),
    )
}

fn load_window_icon(base_dir: &Path) -> Option<egui::IconData> {
    let icon_candidates = [
        base_dir.join("assets/covers/gow3_cover.png"),
        base_dir.join("../gow3.png"),
        base_dir.join("assets/ui/ps_logo.png"),
    ];

    for path in &icon_candidates {
        if path.exists() {
            if let Ok(img) = image::open(path) {
                let rgba = img.to_rgba8();
                let (width, height) = rgba.dimensions();
                return Some(egui::IconData {
                    rgba: rgba.into_raw(),
                    width,
                    height,
                });
            }
        }
    }
    None
}
