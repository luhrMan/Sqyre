//! Barebones Sqyre UI, built from the ground up.
//!
//! Second, standalone UI (`sqyre-lite`), independent of `sqyre-app`.
//! Starts as an empty eframe/egui scaffold; grow it from here.

// Release GUI: no console window on Windows. Debug keeps a console for stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    eframe::run_native(
        "sqyre-lite",
        eframe::NativeOptions::default(),
        Box::new(|_cc| Ok(Box::new(SqyreLite))),
    )
}

/// Application state. Empty for now.
struct SqyreLite;

impl eframe::App for SqyreLite {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Scaffolding only: no content in any region yet.
        ui::sqyre_main_page(
            ui,
            egui::Id::new("main_page"),
            |_ui| {}, // top toolbar
            |_ui| {}, // left panel
            |_ui| {}, // right panel
            |_ui| {}, // middle pane
            |_ui| {}, // floating buttons
        );
    }
}
