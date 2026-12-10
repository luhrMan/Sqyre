//! Quick-access hub on the app side: fan open/close state and what each
//! satellite does when fired. Layout lives in [`sqyre_overlay::hub_overlay_buttons`].

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_domain::ProgramEntityKind;
use sqyre_overlay::{HubAction, HUB_FAN_ANIM_SECS};
use sqyre_persist::QUICK_ACCESS_HUB_ID;
use sqyre_ui::data_editor::EditorTab;

/// Edge hub radial fan animation state (owned by [`SqyreApp`]).
#[derive(Debug, Default)]
pub(crate) struct QuickAccessFan {
    /// Fan is open (satellites travel toward rested slots).
    pub expanded: bool,
    /// Fan progress at the start of the current open/close transition.
    pub fan_from: f32,
    /// When the current fan transition started (`None` = settled at target).
    pub anim_start: Option<std::time::Instant>,
}

impl SqyreApp {
    /// True when the pending fire token is the hub face (toggle expand).
    fn is_quick_access_hub_token(name: &str) -> bool {
        name.trim() == QUICK_ACCESS_HUB_ID
    }

    pub(crate) fn toggle_quick_access_fan(&mut self, ctx: &egui::Context) {
        self.begin_quick_access_fan_anim();
        self.quick_access.expanded = !self.quick_access.expanded;
        // Wake once so sync forwards the new expand flag; travel runs on the host.
        ctx.request_repaint();
    }

    pub(crate) fn close_quick_access_fan(&mut self) {
        if self.quick_access.expanded {
            self.begin_quick_access_fan_anim();
        }
        self.quick_access.expanded = false;
    }

    /// Snap the fan shut without playing the collapse motion (mode switches).
    pub(crate) fn snap_quick_access_fan_closed(&mut self) {
        self.quick_access.expanded = false;
        self.quick_access.fan_from = 0.0;
        self.quick_access.anim_start = None;
    }

    /// Wall-clock fan progress (logic only — visuals are host-driven).
    pub(crate) fn quick_access_fan_t(&self) -> f32 {
        let target = if self.quick_access.expanded { 1.0 } else { 0.0 };
        let Some(start) = self.quick_access.anim_start else {
            return target;
        };
        let u = (start.elapsed().as_secs_f32() / HUB_FAN_ANIM_SECS).clamp(0.0, 1.0);
        self.quick_access.fan_from + (target - self.quick_access.fan_from) * u
    }

    fn begin_quick_access_fan_anim(&mut self) {
        self.quick_access.fan_from = self.quick_access_fan_t();
        self.quick_access.anim_start = Some(std::time::Instant::now());
    }

    /// Esc collapses an open fan.
    pub(crate) fn poll_quick_access_escape(&mut self, ctx: &egui::Context) {
        if !self.quick_access.expanded && self.quick_access_fan_t() <= 0.001 {
            return;
        }
        sqyre_hotkeys::claim_popup_escape(true);
        if sqyre_hotkeys::take_popup_escape() {
            self.close_quick_access_fan();
            ctx.request_repaint();
        }
    }

    pub(crate) fn dispatch_quick_access_token(&mut self, token: &str, ctx: &egui::Context) -> bool {
        if Self::is_quick_access_hub_token(token) {
            self.toggle_quick_access_fan(ctx);
            return true;
        }
        if token.trim() == sqyre_persist::QUICK_ACCESS_HUB_DISMISS {
            self.close_quick_access_fan();
            ctx.request_repaint();
            return true;
        }
        let Some(action) = HubAction::from_token(token) else {
            return false;
        };
        // Satellites fire only when the fan is fully open (host also empties hits).
        if (self.quick_access_fan_t() - 1.0).abs() > 0.001 || !self.quick_access.expanded {
            return true;
        }
        self.close_quick_access_fan();
        self.dispatch_quick_access(action, ctx);
        true
    }

    pub(crate) fn dispatch_quick_access(&mut self, action: HubAction, ctx: &egui::Context) {
        match action {
            HubAction::NewPoint => {
                self.quick_access_new_entity(EditorTab::Entity(ProgramEntityKind::Point), ctx)
            }
            HubAction::NewSearchArea => {
                self.quick_access_new_entity(EditorTab::Entity(ProgramEntityKind::SearchArea), ctx)
            }
            HubAction::ScreenCap => self.quick_access_screen_cap(),
            HubAction::ToggleWindow => self.quick_access_toggle_window(ctx),
        }
    }

    fn quick_access_new_entity(&mut self, tab: EditorTab, ctx: &egui::Context) {
        crate::shell::navigate_to(self, crate::shell::Page::DataEditor);
        self.refresh_focused_program_hint();
        self.data_editor
            .open_new(tab, crate::data_editor_ctx!(self, ctx));
    }

    fn quick_access_screen_cap(&mut self) {
        crate::shell::navigate_to(self, crate::shell::Page::DataEditor);
        self.refresh_focused_program_hint();
        self.data_editor.open_tab(
            EditorTab::ScreenCap,
            self.workspace.library.catalog(),
            self.settings_ui.settings(),
        );
        self.data_editor.prefer_focused_program_for_new(
            sqyre_persist::CatalogView::from(self.workspace.library.catalog()),
            self.settings_ui.settings(),
        );
        if !self.hotkey.screen_click.is_armed() {
            self.hotkey.screen_click.arm_search_area();
            self.data_editor
                .status_banner
                .set_ok("Screen Cap: click two corners to capture.");
        }
    }

    fn quick_access_toggle_window(&mut self, ctx: &egui::Context) {
        {
            // Visible but not front → raise/focus. Hide only when Sqyre is in view.
            let focused = self.overlay.macro_overlay.sqyre_focused();
            if hub_toggle_focuses(self.tray.application_hidden(), focused) {
                self.tray.show(ctx);
                return;
            }
            self.tray.toggle_visible(ctx);
        }
    }
}

/// Hub eye: focus when mapped but Sqyre is not front; otherwise show/hide toggle.
pub(crate) fn hub_toggle_focuses(application_hidden: bool, sqyre_focused: bool) -> bool {
    !application_hidden && !sqyre_focused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hub_eye_focuses_when_visible_but_unfocused() {
        assert!(hub_toggle_focuses(false, false));
        assert!(!hub_toggle_focuses(false, true), "hide when Sqyre is front");
        assert!(!hub_toggle_focuses(true, false), "show when hidden");
        assert!(!hub_toggle_focuses(true, true), "show when hidden");
    }
}
