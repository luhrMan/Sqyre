//! Shared app chrome: top is caller-owned; push left/right panels; central middle.
//!
//! Data Editor and Settings use the same region contract as Main — no parallel
//! `Window` hosts for those surfaces.

use eframe::egui;

/// Which primary surface fills the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    MainPage,
    DataEditor,
    Settings,
}

impl Page {
    /// `(target, icon, name)` icon-only page tabs, in display order (sqyre-lite).
    pub const NAV_TARGETS: &'static [(Page, &'static str, &'static str)] = &[
        (Page::MainPage, egui_phosphor::regular::HOUSE, "Home"),
        (Page::Settings, egui_phosphor::regular::GEAR, "Settings"),
        (
            Page::DataEditor,
            egui_phosphor::regular::FOLDER,
            "Data Editor",
        ),
    ];
}

/// Main-mode right panel payload (mutually exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MainRight {
    #[default]
    MacroList,
    AddAction,
    Variables,
}

/// Collapse + which Main right payload is showing.
#[derive(Debug, Clone)]
pub struct AppShell {
    pub mode: Page,
    pub main_right: MainRight,
    pub left_open: bool,
    /// Right-panel open state, shared across Main / Data Editor (Settings has no right panel).
    pub right_open: bool,
}

impl Default for AppShell {
    fn default() -> Self {
        Self {
            mode: Page::MainPage,
            main_right: MainRight::MacroList,
            left_open: true,
            right_open: true,
        }
    }
}

impl AppShell {
    /// Restore in-session shell chrome from persisted layout settings.
    pub fn from_settings(ui: &sqyre_persist::UiLayout) -> Self {
        Self {
            left_open: ui.app_shell_left_open,
            right_open: ui.app_shell_right_open,
            ..Self::default()
        }
    }

    pub fn open_main_right(&mut self, kind: MainRight) {
        self.mode = Page::MainPage;
        self.main_right = kind;
        self.right_open = true;
    }

    pub fn navigate_to(&mut self, mode: Page) {
        self.mode = mode;
        match mode {
            Page::MainPage => {}
            Page::DataEditor => {
                self.left_open = true;
                self.right_open = true;
            }
            Page::Settings => self.left_open = true,
        }
    }
}

/// Default side-panel width; egui `PanelState` remembers resize afterward.
pub const SIDE_DEFAULT_W: f32 = 200.0;

/// Config for one push side panel.
pub struct SideSpec<'a> {
    pub id_salt: &'static str,
    pub open: &'a mut bool,
}

fn show_side(
    ui: &mut egui::Ui,
    left: bool,
    spec: SideSpec<'_>,
    add_contents: impl FnOnce(&mut egui::Ui),
    add_bottom: impl FnOnce(&mut egui::Ui),
) {
    let panel = if left {
        egui::Panel::left(spec.id_salt)
    } else {
        egui::Panel::right(spec.id_salt)
    };
    panel
        .default_size(SIDE_DEFAULT_W)
        .resizable(true)
        .frame(egui::Frame::side_top_panel(ui.style()))
        .show_collapsible(ui, spec.open, |ui| {
            // Bottom bar across the panel, below the scrollable content.
            egui::Panel::bottom(ui.id().with("panel_bottom")).show(ui, add_bottom);
            add_contents(ui);
        });
}

/// Push left panel (collapsible). Call before the right panel and CentralPanel.
pub fn show_left(ui: &mut egui::Ui, spec: SideSpec<'_>, add_contents: impl FnOnce(&mut egui::Ui)) {
    show_side(ui, true, spec, add_contents, |_ui| {});
}

/// Push right panel (collapsible). Call before CentralPanel.
pub fn show_right(ui: &mut egui::Ui, spec: SideSpec<'_>, add_contents: impl FnOnce(&mut egui::Ui)) {
    show_side(ui, false, spec, add_contents, |_ui| {});
}

pub mod data_editor;
pub mod main;
pub mod settings;

/// Left-panel id per mode (shared width + open-state key).
pub fn left_panel_id(mode: Page) -> &'static str {
    match mode {
        Page::MainPage => "shell_nav_left",
        Page::DataEditor => "shell_de_left",
        Page::Settings => "shell_settings_left",
    }
}

