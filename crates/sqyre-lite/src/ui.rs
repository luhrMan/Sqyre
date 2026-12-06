//! Sqyre egui-native constructors (sqyre-lite).
//!
//! Only `egui` natives are used. Natives that appear more than once are
//! extracted here so future edits apply everywhere.

use eframe::egui;
use egui::scroll_area::{DragScroll, ScrollSource};
use egui::{Align2, Area, CentralPanel, Id, Panel, ScrollArea, Ui, Vec2};

use crate::ui_vars::{
    BRAND_ICON, BRAND_ICON_SIZE, BRAND_LABEL, BRAND_TEXTURE_KEY, COLLAPSE_LEFT_ICON,
    COLLAPSE_LEFT_TIP, COLLAPSE_RIGHT_ICON, COLLAPSE_RIGHT_TIP, DEFAULT_DRAG_SCROLL,
    EXPAND_LEFT_ICON, EXPAND_LEFT_TIP, EXPAND_RIGHT_ICON, EXPAND_RIGHT_TIP, PANEL_MAX_FRAC,
    PANEL_MIN_FRAC,
};

/// Only-`egui` `ScrollArea`, pre-configured with Sqyre defaults.
///
/// `drag` controls click-drag scrolling; pass [`DragScroll::Never`] to disable.
pub fn sqyre_scroll_area(drag: DragScroll) -> ScrollArea {
    ScrollArea::vertical().scroll_source(ScrollSource {
        drag,
        ..Default::default()
    })
}

/// Frameless icon button (no background); `tip` is hover text + accessibility name.
pub fn sqyre_frameless_button(ui: &mut Ui, glyph: &str, tip: &str) -> egui::Response {
    let response = ui.add(egui::Button::new(glyph).frame(false));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, tip));
    response.on_hover_text(tip)
}

/// Only-`egui` Sqyre brand icon, rendered `BRAND_ICON_SIZE` square.
/// Decoded once and cached as an egui texture keyed by `BRAND_TEXTURE_KEY`.
pub fn sqyre_brand_icon(ui: &mut Ui) -> egui::Response {
    let ctx = ui.ctx().clone();
    let cache_key = Id::new(BRAND_TEXTURE_KEY);
    let texture = ctx
        .data(|d| d.get_temp::<egui::TextureHandle>(cache_key))
        .unwrap_or_else(|| {
            let image = image::load_from_memory(BRAND_ICON)
                .expect("embedded Sqyre brand PNG must decode")
                .to_rgba8();
            let size = [image.width() as usize, image.height() as usize];
            let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
            let texture = ctx.load_texture(BRAND_TEXTURE_KEY, color, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(cache_key, texture.clone()));
            texture
        });
    let image = egui::Image::from_texture(egui::load::SizedTexture::new(
        texture.id(),
        texture.size_vec2(),
    ))
    .fit_to_exact_size(Vec2::splat(BRAND_ICON_SIZE))
    .alt_text(BRAND_LABEL);
    ui.add(image)
}

