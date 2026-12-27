use eframe::egui::{ColorImage, Context, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode};
use std::collections::HashMap;
use std::path::Path;

pub struct TextureStore {
    textures: HashMap<String, TextureHandle>,
}

impl TextureStore {
    pub fn new(ctx: &Context, base_dir: &Path) -> Self {
        let mut store = Self {
            textures: HashMap::new(),
        };

        // 1. UI Icons
        store.load_texture(ctx, "update_card", &base_dir.join("assets/ui/update_card.png"));
        store.load_texture(ctx, "bios_card", &base_dir.join("assets/ui/bios_card.png"));
        store.load_texture(ctx, "settings_card", &base_dir.join("assets/ui/settings_card.png"));
        store.load_texture(ctx, "requirements_card", &base_dir.join("assets/ui/requirements_card.png"));
        store.load_texture(ctx, "ps_logo", &base_dir.join("assets/ui/ps_logo.png"));
        store.load_texture(ctx, "kratos_avatar", &base_dir.join("assets/ui/kratos_avatar.png"));
        store.load_texture(ctx, "disc", &base_dir.join("assets/ui/disc.png"));

        // 2. Game Covers
        let covers = [
            ("gow1_cover", "assets/covers/gow1_cover.png"),
            ("gow2_cover", "assets/covers/gow2_cover.png"),
            ("gow3_cover", "assets/covers/gow3_cover.png"),
            ("gow_coo_cover", "assets/covers/gow_coo_cover.png"),
            ("gow_gos_cover", "assets/covers/gow_gos_cover.png"),
            ("gow_a_cover", "assets/covers/gow_a_cover.png"),
        ];
        for (name, rel_path) in covers {
            store.load_texture(ctx, name, &base_dir.join(rel_path));
        }

        // 3. Game Backgrounds
        let bgs = [
            ("gow1_bg", "assets/backgrounds/gow1_bg.jpg"),
            ("gow2_bg", "assets/backgrounds/gow2_bg.jpg"),
            ("gow3_bg", "assets/backgrounds/gow3_bg.jpg"),
            ("gow_coo_bg", "assets/backgrounds/gow_coo_bg.jpg"),
            ("gow_gos_bg", "assets/backgrounds/gow_gos_bg.jpg"),
            ("gow_a_bg", "assets/backgrounds/gow_a_bg.jpg"),
        ];
        for (name, rel_path) in bgs {
            store.load_texture(ctx, name, &base_dir.join(rel_path));
        }

        // 4. PlayStation Store / Discovery Requirements Cards
        let store_cards = [
            ("store_pcsx2", "assets/ui/store_pcsx2.png"),
            ("store_ppsspp", "assets/ui/store_ppsspp.png"),
            ("store_gow3_launcher", "assets/ui/store_gow3_launcher.png"),
            ("store_python", "assets/ui/store_python.png"),
            ("store_gow3_probe", "assets/ui/store_gow3_probe.png"),
            ("store_shaders", "assets/ui/store_shaders.png"),
            ("store_rpcs3", "assets/ui/store_rpcs3.png"),
        ];
        for (name, rel_path) in store_cards {
            store.load_texture(ctx, name, &base_dir.join(rel_path));
        }

        store
    }

    fn load_texture(&mut self, ctx: &Context, key: &str, path: &Path) {
        if let Some(tex) = Self::load_raw_texture(ctx, key, path) {
            self.textures.insert(key.to_string(), tex);
        } else {
            eprintln!("[Textures] Warning: Could not load texture '{}' from {:?}", key, path);
        }
    }

    fn load_raw_texture(ctx: &Context, key: &str, path: &Path) -> Option<TextureHandle> {
        if !path.exists() {
            return None;
        }

        if let Ok(img) = image::open(path) {
            let max_side = 1920;
            let img = if img.width() > max_side || img.height() > max_side {
                img.resize(max_side, max_side, image::imageops::FilterType::Triangle)
            } else {
                img
            };
            let size = [img.width() as usize, img.height() as usize];
            let rgba = img.to_rgba8();
            let color_image = ColorImage::from_rgba_unmultiplied(size, &rgba);
            let options = TextureOptions {
                magnification: TextureFilter::Linear,
                minification: TextureFilter::Linear,
                wrap_mode: TextureWrapMode::ClampToEdge,
                mipmap_mode: Some(TextureFilter::Linear),
            };
            Some(ctx.load_texture(key, color_image, options))
        } else {
            None
        }
    }

    pub fn reload_avatar(&mut self, ctx: &Context, avatar_path: &Path) -> bool {
        if let Some(tex) = Self::load_raw_texture(ctx, "kratos_avatar", avatar_path) {
            self.textures.insert("kratos_avatar".to_string(), tex);
            true
        } else {
            false
        }
    }

    pub fn reload_custom_bg(&mut self, ctx: &Context, bg_path: &Path) -> bool {
        if let Some(tex) = Self::load_raw_texture(ctx, "custom_user_bg", bg_path) {
            self.textures.insert("custom_user_bg".to_string(), tex);
            true
        } else {
            false
        }
    }

    pub fn clear_custom_bg(&mut self) {
        self.textures.remove("custom_user_bg");
    }

    pub fn reload_custom_bg_preview(&mut self, ctx: &Context, bg_path: &Path) -> bool {
        if let Some(tex) = Self::load_raw_texture(ctx, "custom_user_bg_preview", bg_path) {
            self.textures.insert("custom_user_bg_preview".to_string(), tex);
            true
        } else {
            false
        }
    }

    pub fn clear_custom_bg_preview(&mut self) {
        self.textures.remove("custom_user_bg_preview");
    }

    pub fn get(&self, key: &str) -> Option<&TextureHandle> {
        self.textures.get(key)
    }
}
