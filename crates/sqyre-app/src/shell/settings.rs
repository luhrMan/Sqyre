//! Settings-mode shell: search + section nav left, body middle, right panel.

use eframe::egui;

use crate::app::SqyreApp;
use sqyre_ui::layout::{PageExit, PanelSlots, ShellPage};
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
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) -> PageExit {
        central(app, ui)
    }
    fn enter(&self, app: &mut SqyreApp) {
        app.shell.open_sides();
    }
    fn leave(&self, app: &mut SqyreApp) {
        app.settings_ui
            .close_page_popups(&app.run_session.macro_hotkeys);
    }
}

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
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

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) -> PageExit {
    #[cfg(feature = "native-runtime")]
    let permissions: Option<&mut dyn PermissionsSection> = Some(&mut app.permissions);
    #[cfg(not(feature = "native-runtime"))]
    let permissions: Option<&mut dyn PermissionsSection> = None;
    app.settings_ui.paint_body(
        ui,
        &mut {
            let (macros, catalog) = app.workspace.library.parts_mut();
            sqyre_ui::settings::SettingsData {
                db: &mut app.workspace.db,
                macros,
                catalog,
            }
        },
        SettingsServices {
            updater: &mut app.update,
            macro_hotkeys: &app.run_session.macro_hotkeys,
            permissions,
        },
    )
}