/// Reusable "Main page" shell. Scaffolding only; region contents are empty.
///
/// Layout (egui natives, panels push neighbors when expanded/resized):
/// - **Top toolbar** (`Panel::top`): spans the full window width; added first.
///   A Sqyre brand icon sits top-left; a frameless collapse/expand control for
///   the left panel sits below it (left-justified); caller `add_toolbar`
///   contents render between; a frameless collapse/expand control for the
///   right panel is right-justified.
/// - **Left panel** (`Panel::left`): collapsible, resizable, initially expanded;
///   width clamped to `PANEL_MIN_FRAC`..`PANEL_MAX_FRAC` of window width.
/// - **Right panel** (`Panel::right`): collapsible, resizable, initially expanded;
///   width clamped to `PANEL_MIN_FRAC`..`PANEL_MAX_FRAC` of window width.
/// - **Middle pane** (`CentralPanel`): pushed inward by toolbar + side panels.
/// - **Floating buttons** (`Area`, `Align2::RIGHT_BOTTOM`): bottom-right just
///   left of the right panel; pushed when the right panel grows/shrinks.
///
/// Collapsible state uses egui's own persisted storage keyed by `id`.
/// Scrollable regions go through [`sqyre_scroll_area`].
pub fn sqyre_main_page(
    ui: &mut Ui,
    id: Id,
    add_toolbar: impl FnOnce(&mut Ui),
    add_left: impl FnOnce(&mut Ui),
    add_right: impl FnOnce(&mut Ui),
    add_center: impl FnOnce(&mut Ui),
    add_floating_buttons: impl FnOnce(&mut Ui),
) {
    let left_key = id.with("left_expanded");
    let right_key = id.with("right_expanded");
    let mut left_expanded = panel_expanded(ui, left_key, true);
    let mut right_expanded = panel_expanded(ui, right_key, true);

    // Top toolbar spans the whole window width: added before any side panel.
    Panel::top(id.with("toolbar")).show(ui, |ui| {
        ui.horizontal(|ui| {
            // Left-justified cluster: brand icon on top, collapse-toggle below.
            ui.vertical(|ui| {
                sqyre_brand_icon(ui);
                // Collapse/expand the left panel; sits below the brand icon.
                let (left_glyph, left_tip) = if left_expanded {
                    (COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP)
                } else {
                    (EXPAND_LEFT_ICON, EXPAND_LEFT_TIP)
                };
                if sqyre_frameless_button(ui, left_glyph, left_tip).clicked() {
                    left_expanded = !left_expanded;
                }
            });

            // Caller toolbar contents sit between the brand cluster and right toggle.
            add_toolbar(ui);

            // Right-justified last control: collapse/expand the right panel.
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (right_glyph, right_tip) = if right_expanded {
                    (COLLAPSE_RIGHT_ICON, COLLAPSE_RIGHT_TIP)
                } else {
                    (EXPAND_RIGHT_ICON, EXPAND_RIGHT_TIP)
                };
                if sqyre_frameless_button(ui, right_glyph, right_tip).clicked() {
                    right_expanded = !right_expanded;
                }
            });
        });
    });

    sqyre_side_panel(
        ui,
        Panel::left(id.with("left")),
        &mut left_expanded,
        |_ui| {},
        add_left,
    );
    set_panel_expanded(ui, left_key, left_expanded);

    sqyre_side_panel(
        ui,
        Panel::right(id.with("right")),
        &mut right_expanded,
        |_ui| {},
        add_right,
    );
    set_panel_expanded(ui, right_key, right_expanded);

    CentralPanel::default().show(ui, |ui| {
        // Bounds of the middle pane (after toolbar + side panels reserve space).
        let floating_bounds = ui.max_rect();
        sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, add_center);

        // Floating buttons: bottom-right, just left of the right panel.
        Area::new(id.with("floating_buttons"))
            .anchor(Align2::RIGHT_BOTTOM, Vec2::ZERO)
            .constrain_to(floating_bounds)
            .show(ui.ctx(), add_floating_buttons);
    });
}

/// Only-`egui` collapsible, resizable side panel, clamped to
/// [`PANEL_MIN_FRAC`]..[`PANEL_MAX_FRAC`] of current window width.
/// Contents are scrollable via [`sqyre_scroll_area`].
pub fn sqyre_side_panel(
    ui: &mut Ui,
    panel: Panel,
    is_expanded: &mut bool,
    add_panel_toolbar: impl FnOnce(&mut Ui),
    add_list: impl FnOnce(&mut Ui),
) {
    // Full window width (not `content_rect`, which shrinks as panels are added).
    let window_width = ui.ctx().viewport_rect().width();
    panel
        .resizable(true)
        .min_size(PANEL_MIN_FRAC * window_width)
        .max_size(PANEL_MAX_FRAC * window_width)
        .show_collapsible(ui, is_expanded, |ui| {
            sqyre_panel_top(ui, add_panel_toolbar); // per-panel top toolbar
            sqyre_list(ui, add_list); // contents are lists
        });
}

/// Only-`egui` per-panel top toolbar (`Panel::top` inside a side panel).
pub fn sqyre_panel_top(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    Panel::top(ui.id().with("panel_toolbar")).show(ui, add_contents);
}

/// Only-`egui` scrollable list: vertical stack inside [`sqyre_scroll_area`].
pub fn sqyre_list(ui: &mut Ui, add_items: impl FnOnce(&mut Ui)) {
    sqyre_scroll_area(DEFAULT_DRAG_SCROLL).show(ui, |ui| ui.vertical(add_items));
}

fn panel_expanded(ui: &Ui, key: Id, default: bool) -> bool {
    ui.ctx()
        .data_mut(|d| d.get_persisted(key))
        .unwrap_or(default)
}

