//! Barebones Sqyre UI, built from the ground up.
//!
//! Second, standalone UI (`sqyre-lite`), independent of `sqyre-app`.
//! Starts as an empty eframe/egui window; grow it from here.

// Release GUI: no console window on Windows. Debug keeps a console for stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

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
        egui::CentralPanel::default().show(ui, |_ui| {});
    }
}
