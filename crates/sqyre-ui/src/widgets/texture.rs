//! Textures built once per [`egui::Context`] and kept in its temp data, keyed by
//! their texture name (static glyphs, logos, pattern tiles).

use egui::{ColorImage, TextureHandle, TextureOptions};

/// The texture `name`, uploading `make()` on first use.
pub(crate) fn cached_texture(
    ctx: &egui::Context,
    name: &'static str,
    opts: TextureOptions,
    make: impl FnOnce() -> ColorImage,
) -> TextureHandle {
    let id = egui::Id::new(name);
    lookup(ctx, id).unwrap_or_else(|| store(ctx, id, ctx.load_texture(name, make(), opts)))
}

/// [`cached_texture`] for an image that may fail to build (rasterized SVG);
/// `None` is not cached, so a later frame tries again.
pub(crate) fn try_cached_texture(
    ctx: &egui::Context,
    name: &'static str,
    opts: TextureOptions,
    make: impl FnOnce() -> Option<ColorImage>,
) -> Option<TextureHandle> {
    let id = egui::Id::new(name);
    if let Some(tex) = lookup(ctx, id) {
        return Some(tex);
    }
    Some(store(ctx, id, ctx.load_texture(name, make()?, opts)))
}

fn lookup(ctx: &egui::Context, id: egui::Id) -> Option<TextureHandle> {
    ctx.data_mut(|d| d.get_temp::<TextureHandle>(id))
}

// `load_texture` itself locks the Context, so it runs before (never inside) `data_mut`.
fn store(ctx: &egui::Context, id: egui::Id, tex: TextureHandle) -> TextureHandle {
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_once_and_skips_failures() {
        let ctx = egui::Context::default();
        let mut builds = 0;
        for _ in 0..2 {
            let _ = cached_texture(&ctx, "t-once", TextureOptions::LINEAR, || {
                builds += 1;
                ColorImage::filled([1, 1], egui::Color32::RED)
            });
        }
        assert_eq!(builds, 1);
        assert!(try_cached_texture(&ctx, "t-fail", TextureOptions::LINEAR, || None).is_none());
        assert!(
            try_cached_texture(&ctx, "t-fail", TextureOptions::LINEAR, || {
                Some(ColorImage::filled([1, 1], egui::Color32::RED))
            })
            .is_some()
        );
    }
}
