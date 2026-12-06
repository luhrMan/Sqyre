//! Permissions settings section.

use super::common::*;
use super::*;

impl SettingsUi {
    pub(super) fn draw_permissions(
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        q: &str,
        section_hit: bool,
        permissions: &mut dyn PermissionsSection,
    ) {
        if !setting_visible(q, section_hit, PERMISSIONS_PANEL) {
            return;
        }
        permissions.paint(ui, ctx);
    }
}
