//! `sqyre_side_panel` (parent widget) for BOTH panes: collapsible, resizable,
//! width clamped to 20%..50% of window, per-panel top toolbar + scrollable list.

use std::sync::{Arc, Mutex};

use eframe::egui::{self, Id};
use sqyre_lite::ui::sqyre_side_panel;

fn render_both(slot: Arc<Mutex<Option<egui::Context>>>) -> egui_kittest::Harness<'static, ()> {
    egui_kittest::Harness::new_ui(move |ui| {
        *slot.lock().unwrap() = Some(ui.ctx().clone());
        let mut expanded = true;
        sqyre_side_panel(
            ui,
            egui::Panel::left(Id::new("left")),
            &mut expanded,
            |_| {},
            |_| {},
            |_| {},
        );
        let mut expanded = true;
        sqyre_side_panel(
            ui,
            egui::Panel::right(Id::new("right")),
            &mut expanded,
            |_| {},
            |_| {},
            |_| {},
        );
    })
}

#[test]
fn both_panes_render_within_width_clamp() {
    let slot: Arc<Mutex<Option<egui::Context>>> = Arc::new(Mutex::new(None));
    let mut harness = render_both(slot.clone());
    harness.run();
    harness.run();

    let ctx = slot.lock().unwrap().clone().expect("ctx");
    let win = ctx.viewport_rect().width();
    let min = 0.20 * win;
    let max = 0.50 * win;

    for id in [Id::new("left"), Id::new("right")] {
        let st =
            egui::PanelState::load(&ctx, id).unwrap_or_else(|| panic!("panel {id:?} rendered"));
        let w = st.outer_rect.width();
        assert!(w >= min - 1.0, "{id:?} width {w} >= min {min}");
        assert!(w <= max + 1.0, "{id:?} width {w} <= max {max}");
    }
}