/// Persist a boolean layout-chrome flag on user gesture + save settings.
fn persist_ui_bool(
    app: &mut crate::SqyreApp,
    read: fn(&sqyre_persist::UiLayout) -> bool,
    write: fn(&mut sqyre_persist::UiLayout, bool),
    value: bool,
) {
    if read(&app.settings_ui.settings().ui) == value {
        return;
    }
    write(&mut app.settings_ui.settings_mut().ui, value);
    let _ = app.settings_ui.save_settings();
}

/// Persist `app_shell_left_open`.
pub fn persist_left_open(app: &mut crate::SqyreApp, open: bool) {
    persist_ui_bool(
        app,
        |u| u.app_shell_left_open,
        |u, v| u.app_shell_left_open = v,
        open,
    );
}

/// Persist `app_shell_right_open`.
pub fn persist_right_open(app: &mut crate::SqyreApp, open: bool) {
    persist_ui_bool(
        app,
        |u| u.app_shell_right_open,
        |u, v| u.app_shell_right_open = v,
        open,
    );
}

/// Copy left-open state out of the shell, run `add_contents`, sync back.
pub fn show_left_synced(
    app: &mut crate::SqyreApp,
    ui: &mut egui::Ui,
    id_salt: &'static str,
    add_contents: impl FnOnce(&mut crate::SqyreApp, &mut egui::Ui),
) {
    let mut open = app.shell.left_open;
    let active = app.shell.mode;
    let mut page_clicked: Option<Page> = None;
    {
        let app = &mut *app;
        show_side(
            ui,
            true,
            SideSpec {
                id_salt,
                open: &mut open,
            },
            |ui| add_contents(app, ui),
            |ui| shell_page_tabs(ui, active, &mut page_clicked),
        );
    }
    // Apply navigation after painting; single source of truth.
    if let Some(target) = page_clicked {
        if target == Page::MainPage {
            app.macro_prompt_builder.open = false;
            app.macro_yaml_builder.open = false;
        }
        app.shell.navigate_to(target);
    }
    let prev_open = app.shell.left_open;
    app.shell.left_open = open;
    if open != prev_open {
        persist_left_open(app, open);
    }
}

/// Collapse/reopen controls in the shared top bar (replaces in-panel toggles).
/// Left control sits under the brand; right control sits under window buttons.
pub fn shell_toggle_left(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    let left_open = app.shell.left_open;
    let left_tip = if left_open {
        "Collapse left panel"
    } else {
        "Expand left panel"
    };
    let left_glyph = if left_open { "◀" } else { "▶" };
    if sqyre_widgets::sqyre_frameless_button(ui, left_glyph, left_tip).clicked() {
        let open = !left_open;
        app.shell.left_open = open;
        persist_left_open(app, open);
    }
}

/// Right-panel collapse/reopen (placed under window controls, right side).
pub fn shell_toggle_right(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    if matches!(app.shell.mode, Page::Settings) {
        return;
    }
    let right_open = app.shell.right_open;
    let right_tip = if right_open {
        "Collapse right panel"
    } else {
        "Expand right panel"
    };
    let right_glyph = if right_open { "▶" } else { "◀" };
    if sqyre_widgets::sqyre_frameless_button(ui, right_glyph, right_tip).clicked() {
        let open = !right_open;
        app.shell.right_open = open;
        persist_right_open(app, open);
    }
}

/// Persistent icon-only page tab strip (horizontal bar across the bottom of
/// the left panel); frameless buttons; hover + accessible name; no back stack.
/// Emits the clicked target; caller applies navigation after painting.
pub fn shell_page_tabs(ui: &mut egui::Ui, active: Page, out: &mut Option<Page>) {
    ui.horizontal(|ui| {
        for (target, icon, name) in Page::NAV_TARGETS {
            if sqyre_widgets::sqyre_frameless_button(ui, icon, name).clicked() && *target != active
            {
                *out = Some(*target);
            }
        }
    });
}

