//! Barebones Sqyre UI, built from the ground up.
//!
//! Second, standalone UI (`sqyre-lite`), independent of `sqyre-app`.
//! Starts as an empty eframe/egui scaffold; grow it from here.

// Release GUI: no console window on Windows. Debug keeps a console for stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use sqyre_lite::ui::{self, nav, ui_vars};

fn main() -> eframe::Result<()> {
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
struct SqyreLite {
    /// Left-panel navigation scaffold.
    nav: nav::NavModel,
}

impl eframe::App for SqyreLite {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Scaffolding only: no content in any region yet.
        ui::sqyre_main_page(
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
