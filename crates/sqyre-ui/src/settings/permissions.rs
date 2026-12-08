//! Permissions settings section.

use super::common::*;
use super::*;

settings_section! {
    PERMISSIONS_SECTION "Permissions" ["permissions", "permission", "screen recording", "input group", "bazzite", "atomic", "hotkeys", "portal", "wayland", "access", "revoke"] if permissions_offered {
        PERMISSIONS_ROWS "" [] => SettingsUi::draw_permissions {
            PERMISSIONS_PANEL ["permissions", "screen recording", "input device", "input group", "global shortcuts", "hotkeys", "automation", "usermod", "portal", "wayland", "evdev", "revoke", "accessibility", "notifications"],
        }
    }
}

/// The shell supplied a Permissions section.
fn permissions_offered(avail: Avail) -> bool {
    avail.permissions
}

impl SettingsUi {
    fn draw_permissions(&mut self, cx: &mut SectionCx<'_, '_>) {
        let ctx = cx.ui.ctx().clone();
        if let Some(permissions) = cx.permissions.as_deref_mut() {
            if cx.rows.shows(&PERMISSIONS_PANEL) {
                permissions.paint(cx.ui, &ctx);
            }
        }
    }
}
