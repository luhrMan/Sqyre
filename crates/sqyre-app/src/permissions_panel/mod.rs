//! User Settings → Permissions. Desktop runs the capability probe; Android lists the
//! system permissions the phone shell needs.

use eframe::egui;

#[cfg(target_os = "android")]
mod android;
#[cfg(not(target_os = "android"))]
mod desktop;

#[cfg(target_os = "android")]
pub use android::PermissionsPanel;
#[cfg(not(target_os = "android"))]
pub use desktop::PermissionsPanel;

impl sqyre_ui::settings::PermissionsSection for PermissionsPanel {
    fn paint(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        PermissionsPanel::paint(self, ui, ctx);
    }

    fn has_missing(&self) -> bool {
        PermissionsPanel::has_missing(self)
    }
}
