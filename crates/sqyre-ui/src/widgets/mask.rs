//! The mask editor view and its live preview scrim (I15's
//! hand-written drawing views; data-editor-forms.md, Masks):
//! the shape fields and, under them, the shape's scrim —
//! transparent where kept, theme scrim where excluded — over an
//! item image, from the mask being edited, so geometry edits show
//! immediately.

use sqyre_domain::Mask;
use sqyre_theme::Theme;

use super::image_view::ImageViewState;
use crate::shell::to_egui_color;
use crate::view::{Rest, ShowCx, View};

/// The preview scrim cache: view state owned by the showing view, with
/// the mask its scrim was built from.
#[derive(Default)]
pub struct MaskScrimState {
    cached: Option<(Mask, egui::TextureHandle)>,
}

impl MaskScrimState {
    /// The scrim of `mask` over an image of `size`, built again only when
    /// either differs from the last one.
    fn texture(
        &mut self,
        ctx: &egui::Context,
        mask: &Mask,
        size: [usize; 2],
        scrim: egui::Color32,
    ) -> egui::TextureHandle {
        if let Some((of, texture)) = &self.cached {
            if of == mask && texture.resolution() == size {
                return texture.clone();
            }
        }
        let image = scrim_image(mask, size, scrim);
        let texture = ctx.load_texture("mask_scrim_overlay", image, egui::TextureOptions::NEAREST);
        self.cached = Some((mask.clone(), texture.clone()));
        texture
    }
}

/// Clear where `mask` keeps an image of `size`, `scrim` where it does not:
/// pixel for pixel what a search leaves out of it.
fn scrim_image(mask: &Mask, [width, height]: [usize; 2], scrim: egui::Color32) -> egui::ColorImage {
    let keeps = mask.keeps(width, height);
    let pixels = (0..width * height)
        .map(|at| {
            if keeps(at % width, at / width) {
                egui::Color32::TRANSPARENT
            } else {
                scrim
            }
        })
        .collect();
    egui::ColorImage::new([width, height], pixels)
}

/// The mask editor (data-editor-forms.md, Masks): the shape fields,
/// plus a live preview scrim over `preview_bytes` when the app
/// supplies one.
pub struct MaskEditor<'a> {
    pub mask: &'a mut Mask,
    pub preview_bytes: Option<&'a [u8]>,
    pub zoom: &'a mut ImageViewState,
    pub scrim_state: &'a mut MaskScrimState,
}

impl View for MaskEditor<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.form(self.mask);
        let Some(preview) = self.preview_bytes else {
            return;
        };
        let theme: &Theme = cx.theme();
        let (ui, Rest { textures, .. }) = cx.split();
        let available = ui.available_width();
        let box_size = egui::Vec2::from(sqyre_theme::Picture::Form.size(available));
        let image = textures.bytes(ui.ctx(), "image-view", preview);
        let scrim = image.as_ref().map(|image| {
            let color = to_egui_color(theme.palette().scrim);
            self.scrim_state
                .texture(ui.ctx(), self.mask, image.resolution(), color)
        });
        super::image_view::zoomable_image(
            ui,
            textures,
            self.zoom,
            [image.as_ref(), scrim.as_ref()],
            super::image_view::PreviewBox {
                size: box_size,
                edge: super::image_view::Edge::Checkered,
                alt: "Mask preview",
            },
            theme,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{MaskShape, Percent};

    /// An icon that is not square is covered as a search covers it: the
    /// circle stays round.
    #[test]
    fn the_preview_covers_the_pixels_a_search_leaves_out() {
        let scrim = egui::Color32::from_black_alpha(99);
        let mut mask = Mask {
            shape: MaskShape::Circle,
            radius: Percent(50),
            inverse: true,
            ..Mask::default()
        };
        let drawn = |mask: &Mask| -> Vec<String> {
            let image = scrim_image(mask, [8, 4], scrim);
            let mark = |pixel: &egui::Color32| if *pixel == scrim { '.' } else { '#' };
            let rows = image.pixels().chunks(8);
            rows.map(|row| row.iter().map(mark).collect()).collect()
        };
        let round = ["...##...", "..####..", "..####..", "...##..."];
        assert_eq!(drawn(&mask), round);
        mask.inverse = false;
        assert_ne!(drawn(&mask), round);
        assert_eq!(drawn(&mask)[0], "###..###");
    }
}
