//! Page implementation (sqyre-lite): concrete app that builds the UI page.
//!
//! Uses the page layout [`sqyre_main_page`];
//! scaffolding only — no content in any region yet.

use eframe::egui;

use crate::ui::{nav, sqyre_main_page, ui_vars};

/// Run sqyre-lite: register egui-phosphor + apply theme, then the app.
pub fn run() -> eframe::Result<()> {
    eframe::run_native(
        "sqyre-lite",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            // Register egui-phosphor + apply sqyre-lite egui theme.
            ui_vars::apply_theme(&cc.egui_ctx);
            Ok(Box::new(SqyreLite {
                nav: nav::NavModel::new(vec![nav::NavItem::new(ui_vars::NAV_ICON, "Home")]),
            }))
        }),
    )
}

/// Application state.
pub struct SqyreLite {
    /// Left-panel navigation scaffold.
    nav: nav::NavModel,
}

impl eframe::App for SqyreLite {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Scaffolding only: no content in any region yet.
        sqyre_main_page(
            ui,
            egui::Id::new("main_page"),
            |_ui| {},                                                 // top toolbar
            |ui| nav::sqyre_nav_panel(ui, &mut self.nav, |_item| {}), // left panel navigation
            |_ui| {},                                                 // right panel
            |_ui| {},                                                 // middle pane
            |_ui| {},                                                 // floating buttons
        );
    }
}
