//! Phosphor icon catalog for floating macro overlay buttons.

use egui::{self, Color32, FontFamily, FontId};
use egui_phosphor::regular::ICONS as PHOSPHOR_ICONS;
use sqyre_persist::{OverlayButtonConfig, QUICK_ACCESS_HUB_ICON, QUICK_ACCESS_HUB_ID};
use std::sync::OnceLock;

/// Resolved paint style for an overlay button (from [`OverlayButtonConfig`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayPaintStyle {
    pub corner_radius: f32,
    pub border_width: f32,
    pub border: Color32,
    pub bg: Color32,
    pub icon: Color32,
    pub icon_hover: Color32,
    /// Paint the Sqyre shield logo instead of a Phosphor glyph (hub / `sqyre-brand`).
    pub brand: bool,
}

impl OverlayPaintStyle {
    pub fn from_config(btn: &OverlayButtonConfig) -> Self {
        let icon_id = btn.icon.trim();
        Self {
            corner_radius: btn.corner_radius.clamp(
                sqyre_persist::MIN_OVERLAY_CORNER_RADIUS,
                sqyre_persist::MAX_OVERLAY_CORNER_RADIUS,
            ),
            border_width: btn.border_width.clamp(
                sqyre_persist::MIN_OVERLAY_BORDER_WIDTH,
                sqyre_persist::MAX_OVERLAY_BORDER_WIDTH,
            ),
            border: sqyre_ui_theme::rgba(btn.border_rgba()),
            bg: sqyre_ui_theme::rgba(btn.bg_rgba()),
            icon: sqyre_ui_theme::rgba(btn.icon_rgba()),
            icon_hover: sqyre_ui_theme::rgba(btn.icon_hover_rgba()),
            brand: btn.id == QUICK_ACCESS_HUB_ID || icon_id == QUICK_ACCESS_HUB_ICON,
        }
    }
}

/// One entry in the built-in overlay icon catalog.
#[derive(Debug, Clone, Copy)]
pub struct OverlayIcon {
    /// Stable kebab-case id stored in settings (e.g. `play`, `magnifying-glass`).
    pub id: &'static str,
    pub glyph: &'static str,
    pub label: &'static str,
}

/// Default icon when settings store an empty / unknown id.
pub const DEFAULT_ICON_ID: &str = "play";

/// Repaint cadence for the brand trace spinner (~20 fps): egui callers must
/// pace with `request_repaint_after(SPINNER_TICK)` — a bare `request_repaint`
/// can be dropped on an idle window, freezing the animation.
pub const SPINNER_TICK: std::time::Duration = std::time::Duration::from_millis(50);

const PHOSPHOR_FAMILY: &str = "phosphor";

/// Font for painting Phosphor catalog glyphs (overlay buttons, command palette).
pub fn glyph_font_id(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(PHOSPHOR_FAMILY.into()))
}

fn to_kebab(screaming: &str) -> String {
    screaming.to_ascii_lowercase().replace('_', "-")
}

fn humanize(kebab: &str) -> String {
    let mut out = String::with_capacity(kebab.len() + 4);
    for (i, part) in kebab.split('-').enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut chars = part.chars();
        if let Some(first) = chars.next() {
            out.extend(first.to_uppercase());
            out.extend(chars);
        }
    }
    out
}

fn build_catalog() -> Vec<OverlayIcon> {
    let mut out = Vec::with_capacity(PHOSPHOR_ICONS.len());
    for &(screaming, glyph) in PHOSPHOR_ICONS {
        let id = Box::leak(to_kebab(screaming).into_boxed_str());
        let label = Box::leak(humanize(id).into_boxed_str());
        out.push(OverlayIcon { id, glyph, label });
    }
    out
}

/// Full Phosphor Regular catalog (~1500 icons).
pub fn catalog() -> &'static [OverlayIcon] {
    static CATALOG: OnceLock<Vec<OverlayIcon>> = OnceLock::new();
    CATALOG.get_or_init(build_catalog).as_slice()
}

