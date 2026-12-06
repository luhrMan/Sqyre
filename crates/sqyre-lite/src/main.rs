//! Barebones Sqyre UI, built from the ground up.
//!
//! Second, standalone UI (`sqyre-lite`), independent of `sqyre-app`.
//! Starts as an empty eframe/egui scaffold; grow it from here.

// Release GUI: no console window on Windows. Debug keeps a console for stderr.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() -> eframe::Result<()> {
    sqyre_lite::ui::construction::run()
}
