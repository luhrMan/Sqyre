//! Shared app shell (sqyre-lite layout, condensed): top toolbar + push side
//! panels + central middle. Pure structure; contents are caller-provided.
//! No app/persistence types; callers own collapse state + persistence.

use egui::{Id, Panel, Ui};

/// Default side-panel width; egui `PanelState` remembers resize afterward.
pub const SIDE_DEFAULT_W: f32 = 200.0;

/// **The** collapsible, resizable side panel. `panel` is `Panel::left/right`.
///
/// Bottom bar across the panel below content; per-panel top toolbar slot.
pub fn sqyre_side_panel<A>(
    ui: &mut Ui,
    panel: Panel,
    is_expanded: &mut bool,
    app: &mut A,
    add_panel_toolbar: impl FnOnce(&mut Ui, &mut A),
    add_list: impl FnOnce(&mut Ui, &mut A),
    add_panel_bottom: impl FnOnce(&mut Ui, &mut A),
) {
    panel
        .default_size(SIDE_DEFAULT_W)
        .resizable(true)
        .frame(egui::Frame::side_top_panel(ui.style()))
        .show_collapsible(ui, is_expanded, |ui| {
            egui::Panel::top(ui.id().with("panel_toolbar"))
                .show(ui, |ui| add_panel_toolbar(ui, app));
            egui::Panel::bottom(ui.id().with("panel_bottom"))
                .show(ui, |ui| add_panel_bottom(ui, app));
            add_list(ui, app);
        });
}

type Slot<'a, A> = Box<dyn FnOnce(&mut Ui, &mut A) + 'a>;

/// Named top-toolbar slots; replaces a long positional `FnOnce` list.
pub struct ToolbarSlots<'a, A> {
    pub add_brand: Slot<'a, A>,
    pub add_row1: Slot<'a, A>,
    pub add_window_controls: Slot<'a, A>,
    pub add_row2: Slot<'a, A>,
}

impl<'a, A> ToolbarSlots<'a, A> {
    pub fn empty() -> Self {
        Self {
            add_brand: Box::new(|_, _| {}),
            add_row1: Box::new(|_, _| {}),
            add_row2: Box::new(|_, _| {}),
            add_window_controls: Box::new(|_, _| {}),
        }
    }
}

/// **The** simplified top toolbar (`Panel::top`, full width, added first; two rows).
///
/// Permanents: `add_brand` (top-left), `add_window_controls` (top-right),
/// frameless panel collapse/expand (row 2 left + right). **Page-specific
/// widgets populate the middle** of row 1 (`add_row1`) and row 2 (`add_row2`).
/// `id` keys panels + state. Caller owns persistence of `left/right_expanded`.
pub fn sqyre_top_toolbar<'a, A>(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    app: &mut A,
    slots: ToolbarSlots<'a, A>,
) {
    let ToolbarSlots {
        add_brand,
        add_row1,
        add_window_controls,
        add_row2,
    } = slots;
    Panel::top(id.with("toolbar")).show(ui, |ui| {
        ui.vertical(|ui| {
            // Row 1: brand (left) + page widgets (middle) + window controls (right).
            ui.horizontal(|ui| {
                add_brand(ui, app);
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Center)
                        .with_main_align(egui::Align::Center)
                        .with_main_justify(true),
                    |ui| add_row1(ui, app),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    add_window_controls(ui, app)
                });
            });
            // Row 2: panel collapse left + page widgets (middle) + collapse right.
            ui.horizontal(|ui| {
                if crate::sqyre_frameless_button(
                    ui,
                    if *left_expanded { "◀" } else { "▶" },
                    if *left_expanded {
                        "Collapse left panel"
                    } else {
                        "Expand left panel"
                    },
                )
                .clicked()
                {
                    *left_expanded = !*left_expanded;
                }
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Center)
                        .with_main_align(egui::Align::Center)
                        .with_main_justify(true),
                    |ui| add_row2(ui, app),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::sqyre_frameless_button(
                        ui,
                        if *right_expanded { "▶" } else { "◀" },
                        if *right_expanded {
                            "Collapse right panel"
                        } else {
                            "Expand right panel"
                        },
                    )
                    .clicked()
                    {
                        *right_expanded = !*right_expanded;
                    }
                });
            });
        });
    });
}