/// Resolve an icon id to a catalog entry (falls back to play).
pub fn resolve(id: &str) -> &'static OverlayIcon {
    let id = id.trim();
    let icons = catalog();
    let fallback = icons
        .iter()
        .find(|i| i.id == DEFAULT_ICON_ID)
        .or_else(|| icons.first());
    if id.is_empty() {
        return fallback.expect("phosphor overlay catalog is empty");
    }
    icons
        .iter()
        .find(|i| i.id == id)
        .or(fallback)
        .expect("phosphor overlay catalog is empty")
}

/// Ensure the Phosphor font is registered for overlay glyph rendering.
///
/// Call after [`egui_phosphor::add_to_fonts`] so `font_data["phosphor"]` exists.
pub fn register_phosphor_family(fonts: &mut egui::FontDefinitions) {
    if !fonts.font_data.contains_key(PHOSPHOR_FAMILY) {
        return;
    }
    fonts.families.insert(
        FontFamily::Name(PHOSPHOR_FAMILY.into()),
        vec![PHOSPHOR_FAMILY.to_owned()],
    );
}

/// Allocate the interact / hit rect for an overlay glyph button.
pub(crate) fn allocate_glyph_hit(
    ui: &mut egui::Ui,
    hit_size: f32,
    busy: bool,
) -> (egui::Response, egui::Rect) {
    let sense = if busy {
        egui::Sense::hover()
    } else {
        egui::Sense::click()
    };
    let (hit_rect, response) = ui.allocate_exact_size(egui::vec2(hit_size, hit_size), sense);
    (response, hit_rect)
}

/// Paint glyph chrome into an already-allocated hit rect.
///
/// When `busy`, the brand trace-spinner replaces the glyph. Animation frames
/// come from the overlay pointer-wake thread (~50ms) — do not call
/// `egui::Spinner` (it `request_repaint()`s every frame and thrash-lags games).
pub(crate) fn paint_glyph_contents(
    ui: &mut egui::Ui,
    icon: &OverlayIcon,
    hit_rect: egui::Rect,
    icon_size: f32,
    busy: bool,
    style: &OverlayPaintStyle,
    hovered: bool,
) {
    let icon_rect =
        egui::Rect::from_center_size(hit_rect.center(), egui::vec2(icon_size, icon_size));
    let hovered = hovered && !busy;

    paint_overlay_chrome(ui, icon_rect, hovered, style);

    if busy {
        // The spinner replaces the icon outright while the macro runs.
        let spin_rect = egui::Rect::from_center_size(
            icon_rect.center(),
            icon_rect.size() * crate::brand_s::FACE_FILL,
        );
        paint_trace_spinner(ui, spin_rect, style.icon_hover);
    } else if style.brand {
        paint_brand_mark(
            ui,
            icon_rect,
            if hovered {
                style.icon_hover
            } else {
                style.icon
            },
        );
    } else {
        let color = if hovered {
            style.icon_hover
        } else {
            style.icon
        };
        sqyre_ui_theme::paint_text_centered(
            ui,
            icon_rect,
            icon.glyph,
            glyph_font_id((icon_size * 0.55).round()),
            color,
        );
    }
}

/// Full Sqyre shield logo (same PNG as native overlay faces), tinted by `color`'s alpha.
fn paint_brand_mark(ui: &mut egui::Ui, rect: egui::Rect, color: Color32) {
    let tex = brand_logo_texture(ui.ctx());
    let side = rect.width().min(rect.height()) * crate::brand_s::FACE_FILL;
    let logo = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
    // Preserve logo colors; multiply by alpha only (matches native `draw_brand_mark`).
    let tint = Color32::from_white_alpha(color.a());
    ui.painter().image(
        tex.id(),
        logo,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        tint,
    );
}

fn brand_logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    let id = egui::Id::new("sqyre_overlay_brand_logo");
    if let Some(tex) = ctx.data_mut(|d| d.get_persisted::<egui::TextureHandle>(id)) {
        return tex;
    }
    let (w, h, rgba) = brand_logo_rgba();
    let image = if *w == 0 || *h == 0 || rgba.is_empty() {
        egui::ColorImage::from_rgba_unmultiplied([1, 1], &[0, 0, 0, 0])
    } else {
        egui::ColorImage::from_rgba_unmultiplied([*w as usize, *h as usize], rgba)
    };
    let tex = ctx.load_texture("sqyre-overlay-brand", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_persisted(id, tex.clone()));
    tex
}

