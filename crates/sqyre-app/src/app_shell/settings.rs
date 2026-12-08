//! Settings-mode shell: search + section nav left, body middle, right panel.

use eframe::egui;

use crate::SqyreApp;
use sqyre_ui::layout::{PanelSlots, ShellPage};
use sqyre_ui::settings::{PermissionsSection, SettingsServices};
use sqyre_ui::widgets::status_banner::StatusBanner;

/// Settings: search + sections left, section body center, right panel (empty
/// for now — later advanced options for the basic settings).
pub struct SettingsShell;

impl ShellPage<SqyreApp> for SettingsShell {
    fn left(&self) -> PanelSlots<'static, SqyreApp> {
        PanelSlots {
            add_top: Some(Box::new(|ui, app| add_left_top(app, ui))),
            add_middle: Box::new(|ui, app| add_left(app, ui)),
            add_bottom: None,
        }
    }
    fn status<'s>(&self, app: &'s SqyreApp) -> Option<&'s StatusBanner> {
        Some(&app.settings_ui.status_banner)
    }
    fn right(&self, _app: &SqyreApp) -> PanelSlots<'static, SqyreApp> {
        right_panel()
    }
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        central(app, ui);
    }
    fn finish(&self, app: &mut SqyreApp, _right_open: bool) {
        if !app.settings_ui.open {
            app.shell.navigate_to(super::Page::MacroPage);
        }
    }
}

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
    app.settings_ui.open = true;
    #[cfg(feature = "native-runtime")]
    let permissions: Option<&dyn PermissionsSection> = Some(&app.permissions);
    #[cfg(not(feature = "native-runtime"))]
    let permissions: Option<&dyn PermissionsSection> = None;
    app.settings_ui.paint_nav(ui, permissions);
}

/// Left panel top bar: the settings search field.
pub fn add_left_top(app: &mut SqyreApp, ui: &mut egui::Ui) {
    app.settings_ui.paint_search(ui);
}

pub fn right_panel() -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    sqyre_ui::layout::PanelSlots::middle(|_ui: &mut egui::Ui, _app: &mut SqyreApp| {})
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    #[cfg(feature = "native-runtime")]
    let permissions: Option<&mut dyn PermissionsSection> = Some(&mut app.permissions);
    #[cfg(not(feature = "native-runtime"))]
    let permissions: Option<&mut dyn PermissionsSection> = None;
    app.settings_ui.paint_body(
        ui,
        &ctx,
        &mut sqyre_ui::settings::SettingsData {
            db: &mut app.workspace.db,
            macros: &mut app.workspace.macros,
            catalog: &mut app.workspace.catalog,
        },
        SettingsServices {
            updater: &mut app.update,
            macro_hotkeys: &app.run_session.macro_hotkeys,
            permissions,
        },
    );
    if !app.settings_ui.open {
        app.shell.navigate_to(super::Page::MacroPage);
    }
}
