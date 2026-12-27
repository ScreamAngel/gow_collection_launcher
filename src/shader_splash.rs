use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, Vec2};
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct ShaderSplashState {
    pub is_active: bool,
    pub start_time: Instant,
    pub countdown_duration: f32,
    pub status_text: String,
}

impl ShaderSplashState {
    pub fn new() -> Self {
        Self {
            is_active: false,
            start_time: Instant::now(),
            countdown_duration: 3.0,
            status_text: "Oyun motoru hazırlanıyor...".into(),
        }
    }

    #[allow(dead_code)]
    pub fn start(&mut self, _ignored: u32) {
        self.is_active = true;
        self.start_time = Instant::now();
        self.countdown_duration = 3.0;
        self.status_text = "Oyun motoru ve grafik katmanı başlatılıyor...".into();
    }

    pub fn update(&mut self, _dt: f32) {
        if !self.is_active {
            return;
        }

        if self.start_time.elapsed().as_secs_f32() >= self.countdown_duration {
            self.is_active = false;
        }
    }

    pub fn is_complete(&self) -> bool {
        self.start_time.elapsed().as_secs_f32() >= self.countdown_duration
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum SplashAction {
    None,
    LaunchNow,
    Cancel,
}

pub struct ShaderSplashOverlay;

impl ShaderSplashOverlay {
    pub fn render(
        ui: &mut egui::Ui,
        state: &mut ShaderSplashState,
        textures: &crate::textures::TextureStore,
    ) -> SplashAction {
        if !state.is_active {
            return SplashAction::None;
        }

        let screen_rect = ui.max_rect();
        ui.ctx().request_repaint();
        // Absorb pointer clicks/scrolls so underlying dashboard widgets cannot be clicked through splash
        let _ = ui.interact(screen_rect, ui.id().with("shader_splash_blocker"), egui::Sense::click_and_drag());
        let painter = ui.painter();
        let elapsed = state.start_time.elapsed().as_secs_f32();

        // 1. Pure dark backdrop
        painter.rect_filled(screen_rect, CornerRadius::ZERO, Color32::from_rgb(10, 8, 12));

        // 2. Full cinematic artwork of God of War 3 (Smooth GPU UV zoom, zero pixel-snapping)
        if let Some(tex) = textures.get("gow3_bg") {
            let zoom = 1.0 + (elapsed * 0.006).min(0.035);
            crate::ps4_ui::Ps4Dashboard::paint_smooth_zoomed_background(
                painter,
                screen_rect,
                tex,
                zoom,
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            );
        }

        // 3. Dark cinematic gradient overlay for high contrast
        painter.rect_filled(
            screen_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(6, 8, 12, 130),
        );

        // 4. Subtle Vignette edges
        let bottom_gradient_h = (screen_rect.height() * 0.35).min(260.0);
        let bottom_rect = Rect::from_min_max(
            Pos2::new(screen_rect.min.x, screen_rect.max.y - bottom_gradient_h),
            screen_rect.max,
        );
        painter.rect_filled(
            bottom_rect,
            CornerRadius::ZERO,
            Color32::from_rgba_unmultiplied(0, 0, 0, 180),
        );

        // 5. Game Title & Subtitle in bottom-center
        let center = screen_rect.center();
        let title_y = screen_rect.max.y - 150.0;

        painter.text(
            Pos2::new(center.x, title_y),
            egui::Align2::CENTER_CENTER,
            "GOD OF WAR III REMASTERED",
            egui::FontId::new(32.0, egui::FontFamily::Name("GodOfWar".into())),
            Color32::from_rgb(255, 255, 255),
        );

        painter.text(
            Pos2::new(center.x, title_y + 30.0),
            egui::Align2::CENTER_CENTER,
            &state.status_text,
            egui::FontId::proportional(14.0),
            Color32::from_rgb(180, 210, 240),
        );

        // 6. Action Bar at the bottom with prominent Cancel button
        let btn_w = 260.0;
        let btn_h = 44.0;
        let cancel_rect = Rect::from_center_size(
            Pos2::new(center.x, screen_rect.max.y - 50.0),
            Vec2::new(btn_w, btn_h),
        );

        let mut action = SplashAction::None;

        let cancel_btn = egui::Button::new(
            egui::RichText::new(" ✕  Başlatmayı İptal Et (Esc) ")
                .color(Color32::WHITE)
                .font(egui::FontId::proportional(14.0))
                .strong(),
        )
        .fill(Color32::from_rgba_unmultiplied(40, 42, 54, 230))
        .stroke(Stroke::new(1.2, Color32::from_rgba_unmultiplied(255, 255, 255, 45)))
        .corner_radius(CornerRadius::same(8));

        if ui.put(cancel_rect, cancel_btn).clicked() {
            state.is_active = false;
            action = SplashAction::Cancel;
        }

        // Also check if user pressed Escape to cancel
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            state.is_active = false;
            action = SplashAction::Cancel;
        }

        action
    }
}