fn set_panel_expanded(ui: &Ui, key: Id, expanded: bool) {
    ui.ctx().data_mut(|d| d.insert_persisted(key, expanded));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    const WIN_W: f32 = 800.0;
    const WIN_H: f32 = 600.0;
    const PAGE_ID: &str = "test_page";

    fn harness() -> egui_kittest::Harness<'static, ()> {
        egui_kittest::Harness::builder()
            .with_size(egui::Vec2::new(WIN_W, WIN_H))
            .build_ui(|ui| {
                ui.style_mut().animation_time = 0.0;
                sqyre_main_page(
                    ui,
                    Id::new(PAGE_ID),
                    |_ui| {},
                    |ui| {
                        ui.label("LEFT_PANEL_CONTENT");
                    },
                    |ui| {
                        ui.label("RIGHT_PANEL_CONTENT");
                    },
                    |_ui| {},
                    |_ui| {},
                );
            })
    }

    fn panel_flag(ctx: &egui::Context, key: &str) -> Option<bool> {
        ctx.data_mut(|d| d.get_persisted::<bool>(Id::new(PAGE_ID).with(key)))
    }

    #[test]
    fn toolbar_toggle_collapses_and_expands_left_panel() {
        let mut harness = harness();
        harness.run();
        assert!(harness.query_by_label("LEFT_PANEL_CONTENT").is_some());
        assert_eq!(panel_flag(&harness.ctx, "left_expanded"), Some(true));

        harness.get_by_label(COLLAPSE_LEFT_TIP).click();
        harness.run();
        assert!(harness.query_by_label("LEFT_PANEL_CONTENT").is_none());
        assert_eq!(panel_flag(&harness.ctx, "left_expanded"), Some(false));
        // Toggle now offers expand.
        assert!(harness.query_by_label(COLLAPSE_LEFT_TIP).is_none());

        harness.get_by_label(EXPAND_LEFT_TIP).click();
        harness.run();
        assert!(harness.query_by_label("LEFT_PANEL_CONTENT").is_some());
        assert_eq!(panel_flag(&harness.ctx, "left_expanded"), Some(true));
    }

    #[test]
    fn toolbar_toggle_collapses_and_expands_right_panel() {
        let mut harness = harness();
        harness.run();
        assert!(harness.query_by_label("RIGHT_PANEL_CONTENT").is_some());
        assert_eq!(panel_flag(&harness.ctx, "right_expanded"), Some(true));

        harness.get_by_label(COLLAPSE_RIGHT_TIP).click();
        harness.run();
        assert!(harness.query_by_label("RIGHT_PANEL_CONTENT").is_none());
        assert_eq!(panel_flag(&harness.ctx, "right_expanded"), Some(false));
        assert!(harness.query_by_label(COLLAPSE_RIGHT_TIP).is_none());

        harness.get_by_label(EXPAND_RIGHT_TIP).click();
        harness.run();
        assert!(harness.query_by_label("RIGHT_PANEL_CONTENT").is_some());
        assert_eq!(panel_flag(&harness.ctx, "right_expanded"), Some(true));
    }

    #[test]
    fn left_toggle_is_left_justified_and_right_toggle_is_right_justified() {
        let mut harness = harness();
        harness.run();

        let left = harness.get_by_label(COLLAPSE_LEFT_TIP).rect();
        let right = harness.get_by_label(COLLAPSE_RIGHT_TIP).rect();

        // Left control hugs the left edge; right control hugs the right edge.
        assert!(
            left.left() < WIN_W / 4.0,
            "left toggle at {left:?}, window width {WIN_W}"
        );
        assert!(
            right.right() > WIN_W * 3.0 / 4.0,
            "right toggle at {right:?}, window width {WIN_W}"
        );
        assert!(
            left.left() < right.left(),
            "left toggle {left:?} should precede right toggle {right:?}"
        );
    }

    #[test]
    fn brand_icon_top_left_with_collapse_toggle_below() {
        let mut harness = harness();
        harness.run();

        let brand = harness.get_by_label(BRAND_LABEL).rect();
        let left = harness.get_by_label(COLLAPSE_LEFT_TIP).rect();

        // Brand icon hugs the top-left; collapse-toggle sits below it.
        assert!(
            brand.left() < WIN_W / 4.0,
            "brand at {brand:?}, window width {WIN_W}"
        );
        assert!(
            left.left() < WIN_W / 4.0,
            "left toggle at {left:?}, window width {WIN_W}"
        );
        assert!(
            left.top() >= brand.bottom() - 1.0,
            "collapse-toggle {left:?} should sit below brand {brand:?}"
        );
    }

    #[test]
    fn panel_toggle_buttons_have_no_background() {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            sqyre_frameless_button(ui, COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP);
        });
        let has_filled_rect = output.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT
            )
        });
        output.drop_without_applying_deltas();
        assert!(
            !has_filled_rect,
            "frameless button must paint no background"
        );
    }
}
