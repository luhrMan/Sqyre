//! The one texture store: egui textures the renderer builds once
//! and keeps across frames, keyed by what they are. Renderer-owned
//! (the shell and harness own it and hand it to each frame's
//! `ShowCx`), never in egui's temporary memory — no `data_mut`
//! widget state (I9's neighbouring lock). Today's `widgets/texture.rs`
//! cache, rebuilt on this store.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use sqyre_ports::ImageBuf;
use sqyre_theme::Color;

/// What a cached texture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TextureKey {
    /// The spinner's current sweep frame (rebuilt per frame).
    SpinnerFrame,
    /// The brand shield (the toolbar's brand button at rest).
    BrandShield,
    /// The brand shield with the S knocked out (behind the spinner).
    BrandShell,
    /// One stroke of the split S on a number entry.
    StepperHalf { up: bool },
    /// The transparency checkerboard tile.
    Checkerboard,
    /// A decoded image, keyed by its bytes' hash.
    Image(u64),
}

/// How many drawn frames an image is kept without being shown.
const KEEP_FRAMES: u64 = 600;

/// Uploaded textures: the app's own for its lifetime, an image until it
/// has not been shown for a while and another comes.
pub(crate) struct TextureStore {
    textures: HashMap<TextureKey, egui::TextureHandle>,
    /// The frame each image was last shown in.
    shown: HashMap<u64, u64>,
    /// The accent the brand shield and shell were last drawn in.
    brand_accent: Option<Color>,
}

/// Refuse pathological image files before decoding (the data dir
/// is the user's own, but a stray huge file should not stall a
/// frame): today's bounded-decode cap, in bytes.
const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Decode `bytes`, or `None` when they are not a decodable image (or
/// are over the cap).
fn decode(bytes: &[u8]) -> Option<image::DynamicImage> {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        return None;
    }
    image::load_from_memory(bytes).ok()
}

fn content_key(bytes: &[u8]) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// `picture` at a smaller size.
pub(crate) fn shrunk(picture: &ImageBuf, (width, height): (u32, u32)) -> egui::ColorImage {
    let from = image::FlatSamples {
        samples: picture.rgb(),
        layout: image::flat::SampleLayout::row_major_packed(3, picture.width(), picture.height()),
        color_hint: None,
    };
    let from = from
        .as_view::<image::Rgb<u8>>()
        .expect("an image's bytes are its size");
    let to = image::imageops::thumbnail(&from, width, height);
    egui::ColorImage::from_rgb([width as usize, height as usize], to.as_raw())
}

impl TextureStore {
    pub(crate) fn new() -> Self {
        Self {
            textures: HashMap::new(),
            shown: HashMap::new(),
            brand_accent: None,
        }
    }

    /// The kept texture of the image `key`, noted as shown now; when there
    /// is none, the images not shown for a while make room for it.
    fn image(&mut self, ctx: &egui::Context, key: u64) -> Option<egui::TextureHandle> {
        let now = ctx.cumulative_frame_nr();
        self.shown.insert(key, now);
        let held = self.textures.get(&TextureKey::Image(key)).cloned();
        if held.is_none() {
            let textures = &mut self.textures;
            self.shown.retain(|key, last| {
                let keep = now - *last <= KEEP_FRAMES;
                if !keep {
                    textures.remove(&TextureKey::Image(*key));
                }
                keep
            });
        }
        held
    }

    /// The texture for `key`, uploading `make()` on first use.
    /// `load_texture` locks the context, so it runs here, never
    /// inside a caller-held lock or egui memory closure.
    pub(crate) fn get_or_load(
        &mut self,
        ctx: &egui::Context,
        key: TextureKey,
        name: &'static str,
        options: egui::TextureOptions,
        make: impl FnOnce() -> egui::ColorImage,
    ) -> egui::TextureHandle {
        if let Some(texture) = self.textures.get(&key) {
            return texture.clone();
        }
        let texture = ctx.load_texture(name, make(), options);
        self.textures.insert(key, texture.clone());
        texture
    }

