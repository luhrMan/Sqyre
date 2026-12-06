//! Shared app shell (sqyre-lite layout, condensed): top toolbar + push side
//! panels + central middle. Pure structure; contents are caller-provided.
//! No app/persistence types; callers own collapse state + persistence.

use egui::{Id, Panel, Ui};

/// Default side-panel width; egui `PanelState` remembers resize afterward.
pub const SIDE_DEFAULT_W: f32 = 200.0;

/// **The** collapsible, resizable side panel. `panel` is `Panel::left/right`.
///
/// Bottom bar across the panel below content; per-panel top toolbar slot.
pub fn sqyre_side_panel(
    ui: &mut Ui,
    panel: Panel,
    is_expanded: &mut bool,
    add_panel_toolbar: impl FnOnce(&mut Ui),
    add_list: impl FnOnce(&mut Ui),
    add_panel_bottom: impl FnOnce(&mut Ui),
) {
    panel
        .default_size(SIDE_DEFAULT_W)
        .resizable(true)
        .frame(egui::Frame::side_top_panel(ui.style()))
        .show_collapsible(ui, is_expanded, |ui| {
            egui::Panel::top(ui.id().with("panel_toolbar")).show(ui, add_panel_toolbar);
            egui::Panel::bottom(ui.id().with("panel_bottom")).show(ui, add_panel_bottom);
            add_list(ui);
        });
}

/// **The** top toolbar (`Panel::top`, spans full width, added first; two rows).
///
/// Top row: caller `add_toolbar`. Bottom row: frameless collapse/expand left
/// (bottom-left) + right (bottom-right). `id` keys panels + state.
/// **The** simplified top toolbar (`Panel::top`, full width, added first; two rows).
///
/// Permanents: `add_brand` (top-left), `add_window_controls` (top-right),
/// frameless panel collapse/expand (row 2 left + right). **Page-specific
/// widgets populate the middle** of row 1 (`add_row1`) and row 2 (`add_row2`).
/// `id` keys panels + state. Caller owns persistence of `left/right_expanded`.
#[expect(
    clippy::too_many_arguments,
    reason = "shell permanents + page slots are independent FnOnce"
)]
pub fn sqyre_top_toolbar<A>(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    app: &mut A,
    add_brand: impl FnOnce(&mut Ui, &mut A),
    add_row1: impl FnOnce(&mut Ui, &mut A),
    add_window_controls: impl FnOnce(&mut Ui, &mut A),
    add_row2: impl FnOnce(&mut Ui, &mut A),
) {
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

/// Reusable one-page shell: top toolbar + collapsible left + right + central +
/// floating buttons + persistent left bottom strip. egui persisted state keyed
/// by `id`. Pure structure; contents caller-provided.
#[expect(
    clippy::too_many_arguments,
    reason = "shell regions are independent FnOnce slots"
)]
pub fn sqyre_main_page(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    add_toolbar: impl FnOnce(&mut Ui),
    add_left: impl FnOnce(&mut Ui),
    add_right: impl FnOnce(&mut Ui),
    add_center: impl FnOnce(&mut Ui),
    add_floating_buttons: impl FnOnce(&mut Ui),
    add_left_bottom: impl FnOnce(&mut Ui),
) {
    sqyre_top_toolbar(
        ui,
        id,
        left_expanded,
        right_expanded,
        &mut (),
        |_ui, _a| {},
        |ui, _a| add_toolbar(ui),
        |_ui, _a| {},
        |_ui, _a| {},
    );
    sqyre_side_panel(
        ui,
        Panel::left(id.with("left")),
        left_expanded,
        |_ui| {},
        add_left,
        add_left_bottom,
    );
    sqyre_side_panel(
        ui,
        Panel::right(id.with("right")),
        right_expanded,
        |_ui| {},
        add_right,
        |_ui| {},
    );
    egui::CentralPanel::default().show(ui, |ui| {
        let floating_bounds = ui.max_rect();
        crate::sqyre_scroll_area(crate::ScrollAxis::Vertical, crate::DragScroll::Never)
            .show(ui, add_center);
        egui::Area::new(id.with("floating_buttons"))
            .anchor(egui::Align2::RIGHT_BOTTOM, egui::Vec2::ZERO)
            .constrain_to(floating_bounds)
            .show(ui.ctx(), add_floating_buttons);
    });
}
