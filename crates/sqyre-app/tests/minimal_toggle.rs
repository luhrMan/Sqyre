//! Full `egui_kittest` coverage for the minimal toggle base widget.

use egui_kittest::kittest::Queryable;
use sqyre_ui::widgets::minimal_toggle::{minimal_toggle, MinimalToggleModel};

struct MinimalToggleApp {
    model: MinimalToggleModel,
}

impl eframe::App for MinimalToggleApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ui, |ui| {
            let _response = minimal_toggle(ui, &mut self.model);
        });
    }
}

#[test]
fn full_app_click_toggles_selected_and_click_again_restores() {
    let mut harness = egui_kittest::Harness::new_eframe(|_| MinimalToggleApp {
        model: MinimalToggleModel::new("Wi-Fi", false),
    });

    harness.run();
    assert!(!harness.state().model.is_selected());

    harness.get_by_label("Wi-Fi").click();
    harness.run();
    assert!(harness.state().model.is_selected());
    assert_eq!(harness.state().model.label(), "Wi-Fi");

    harness.get_by_label("Wi-Fi").click();
    harness.run();
    assert!(!harness.state().model.is_selected());
    assert_eq!(harness.state().model.label(), "Wi-Fi");
}