    /// Replace `key`'s image in its existing handle (an animation
    /// frame), uploading on first use. The handle's id is stable, so
    /// callers may cache it across frames.
    pub(crate) fn replace(
        &mut self,
        ctx: &egui::Context,
        key: TextureKey,
        name: &'static str,
        options: egui::TextureOptions,
        image: egui::ColorImage,
    ) -> egui::TextureHandle {
        if let Some(texture) = self.textures.get_mut(&key) {
            texture.set(image, options);
            return texture.clone();
        }
        let texture = ctx.load_texture(name, image, options);
        self.textures.insert(key, texture.clone());
        texture
    }

    /// The accent the brand textures were last drawn in, if any.
    pub(crate) fn brand_accent(&self) -> Option<Color> {
        self.brand_accent
    }

    /// Note that the brand textures now show `accent`.
    pub(crate) fn set_brand_accent(&mut self, accent: Color) {
        self.brand_accent = Some(accent);
    }

    /// The texture for raw RGBA `pixels` of `width` × `height`
    /// (a run log's kept frame, cached by content), or `None` when
    /// the pixels do not fit the size.
    pub(crate) fn rgba(
        &mut self,
        ctx: &egui::Context,
        name: &'static str,
        width: u32,
        height: u32,
        pixels: &[u8],
    ) -> Option<egui::TextureHandle> {
        if width == 0
            || height == 0
            || pixels.len() != width as usize * height as usize * 4
            || pixels.len() > MAX_IMAGE_BYTES
        {
            return None;
        }
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        use std::hash::Hash;
        (width, height, pixels).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(texture) = self.image(ctx, key) {
            return Some(texture);
        }
        let image =
            egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], pixels);
        let key = TextureKey::Image(key);
        Some(self.get_or_load(ctx, key, name, egui::TextureOptions::LINEAR, || image))
    }

    /// The decoded texture for image `bytes` (cached by content),
    /// or `None` when they do not decode.
    pub(crate) fn bytes(
        &mut self,
        ctx: &egui::Context,
        name: &'static str,
        bytes: &[u8],
    ) -> Option<egui::TextureHandle> {
        let key = content_key(bytes);
        if let Some(texture) = self.image(ctx, key) {
            return Some(texture);
        }
        let mut image = decode(bytes)?;
        // A capture of a whole monitor can be larger than the GPU takes.
        let side = ctx.input(|i| i.max_texture_side) as u32;
        if image.width().max(image.height()) > side {
            image = image.thumbnail(side, side);
        }
        let rgba = image.into_rgba8();
        let size = [rgba.width() as usize, rgba.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
        let key = TextureKey::Image(key);
        Some(self.get_or_load(ctx, key, name, egui::TextureOptions::LINEAR, || image))
    }

    /// The texture of a row's `icon`, when its pixels fit its size or its
    /// bytes decode.
    pub(crate) fn icon(
        &mut self,
        ctx: &egui::Context,
        icon: crate::IconView<'_>,
    ) -> Option<egui::TextureId> {
        match icon {
            crate::IconView::Rgba(icon) => {
                let (width, height) = (icon.width, icon.height);
                let tex = self.rgba(ctx, "row-icon", width, height, &icon.rgba);
                tex.map(|tex| tex.id())
            }
            crate::IconView::Bytes(bytes) => self.saved_icon(ctx, bytes),
        }
    }

    /// A program's or an item's saved icon, when its `bytes` decode.
    pub(crate) fn saved_icon(
        &mut self,
        ctx: &egui::Context,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        Some(self.bytes(ctx, "saved-icon", bytes)?.id())
    }

    /// The texture for the screen picture `id`, which no other picture
    /// has: a whole screen is too much to tell by its content each frame.
    pub(crate) fn picture(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        picture: &ImageBuf,
    ) -> egui::TextureHandle {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        ("picture", id).hash(&mut hasher);
        let key = hasher.finish();
        if let Some(texture) = self.image(ctx, key) {
            return texture;
        }
        let (width, height) = (picture.width(), picture.height());
        // A whole monitor can be larger than the GPU takes.
        let side = ctx.input(|i| i.max_texture_side) as u32;
        let options = egui::TextureOptions::LINEAR;
        self.get_or_load(ctx, TextureKey::Image(key), "picture", options, || {
            let longest = width.max(height);
            if longest <= side {
                let size = [width as usize, height as usize];
                return egui::ColorImage::from_rgb(size, picture.rgb());
            }
            let fitted = |across: u32| {
                let across = u64::from(across) * u64::from(side) / u64::from(longest);
                (across as u32).max(1)
            };
            shrunk(picture, (fitted(width), fitted(height)))
        })
    }
}

