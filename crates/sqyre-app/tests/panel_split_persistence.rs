//! Side-panel layout persistence. Width lives in egui `PanelState`
//! (`resizable(true)`, `insert_persisted`); open/closed lives in `app_shell`.
//! No Sqyre app-level `*_split` / `left_frac` setting is written.

mod common;
use common::build_docs_harness;

const WIN: [f32; 2] = [1280.0, 800.0];
/// Drag the panel's leading edge this many px wider.
const WIDEN_PX: f32 = 120.0;

fn panel_size(ctx: &egui::Context, panel_id: &str) -> egui::Vec2 {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(panel_id))
        .expect("panel state")
        .outer_rect
        .size()
}

#[test]
fn panel_width_remembered_in_egui_panel_state() {
    let mut h = build_docs_harness(WIN, |_app| {});
    h.run_ok();
    let panel_id = "shell_main_right";
    let start_w = panel_size(&h.ctx, panel_id).x;

    let edge_x = h.ctx.content_rect().right() - start_w;
    let start = egui::pos2(edge_x + 2.0, WIN[1] / 2.0);
    let end = egui::pos2(edge_x - WIDEN_PX, WIN[1] / 2.0);
    h.hover_at(start);
    h.drag_at(start);
    h.hover_at(end);
    h.run_ok();
    h.drop_at(end);
    h.run_ok();

    let widened = panel_size(&h.ctx, panel_id).x;
    assert!(
        widened > start_w,
        "drag should widen panel {start_w} -> {widened}"
    );
    // egui persisted `PanelState` round-trips through egui memory.
    let raw = h.ctx.data_mut(|d| {
        d.get_persisted::<egui::containers::panel::PanelState>(egui::Id::new(panel_id))
            .expect("persisted panel state")
            .outer_rect
            .width()
    });
    assert!(
        (raw - widened).abs() < 2.0,
        "persisted {raw} vs panel {widened}"
    );
}
