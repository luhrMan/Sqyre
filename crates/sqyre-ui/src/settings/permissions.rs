//! Permissions settings section.

use super::common::*;
use super::*;

impl SettingsUi {
    pub(super) fn draw_permissions(
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        rows: &mut SettingsRows<'_>,
        permissions: &mut dyn PermissionsSection,
    ) {
        if rows.shows(&PERMISSIONS_PANEL) {
            permissions.paint(ui, ctx);
        }
    }
}
