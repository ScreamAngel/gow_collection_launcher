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
        store.load_texture(ctx, "library_card", &base_dir.join("assets/ui/library_card.png"));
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

    /// Preview modalinde orijinal en-boy oranını bozmadan göstermek için geçici avatar dokusunu yükler.
    pub fn reload_avatar_preview(&mut self, ctx: &Context, avatar_path: &Path) -> bool {
        if let Some(tex) = Self::load_raw_texture(ctx, "custom_avatar_preview", avatar_path) {
            self.textures.insert("custom_avatar_preview".to_string(), tex);
            true
        } else {
            false
        }
    }

    pub fn clear_avatar_preview(&mut self) {
        self.textures.remove("custom_avatar_preview");
    }

    /// Seçilen normalize edilmiş `(zoom, offset_x, offset_y)` 1:1 kare bölgesini kaynak görselin
    /// kendi oranını hiç bozmadan keser ve `512x512` PNG olarak hedef dosyaya kaydeder.
    pub fn crop_and_save_square_avatar(
        src_path: &Path,
        dst_png_path: &Path,
        zoom: f32,
        offset_x: f32,
        offset_y: f32,
    ) -> Result<(), String> {
        let img = image::open(src_path)
            .map_err(|e| format!("Görsel açılamadı ({}): {e}", src_path.display()))?;
        let w = img.width().max(1);
        let h = img.height().max(1);
        let min_dim = (w as f32).min(h as f32);
        let crop_side = (min_dim / zoom.clamp(1.0, 4.0)).clamp(1.0, min_dim);
        let max_shift_x = ((w as f32 - crop_side) * 0.5).max(0.0);
        let max_shift_y = ((h as f32 - crop_side) * 0.5).max(0.0);
        let cx = (w as f32 * 0.5 + offset_x.clamp(-1.0, 1.0) * max_shift_x)
            .clamp(crop_side * 0.5, w as f32 - crop_side * 0.5);
        let cy = (h as f32 * 0.5 + offset_y.clamp(-1.0, 1.0) * max_shift_y)
            .clamp(crop_side * 0.5, h as f32 - crop_side * 0.5);

        let side_u32 = (crop_side.round() as u32).clamp(1, w.min(h));
        let x0 = ((cx - side_u32 as f32 * 0.5).round() as i64)
            .clamp(0, (w - side_u32) as i64) as u32;
        let y0 = ((cy - side_u32 as f32 * 0.5).round() as i64)
            .clamp(0, (h - side_u32) as i64) as u32;

        let cropped = img.crop_imm(x0, y0, side_u32, side_u32);
        let final_img = if side_u32 != 512 {
            cropped.resize_exact(512, 512, image::imageops::FilterType::Lanczos3)
        } else {
            cropped
        };

        if let Some(parent) = dst_png_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Hedef klasör oluşturulamadı: {e}"))?;
        }

        let tmp_path = dst_png_path.with_extension("png.tmp");
        final_img
            .to_rgba8()
            .save_with_format(&tmp_path, image::ImageFormat::Png)
            .map_err(|e| format!("Avatar PNG kaydedilemedi: {e}"))?;
        if let Err(e) = std::fs::rename(&tmp_path, dst_png_path) {
            let _ = std::fs::remove_file(&tmp_path);
            return Err(format!("Avatar dosyası taşınamadı: {e}"));
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&TextureHandle> {
        self.textures.get(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_and_save_square_avatar_preserves_square_aspect_on_nonsquare_image() {
        let dir = std::env::temp_dir().join(format!(
            "gow_hub_avatar_crop_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let src = dir.join("wide.png");
        let dst = dir.join("custom_avatar.png");
        let mut img = image::RgbaImage::new(400, 200);
        // Sol yarı kırmızı, sağ yarı mavi; sağ uca kırpıldığında saf mavi piksel gelmeli
        for y in 0..200 {
            for x in 0..400 {
                let px = if x < 200 {
                    image::Rgba([220, 30, 30, 255])
                } else {
                    image::Rgba([20, 90, 240, 255])
                };
                img.put_pixel(x, y, px);
            }
        }
        img.save(&src).unwrap();

        TextureStore::crop_and_save_square_avatar(&src, &dst, 1.0, 1.0, 0.0)
            .expect("Kare avatar kırpma başarısız oldu");

        let out = image::open(&dst).expect("Çıktı avatarı açılamadı");
        assert_eq!(out.width(), 512);
        assert_eq!(out.height(), 512);
        let center = out.to_rgba8().get_pixel(256, 256).0;
        assert!(center[2] > 200 && center[0] < 50, "Beklenen sağ mavi bölge gelmedi: {:?}", center);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