impl Default for TextureStore {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An image not shown for a while goes when another comes; one still
    /// shown stays.
    #[test]
    fn images_not_shown_for_a_while_are_let_go() {
        let ctx = egui::Context::default();
        let mut store = TextureStore::new();
        let show = |store: &mut TextureStore, shades: &[u8]| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                for shade in shades {
                    store.rgba(ui.ctx(), "t", 1, 1, &[*shade; 4]);
                }
            })
            .drop_without_applying_deltas();
        };
        show(&mut store, &[1, 2]);
        for _ in 0..=KEEP_FRAMES {
            show(&mut store, &[1]);
        }
        assert_eq!(store.textures.len(), 2, "nothing new to make room for");
        show(&mut store, &[1, 3]);
        assert_eq!(store.textures.len(), 2, "1 and 3");
        assert_eq!(store.shown.len(), 2);
    }

    #[test]
    fn replace_loads_once_and_keeps_the_handle() {
        let ctx = egui::Context::default();
        let mut store = TextureStore::new();
        let first = store.replace(
            &ctx,
            TextureKey::SpinnerFrame,
            "t",
            egui::TextureOptions::LINEAR,
            egui::ColorImage::filled([1, 1], egui::Color32::RED),
        );
        let replaced = store.replace(
            &ctx,
            TextureKey::SpinnerFrame,
            "t",
            egui::TextureOptions::LINEAR,
            egui::ColorImage::filled([3, 3], egui::Color32::GREEN),
        );
        assert_eq!(first.id(), replaced.id(), "replace keeps the handle");
        assert_eq!(
            replaced.resolution(),
            [3, 3],
            "the new image replaced the old"
        );
    }

    fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
        use image::ImageEncoder;
        encoder
            .write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
            .expect("encode test png");
        bytes
    }

    /// Each picture of the screen has its own texture, and one larger
    /// than the GPU takes is shrunk to fit.
    #[test]
    fn a_picture_is_uploaded_once_and_fits() {
        let ctx = egui::Context::default();
        let mut store = TextureStore::new();
        let black = |width: u32, height: u32| {
            let bytes = vec![0; width as usize * height as usize * 3];
            ImageBuf::new(width, height, bytes).expect("its size")
        };
        let first = store.picture(&ctx, 1, &black(4, 2));
        assert_eq!(first.resolution(), [4, 2]);
        assert_eq!(store.picture(&ctx, 1, &black(4, 2)).id(), first.id());
        assert_ne!(store.picture(&ctx, 2, &black(4, 2)).id(), first.id());
        let side = ctx.input(|i| i.max_texture_side);
        let wide = store.picture(&ctx, 3, &black(side as u32 * 2, 4));
        assert_eq!(wide.resolution(), [side, 2]);
    }

    #[test]
    fn bytes_decode_once_by_content() {
        let ctx = egui::Context::default();
        let mut store = TextureStore::new();
        let red = png_bytes(2, 1, &[255, 0, 0, 255, 0, 255, 0, 255]);
        let first = store.bytes(&ctx, "img", &red).expect("png decodes");
        assert_eq!(first.resolution(), [2, 1]);
        let again = store.bytes(&ctx, "img", &red).expect("cached");
        assert_eq!(first.id(), again.id(), "same bytes, same texture");
        let blue = png_bytes(1, 1, &[0, 0, 255, 255]);
        let other = store.bytes(&ctx, "img", &blue).expect("other png");
        assert_ne!(first.id(), other.id());
        let side = ctx.input(|i| i.max_texture_side) as u32;
        let wide = png_bytes(side * 2, 2, &vec![255; side as usize * 2 * 2 * 4]);
        let wide = store.bytes(&ctx, "img", &wide).expect("oversized png");
        assert_eq!(wide.resolution(), [side as usize, 1], "scaled to fit");
        assert!(store.bytes(&ctx, "img", b"not an image").is_none());
        let oversized = vec![0u8; MAX_IMAGE_BYTES + 1];
        assert!(store.bytes(&ctx, "img", &oversized).is_none());
    }
}
