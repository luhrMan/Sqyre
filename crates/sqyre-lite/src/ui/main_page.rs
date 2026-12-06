//! [`sqyre_main_page`]: reusable "Main page" shell.

use eframe::egui;
use egui::{Align2, Area, CentralPanel, Id, Panel, Ui, Vec2};

use crate::ui::{sqyre_frameless_button, sqyre_scroll_area, sqyre_side_panel};
use crate::ui_vars::{
    COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP, COLLAPSE_RIGHT_ICON, COLLAPSE_RIGHT_TIP,
    DEFAULT_DRAG_SCROLL, EXPAND_LEFT_ICON, EXPAND_LEFT_TIP, EXPAND_RIGHT_ICON, EXPAND_RIGHT_TIP,
};

/// Reusable "Main page" shell. Scaffolding only; region contents are empty.
///
/// Layout (egui natives, panels push neighbors when expanded/resized):
/// - **Top toolbar** (`Panel::top`): spans the full window width; added first;
///   two rows. Top row: Sqyre brand icon top-left + caller `add_toolbar`.
///   Bottom row: frameless collapse/expand for the left panel bottom-left +
///   for the right panel bottom-right.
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
        ui.vertical(|ui| {
            // Top row: brand icon top-left + caller toolbar contents.
            ui.horizontal(|ui| {
                crate::brand::sqyre_brand_icon(ui);
                add_toolbar(ui);
            });

            // Bottom row: collapse/expand buttons bottom-left / bottom-right.
            ui.horizontal(|ui| {
                // Left-panel collapse/expand; bottom-left of the top panel.
                let (left_glyph, left_tip) = if left_expanded {
                    (COLLAPSE_LEFT_ICON, COLLAPSE_LEFT_TIP)
                } else {
                    (EXPAND_LEFT_ICON, EXPAND_LEFT_TIP)
                };
                if sqyre_frameless_button(ui, left_glyph, left_tip).clicked() {
                    left_expanded = !left_expanded;
                }

                // Right-panel collapse/expand; right-justified, bottom-right.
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
    use crate::ui_vars::BRAND_LABEL;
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
    fn collapse_buttons_bottom_left_and_bottom_right_of_top_panel() {
        let mut harness = harness();
        harness.run();

        let brand = harness.get_by_label(BRAND_LABEL).rect();
        let left = harness.get_by_label(COLLAPSE_LEFT_TIP).rect();
        let right = harness.get_by_label(COLLAPSE_RIGHT_TIP).rect();

        // Both collapse buttons on a bottom row below the top row (brand/toolbar).
        assert!(
            left.top() >= brand.bottom() - 1.0,
            "left collapse {left:?} should be on bottom row, brand {brand:?}"
        );
        assert!(
            (left.bottom() - right.bottom()).abs() < 1.0,
            "collapse buttons share bottom row: left {left:?} right {right:?}"
        );
        // Bottom-left + bottom-right justification.
        assert!(left.left() < WIN_W / 4.0, "left collapse {left:?}");
        assert!(
            right.right() > WIN_W * 3.0 / 4.0,
            "right collapse {right:?}"
        );
    }
}