fn brand_logo_rgba() -> &'static (u32, u32, Vec<u8>) {
    static LOGO: OnceLock<(u32, u32, Vec<u8>)> = OnceLock::new();
    LOGO.get_or_init(|| {
        let bytes = include_bytes!("../assets/sqyre.png");
        match image::load_from_memory(bytes) {
            Ok(img) => {
                let rgba = img.into_rgba8();
                (rgba.width(), rgba.height(), rgba.into_raw())
            }
            Err(_) => (0, 0, Vec::new()),
        }
    })
}

/// Draw the brand trace spinner from `ui.input.time` (no per-frame
/// request_repaint): the two S half-strokes drawn as themselves, gated by
/// a sweep window — one gap travels down the S's own figure-8 (upper lobe
/// then lower lobe) and wraps invisibly through the open tips. `rect` is
/// where the glyph box goes (letterboxed to keep the S's aspect) — callers
/// control the margin. Same per-pixel gate as the native raster, so the
/// frames are identical. Shared with `sqyre-app`'s loading spinner.
pub fn paint_trace_spinner(ui: &mut egui::Ui, rect: egui::Rect, color: Color32) {
    let phase = ui.input(|i| i.time) as f32 * crate::brand_s::SWEEP_PER_SEC;
    let tex = trace_frame_texture(ui, phase);
    let scale =
        (rect.width() / crate::brand_s::GLYPH_W).min(rect.height() / crate::brand_s::GLYPH_H);
    let glyph = egui::Rect::from_center_size(
        rect.center(),
        egui::vec2(
            crate::brand_s::GLYPH_W * scale,
            crate::brand_s::GLYPH_H * scale,
        ),
    );
    ui.painter().image(
        tex.id(),
        glyph,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        color,
    );
}