/// Named one-page shell slots; replaces a long positional `FnOnce` list.
pub struct ShellSlots<'a, A> {
    pub toolbar: ToolbarSlots<'a, A>,
    pub add_left: Slot<'a, A>,
    pub add_right: Slot<'a, A>,
    pub add_center: Slot<'a, A>,
    pub add_floating_buttons: Slot<'a, A>,
    pub add_left_bottom: Slot<'a, A>,
}

/// Reusable one-page shell: top toolbar + collapsible left + right + central +
/// floating buttons + persistent left bottom strip. egui persisted state keyed
/// by `id`. Pure structure; contents caller-provided. `app` context threaded
/// to each slot; `left_expanded`/`right_expanded` synced by caller.
pub fn sqyre_main_page<'a, A>(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    app: &mut A,
    slots: ShellSlots<'a, A>,
) {
    let ShellSlots {
        toolbar,
        add_left,
        add_right,
        add_center,
        add_floating_buttons,
        add_left_bottom,
    } = slots;
    sqyre_top_toolbar(ui, id, left_expanded, right_expanded, app, toolbar);
    sqyre_side_panel(
        ui,
        Panel::left(id.with("left")),
        left_expanded,
        app,
        |_ui, _a| {},
        |ui, a| add_left(ui, a),
        |ui, a| add_left_bottom(ui, a),
    );
    sqyre_side_panel(
        ui,
        Panel::right(id.with("right")),
        right_expanded,
        app,
        |_ui, _a| {},
        |ui, a| add_right(ui, a),
        |_ui, _a| {},
    );
    egui::CentralPanel::default().show(ui, |ui| {
        crate::sqyre_scroll_area(crate::ScrollAxis::Vertical, crate::DragScroll::Never)
            .show(ui, |ui| add_center(ui, app));
        add_floating_buttons(ui, app);
    });
}

/// Floating control strip pinned inside `rect`'s bottom-right corner — replaces
/// a reserved footer row without consuming layout height. `add_contents` paints
/// right-to-left (first widget at the right edge). Spacing uses egui
/// `window_margin` once for inner padding; no shadow; no outer border — inner
/// controls own their own border state.
///
/// Lists under a floating Save should fill remaining height rather than
/// reserving a dead band — the strip overlays the scroll edge.
pub fn float_bottom_right(ui: &mut Ui, rect: egui::Rect, add_contents: impl FnOnce(&mut Ui)) {
    let margin = ui.spacing().window_margin;
    let strip_h = ui.spacing().interact_size.y + f32::from(margin.top) + f32::from(margin.bottom);
    let strip =
        egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - strip_h), rect.max);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    egui::Frame::window(ui.style())
        .shadow(egui::Shadow::NONE)
        .stroke(egui::Stroke::NONE)
        .show(&mut child, add_contents);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn float_bottom_right_has_no_outer_border() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 120.0));
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                float_bottom_right(ui, screen, |_ui| {});
            },
        );
        let outer_border = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => rect.stroke.width > 0.0,
            _ => false,
        });
        out.drop_without_applying_deltas();
        // Empty contents prove the strip itself adds no bordered frame.
        assert!(!outer_border, "floating strip must not add an outer border");
    }

    #[test]
    fn dirty_action_button_focus_does_not_add_second_border() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(200.0, 120.0));
        let raw_input = || egui::RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        };

        // First frame requests keyboard focus; second frame paints the focused state.
        let out = ctx.run_ui(raw_input(), |ui| {
            crate::dirty_action_button(ui, "Save", true).request_focus();
        });
        out.drop_without_applying_deltas();

        let out = ctx.run_ui(raw_input(), |ui| {
            let _ = crate::dirty_action_button(ui, "Save", true);
        });
        let bordered_rects = out
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => rect.stroke.width > 0.0,
                _ => false,
            })
            .count();
        out.drop_without_applying_deltas();

        assert_eq!(
            bordered_rects, 1,
            "focused dirty action should paint one border: focus ring, not accent stroke + focus ring"
        );
    }
}