/// Top bar, push side panels, central surface, floating chrome.
pub fn show_panels(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    crate::ui_toolbar::top_bar(app, ui);
    app.persist_selected_macro();

    match app.shell.mode {
        Page::MainPage => main::panels(app, ui),
        Page::Settings => settings::panels(app, ui),
        Page::DataEditor => data_editor::panels(app, ui),
    }

    egui::CentralPanel::default()
        .frame(
            // Trailing [`2.0`] keeps the tree V-bar near the
            // side panel with tip/hit room. Left/top/bottom keep the usual
            // breathing room from the window chrome.
            egui::Frame::central_panel(ui.style()),
        )
        .show(ui, |ui| match app.shell.mode {
            Page::Settings => settings::central(app, ui),
            Page::DataEditor => data_editor::central(app, ui),
            Page::MainPage => main::central(app, ui),
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    const FIXTURE_WIN_W: f32 = 1000.0;
    const FIXTURE_WIN_H: f32 = 700.0;

    struct ShellFixture {
        left_open: bool,
        right_open: bool,
        middle_rect: egui::Rect,
    }

    impl Default for ShellFixture {
        fn default() -> Self {
            Self {
                left_open: true,
                right_open: true,
                middle_rect: egui::Rect::NOTHING,
            }
        }
    }

    impl ShellFixture {
        fn show(&mut self, ui: &mut egui::Ui) {
            crate::theme::apply(ui.ctx());
            show_left(
                ui,
                SideSpec {
                    id_salt: "fixture_left",
                    open: &mut self.left_open,
                },
                |ui| {
                    ui.label("left child");
                },
            );
            show_right(
                ui,
                SideSpec {
                    id_salt: "fixture_right",
                    open: &mut self.right_open,
                },
                |ui| {
                    ui.label("right child");
                    ui.allocate_space(ui.available_size());
                },
            );
            egui::CentralPanel::default().show(ui, |ui| {
                self.middle_rect = ui.max_rect();
                ui.label("middle child");
            });
        }
    }

    fn fixture() -> egui_kittest::Harness<'static, ShellFixture> {
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H))
            .build_ui_state(|ui, fixture| fixture.show(ui), ShellFixture::default())
    }

    #[test]
    fn collapsed_side_renders_nothing_and_middle_grows() {
        // `shell_toggles` (shared top bar) drives `open`; the side renders
        // nothing when collapsed and the middle reclaims the width. Generic
        // over arbitrary shell children.
        let mut h = fixture();
        h.run();
        let middle_before = h.state().middle_rect;

        h.state_mut().left_open = false;
        h.run();
        assert!(h.query_by_label("left child").is_none());
        assert!(h.state().middle_rect.left() < middle_before.left());

        h.state_mut().right_open = false;
        h.run();
        assert!(h.query_by_label("right child").is_none());
        assert!(h.state().middle_rect.right() > middle_before.right());

        h.state_mut().left_open = true;
        h.state_mut().right_open = true;
        h.run();
        h.get_by_label("left child");
        h.get_by_label("right child");
    }

    #[test]
    fn open_main_right_forces_main_mode_and_opens_panel() {
        let mut shell = AppShell {
            mode: Page::Settings,
            right_open: false,
            ..Default::default()
        };
        shell.open_main_right(MainRight::Variables);
        assert_eq!(shell.mode, Page::MainPage);
        assert_eq!(shell.main_right, MainRight::Variables);
        assert!(shell.right_open);
    }

    #[test]
    fn navigate_to_opens_both_sides_for_editor_surfaces() {
        let mut shell = AppShell {
            left_open: false,
            right_open: false,
            ..Default::default()
        };
        shell.navigate_to(Page::DataEditor);
        assert!(shell.left_open && shell.right_open);
    }

    #[test]
    fn settings_does_not_change_right_visibility() {
        let mut shell = AppShell {
            right_open: false,
            ..Default::default()
        };
        shell.navigate_to(Page::Settings);
        assert!(!shell.right_open);
        shell.navigate_to(Page::MainPage);
        assert!(!shell.right_open);
    }
}