/// This frame's S with the sweep window applied per-pixel — the same
/// coverage math as `raster::draw_spinner`, so egui and native frames
/// match. Rebuilt once per frame (every spinner in a frame shares `phase`,
/// which derives from `ui.input.time`) — far cheaper than a mesh that
/// smears the gap across the ring holes.
fn trace_frame_texture(ui: &egui::Ui, phase: f32) -> egui::TextureHandle {
    let id = egui::Id::new("sqyre_overlay_s_trace_frame");
    let frame = ui.ctx().cumulative_frame_nr();
    let cached: Option<egui::TextureHandle> = ui.ctx().data_mut(|d| {
        let tex = d.get_persisted::<egui::TextureHandle>(id)?;
        (d.get_persisted::<u64>(id.with("frame_nr"))? == frame).then_some(tex)
    });
    if let Some(tex) = cached {
        return tex;
    }

    let (up, down) = (
        crate::brand_s::half_mask(true),
        crate::brand_s::half_mask(false),
    );
    let (w, h) = (up.w as usize, up.h as usize);
    let mask_scale = up.h as f32 / crate::brand_s::GLYPH_H;
    let mut rgba = vec![0u8; w * h * 4];
    for py in 0..h {
        let y = (py as f32 + 0.5) / mask_scale - crate::brand_s::GLYPH_H * 0.5;
        for px in 0..w {
            let x = (px as f32 + 0.5) / mask_scale - crate::brand_s::GLYPH_W * 0.5;
            let i = py * w + px;
            let a =
                up.alpha[i].max(down.alpha[i]) as f32 * crate::brand_s::trace_weight(x, y, phase);
            rgba[i * 4..i * 4 + 4].copy_from_slice(&[0xff, 0xff, 0xff, a.round() as u8]);
        }
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
    let opts = egui::TextureOptions::LINEAR;
    let tex = match ui
        .ctx()
        .data_mut(|d| d.get_persisted::<egui::TextureHandle>(id))
    {
        Some(mut tex) => {
            tex.set(image, opts);
            tex
        }
        None => ui.ctx().load_texture("sqyre-overlay-s-trace", image, opts),
    };
    ui.ctx().data_mut(|d| {
        d.insert_persisted(id, tex.clone());
        d.insert_persisted(id.with("frame_nr"), frame);
    });
    tex
}

/// Alpha coverage of the brand S inside the shield SVG's shared `0 0 128 128`
/// viewBox, at `res`×`res` — for compositing the shield shell (S erased)
/// behind an animated S in sqyre-app.
pub fn s_shield_coverage(res: u32) -> Vec<u8> {
    // Glyph space is origin-centered on the S; the S's viewBox in shield
    // space is `40.5 20.25 46.75 84`, so its center sits at (63.875, 62.25).
    let s = res as f32 / 128.0;
    let (cx, cy) = (
        40.5 + crate::brand_s::GLYPH_W * 0.5,
        20.25 + crate::brand_s::GLYPH_H * 0.5,
    );
    let mut cov = vec![0.0f32; (res * res) as usize];
    for half in crate::brand_s::halves() {
        crate::brand_s::rasterize_into(&mut cov, res, res, half, |x, y| {
            ((x + cx) * s, (y + cy) * s)
        });
    }
    cov.iter()
        .map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// Compact preview button used in the editor / picker (with selection chrome).
pub(crate) fn icon_glyph_button(
    ui: &mut egui::Ui,
    icon: &OverlayIcon,
    selected: bool,
    size: f32,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    paint_picker_chrome(ui, rect, selected, response.hovered());
    sqyre_ui_theme::paint_text_centered(
        ui,
        rect,
        icon.glyph,
        glyph_font_id((size * 0.48).round()),
        sqyre_ui_theme::accent(),
    );
    response.on_hover_text(icon.label)
}

/// Compact preview that mirrors a button's configured appearance.
pub fn style_preview_button(
    ui: &mut egui::Ui,
    icon: &OverlayIcon,
    size: f32,
    style: &OverlayPaintStyle,
) -> egui::Response {
    // The border is stroked outside the glyph rect; reserve room so panel clips don't cut it.
    let pad = hover_border_width(style.border_width).ceil();
    let (response, hit_rect) = allocate_glyph_hit(ui, size + 2.0 * pad, false);
    paint_glyph_contents(ui, icon, hit_rect, size, false, style, response.hovered());
    response
}

fn hover_border_width(border_width: f32) -> f32 {
    (border_width * (2.0 / 1.5)).max(border_width + 0.5)
}

fn paint_overlay_chrome(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    hovered: bool,
    style: &OverlayPaintStyle,
) {
    let radius = egui::CornerRadius::same(style.corner_radius.round().clamp(0.0, 255.0) as u8);
    if style.bg.a() > 0 {
        ui.painter().rect_filled(rect, radius, style.bg);
    }
    if style.border_width > 0.0 && style.border.a() > 0 {
        let width = if hovered {
            hover_border_width(style.border_width)
        } else {
            style.border_width
        };
        ui.painter().rect_stroke(
            rect,
            radius,
            egui::Stroke::new(width, style.border),
            egui::StrokeKind::Outside,
        );
    }
}

fn paint_picker_chrome(ui: &mut egui::Ui, rect: egui::Rect, selected: bool, hovered: bool) {
    let fill = if selected {
        sqyre_ui_theme::accent_dim()
    } else if hovered {
        sqyre_ui_theme::chip_fill()
    } else {
        sqyre_ui_theme::frame_fill()
    };
    let stroke = if selected || hovered {
        egui::Stroke::new(1.5, sqyre_ui_theme::accent())
    } else {
        sqyre_ui_theme::inner_stroke()
    };
    ui.painter()
        .rect_filled(rect, egui::CornerRadius::same(8), fill);
    ui.painter().rect_stroke(
        rect,
        egui::CornerRadius::same(8),
        stroke,
        egui::StrokeKind::Outside,
    );
}

/// Margin past this ui's available rect that reaches the enclosing frame's
/// fill edge. Zero when this ui does not end on that edge.
fn frame_fill_margin(ui: &egui::Ui) -> egui::Margin {
    let avail = ui.available_rect_before_wrap();
    let ppp = ui.pixels_per_point().max(1.0);
    let same = |a: f32, b: f32| (a * ppp).round() == (b * ppp).round();
    for node in ui.stack().iter() {
        let frame = node.frame();
        let margin = frame.inner_margin;
        let framed = node.kind() == Some(egui::UiKind::Frame)
            && (margin.left > 0 || margin.right > 0 || !frame.stroke.is_empty());
        if !framed {
            continue;
        }
        return egui::Margin {
            right: if same(avail.max.x, node.max_rect.max.x) {
                margin.right
            } else {
                0
            },
            bottom: if same(avail.max.y, node.max_rect.max.y) {
                margin.bottom
            } else {
                0
            },
            ..Default::default()
        };
    }
    egui::Margin::ZERO
}

/// Searchable grid of Phosphor icons; returns the newly selected id when clicked.
///
/// Must be shown inside a sized parent (prefer [`crate`]-side `fill_resize_body`
/// in a `fit_dialog_popup` Window). Do not place this in a Window that also has
/// `.scroll(...)` — nested scroll + fill widgets ratchet toward `max_size`.
pub fn show_icon_picker_grid(
    ui: &mut egui::Ui,
    current_id: &str,
    search: &mut String,
) -> Option<&'static str> {
    const CELL: f32 = sqyre_ui_theme::SPACE_8 * 4.0;
    /// Between SPACE_4 and SPACE_8; composed so the grid stays dense without a parallel scale.
    const GAP: f32 = sqyre_ui_theme::SPACE_4 + sqyre_ui_theme::SPACE_2;

    // Search row: `desired_width(INFINITY)` fills leftover space without an
    // absolute min_width (absolute widths + item_spacing ratchet the parent).
    // Always use the same widget tree (clear eraser + TextEdit) so the field
    // keeps focus when the query goes empty ↔ non-empty.
    ui.horizontal(|ui| {
        ui.label(egui_phosphor::regular::MAGNIFYING_GLASS)
            .on_hover_text("Search");
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let clear = egui::RichText::new(egui_phosphor::regular::ERASER)
                .color(sqyre_ui_theme::MACRO_STOP);
            if ui
                .add_enabled(
                    !search.is_empty(),
                    egui::Button::new(clear).small().frame(false),
                )
                .on_hover_text("Clear search")
                .clicked()
            {
                search.clear();
            }
            ui.add(
                egui::TextEdit::singleline(search)
                    .desired_width(f32::INFINITY)
                    .hint_text("e.g. play, lightning, mouse"),
            );
        });
    });

    let query = search.trim().to_ascii_lowercase();
    let icons: Vec<&OverlayIcon> = if query.is_empty() {
        catalog().iter().collect()
    } else {
        catalog()
            .iter()
            .filter(|i| i.id.contains(&query) || i.label.to_ascii_lowercase().contains(&query))
            .collect()
    };

    ui.weak(format!("{} icons", icons.len()));
    if icons.is_empty() && !query.is_empty() {
        ui.weak("No matching icons.");
        return None;
    }

    let mut picked = None;
    let rem = ui.available_size();
    // The window margin sits outside this content box. Extend the viewport by
    // that margin so the bar lands on the stroke, and keep the clip to that
    // same margin so icons cannot paint outside the window.
    let extra = frame_fill_margin(ui);
    let view = egui::vec2(
        rem.x + f32::from(extra.right),
        rem.y.max(120.0) + f32::from(extra.bottom),
    );
    let origin = ui.available_rect_before_wrap().min;
    let rect = egui::Rect::from_min_size(origin, view);
    let mut grid = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let parent_clip = ui.clip_rect();
    let allowance = egui::vec2(f32::from(extra.right), f32::from(extra.bottom));
    grid.set_clip_rect(parent_clip.union(rect.intersect(parent_clip.expand2(allowance))));
    // Explicit max viewport: ScrollArea's outer min_size stays at the viewport
    // (not the full icon catalog). auto_shrink x=true keeps width ≤ parent so
    // Resize can shrink the window. Vertical-only: icons wrap (no H-scroll).
    egui::ScrollArea::vertical()
        .max_width(view.x)
        .max_height(view.y)
        .content_margin(extra)
        .auto_shrink([true, false])
        .show(&mut grid, |ui| {
            ui.set_max_width(ui.available_width());
            // Overlay cannot import app `with_item_spacing`; restore after the wrap.
            let prev = ui.spacing().item_spacing;
            ui.spacing_mut().item_spacing = egui::vec2(GAP, GAP);
            // Wrapped row: min_size is one cell, not a full-width Grid row that
            // locks the window to available_width.
            ui.horizontal_wrapped(|ui| {
                for icon in &icons {
                    let selected = icon.id == current_id
                        || (current_id.trim().is_empty() && icon.id == DEFAULT_ICON_ID);
                    if icon_glyph_button(ui, icon, selected, CELL).clicked() {
                        picked = Some(icon.id);
                    }
                }
            });
            ui.spacing_mut().item_spacing = prev;
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_known_and_fallback() {
        assert_eq!(resolve("play").id, "play");
        assert_eq!(resolve("lightning").id, "lightning");
        assert_eq!(resolve("magnifying-glass").id, "magnifying-glass");
        assert_eq!(resolve("").id, DEFAULT_ICON_ID);
        assert_eq!(resolve("nope").id, DEFAULT_ICON_ID);
    }

    #[test]
    fn catalog_ids_unique_and_nonempty() {
        let icons = catalog();
        assert!(icons.len() > 1000);
        let mut seen = std::collections::BTreeSet::new();
        for icon in icons {
            assert!(!icon.id.is_empty());
            assert!(!icon.glyph.is_empty());
            assert!(seen.insert(icon.id), "duplicate icon id {}", icon.id);
        }
        assert!(seen.contains(DEFAULT_ICON_ID));
    }

    #[test]
    fn kebab_and_humanize() {
        assert_eq!(to_kebab("MAGNIFYING_GLASS"), "magnifying-glass");
        assert_eq!(humanize("magnifying-glass"), "Magnifying Glass");
    }

    #[test]
    fn paint_style_defaults_match_brand() {
        let s = OverlayPaintStyle::from_config(&OverlayButtonConfig::new("style", ""));
        assert!((s.corner_radius - 8.0).abs() < f32::EPSILON);
        assert!((s.border_width - 1.5).abs() < f32::EPSILON);
        assert_eq!(s.border, sqyre_ui_theme::PRIMARY);
        assert_eq!(s.bg.a(), 0);
        assert_eq!(s.icon, Color32::from_rgb(0xf5, 0xe6, 0xc0));
        assert_eq!(s.icon_hover, sqyre_ui_theme::PRIMARY);
        assert!(!s.brand);
    }

    #[test]
    fn paint_style_brand_for_hub_and_sqyre_icon() {
        let mut hub = OverlayButtonConfig::new(QUICK_ACCESS_HUB_ID, "");
        hub.icon = QUICK_ACCESS_HUB_ICON.into();
        assert!(OverlayPaintStyle::from_config(&hub).brand);

        let mut branded = OverlayButtonConfig::new("other", "");
        branded.icon = QUICK_ACCESS_HUB_ICON.into();
        assert!(OverlayPaintStyle::from_config(&branded).brand);

        let mut plain = OverlayButtonConfig::new("macro_btn", "");
        plain.icon = "play".into();
        assert!(!OverlayPaintStyle::from_config(&plain).brand);
    }

    #[test]
    fn style_preview_paints_brand_image_not_phosphor_glyph() {
        let ctx = egui::Context::default();
        let mut hub = OverlayButtonConfig::new(QUICK_ACCESS_HUB_ID, "");
        hub.icon = QUICK_ACCESS_HUB_ICON.into();
        hub.border_width = 0.0;
        hub.border_alpha = 0;
        hub.bg_alpha = 0;
        let style = OverlayPaintStyle::from_config(&hub);
        assert!(style.brand);
        let icon = resolve(QUICK_ACCESS_HUB_ICON); // phosphor fallback id
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(200.0, 200.0),
            )),
            ..Default::default()
        };
        let out = ctx.run_ui(input, |ui| {
            style_preview_button(ui, icon, 48.0, &style);
        });
        let has_textured_mesh = out.shapes.iter().any(|c| match &c.shape {
            egui::Shape::Mesh(mesh) => mesh.texture_id != egui::TextureId::default(),
            _ => false,
        });
        assert!(
            has_textured_mesh,
            "hub style preview should blit the brand logo texture"
        );
        out.drop_without_applying_deltas();
    }
}
