//! The one texture store: egui textures the renderer builds once
//! and keeps across frames, keyed by what they are. Renderer-owned
//! (the shell and harness own it and hand it to each frame's
//! `ShowCx`), never in egui's temporary memory — no `data_mut`
//! widget state (I9's neighbouring lock). Today's `widgets/texture.rs`
//! cache, rebuilt on this store.

use std::collections::HashMap;

/// What a cached texture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum TextureKey {
    /// The spinner's current sweep frame (rebuilt per frame).
    SpinnerFrame,
}

/// Uploaded textures, kept for the app's lifetime.
pub(crate) struct TextureStore {
    textures: HashMap<TextureKey, egui::TextureHandle>,
}

impl TextureStore {
    pub(crate) fn new() -> Self {
        Self {
            textures: HashMap::new(),
        }
    }

    /// Replace `key`'s image in its existing handle (an animation
    /// frame), uploading on first use. The handle's id is stable, so
    /// callers may cache it across frames. `load_texture` locks the
    /// context, so it runs here, never inside a caller-held lock.
    pub(crate) fn replace(
        &mut self,
        ctx: &egui::Context,
        key: TextureKey,
        name: &'static str,
        image: egui::ColorImage,
    ) -> egui::TextureHandle {
        if let Some(texture) = self.textures.get_mut(&key) {
            texture.set(image, egui::TextureOptions::LINEAR);
            return texture.clone();
        }
        let texture = ctx.load_texture(name, image, egui::TextureOptions::LINEAR);
        self.textures.insert(key, texture.clone());
        texture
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

    #[test]
    fn replace_loads_once_and_keeps_the_handle() {
        let ctx = egui::Context::default();
        let mut store = TextureStore::new();
        let first = store.replace(
            &ctx,
            TextureKey::SpinnerFrame,
            "t",
            egui::ColorImage::filled([1, 1], egui::Color32::RED),
        );
        let replaced = store.replace(
            &ctx,
            TextureKey::SpinnerFrame,
            "t",
            egui::ColorImage::filled([3, 3], egui::Color32::GREEN),
        );
        assert_eq!(first.id(), replaced.id(), "replace keeps the handle");
        assert_eq!(replaced.size(), [3, 3], "the new image replaced the old");
    }
}
