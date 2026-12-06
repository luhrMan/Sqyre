//! Shared app chrome: top is caller-owned; push left/right panels; central middle.
//!
//! Data Editor and Settings use the same region contract as Main — no parallel
//! `Window` hosts for those surfaces.

use eframe::egui;

/// Which primary surface fills the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::enum_variant_names,
    reason = "`MainPage` mirrors sqyre-lite `Page::MainPage`"
)]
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
    pub page: Page,
    pub main_right: MainRight,
    pub left_open: bool,
    /// Right-panel open state, shared across Main / Data Editor (Settings has no right panel).
    pub right_open: bool,
}

impl Default for AppShell {
    fn default() -> Self {
        Self {
            page: Page::MainPage,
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
        self.page = Page::MainPage;
        self.main_right = kind;
        self.right_open = true;
    }

    pub fn navigate_to(&mut self, mode: Page) {
        self.page = mode;
        match mode {
            Page::MainPage => {}
            Page::DataEditor => {
                self.left_open = true;
                self.right_open = true;
            }
            Page::Settings => {
                self.left_open = true;
                self.right_open = true;
            }
        }
    }
}

pub mod data_editor;
pub mod main;
pub mod settings;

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

/// Shared shell (`sqyre_widgets::sqyre_main_page`): top toolbar + push left +
/// right + central + floating; collect-then-apply. All three `Page`s use the
/// same constructors; only page contents + `add_left_bottom` differ.
pub fn show_panels(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    app.persist_selected_macro();

    let mode = app.shell.page;
    let undecorated = !app.settings_ui.settings().ui.window_decorations;

    let mut left = app.shell.left_open;
    let mut right = app.shell.right_open;
    let mut page_clicked: Option<Page> = None;
    let prev_left = left;
    let prev_right = right;

    // Restore shell chrome; `sqyre_main_page` toggles `left`/`right`.
    if matches!(mode, Page::MainPage) {
        main::prepare_right(app);
    }

    if undecorated {
        // Interact first so later chrome keeps click priority; empty gaps still
        // drag/double-click the native window.
        crate::window_frame::top_bar_window_drag(ui, ui.max_rect());
    }

    sqyre_widgets::sqyre_main_page(
        ui,
        egui::Id::new("app_top_bar").with("shell"),
        &mut left,
        &mut right,
        app,
        sqyre_widgets::ShellSlots {
            toolbar: sqyre_widgets::ToolbarSlots {
                // top toolbar: page-specific row1 (permanents via sqyre_top_toolbar shared)
                add_row1: Box::new(|ui, app| crate::ui_toolbar::app_top_row1(app, ui)),
                // permanent brand (top-left)
                add_brand: Box::new(|ui, app| {
                    crate::ui_toolbar::paint_brand_button(app, ui);
                }),
                // permanent window controls + update banner (top-right)
                add_window_controls: Box::new(|ui, app| {
                    crate::ui_toolbar::app_top_window(app, ui, undecorated)
                }),
                // page-specific row 2 middle defaults to empty
                ..sqyre_widgets::ToolbarSlots::empty()
            },
            // add_left
            add_left: Box::new(|ui, app| match mode {
                Page::MainPage => main::add_left(app, ui),
                Page::Settings => settings::add_left(app, ui),
                Page::DataEditor => data_editor::add_left(app, ui),
            }),
            // add_right
            add_right: Box::new(|ui, app| match mode {
                Page::MainPage => main::add_right(app, ui),
                Page::Settings => settings::add_right(app, ui),
                Page::DataEditor => data_editor::add_right(app, ui),
            }),
            // add_center
            add_center: Box::new(|ui, app| match mode {
                Page::Settings => settings::central(app, ui),
                Page::DataEditor => data_editor::central(app, ui),
                Page::MainPage => main::central(app, ui),
            }),
            // add_floating_buttons
            add_floating_buttons: Box::new(|ui, app| {
                if mode == Page::MainPage {
                    crate::ui_toolbar::footer_floats(app, ui);
                }
            }),
            // add_left_bottom: persistent page tab strip (collect then apply)
            add_left_bottom: Box::new(|ui, app| {
                let active = app.shell.page;
                shell_page_tabs(ui, active, &mut page_clicked);
            }),
        },
    );

    // apply after painting
    app.shell.left_open = left;
    app.shell.right_open = right;
    if left != prev_left {
        persist_left_open(app, left);
    }
    if right != prev_right {
        persist_right_open(app, right);
    }

    // page tab navigation applied after paint
    if let Some(target) = page_clicked {
        if target == Page::MainPage {
            app.macro_prompt_builder.open = false;
            app.macro_yaml_builder.open = false;
        }
        app.shell.navigate_to(target);
    }

    // page-specific post
    match mode {
        Page::MainPage => {
            if matches!(app.shell.main_right, MainRight::MacroList) {
                app.macro_list.open = right;
            }
        }
        Page::DataEditor => {
            if !app.data_editor.nav.open {
                app.shell.navigate_to(Page::MainPage);
            }
        }
        Page::Settings => {
            if !app.settings_ui.open {
                app.shell.navigate_to(Page::MainPage);
            }
        }
    }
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
            let mut left = self.left_open;
            let mut right = self.right_open;
            sqyre_widgets::sqyre_main_page(
                ui,
                egui::Id::new("fixture"),
                &mut left,
                &mut right,
                self,
                sqyre_widgets::ShellSlots {
                    toolbar: sqyre_widgets::ToolbarSlots::empty(),
                    add_left: Box::new(|ui, _a| {
                        ui.label("left child");
                    }),
                    add_right: Box::new(|ui, _a| {
                        ui.label("right child");
                        ui.allocate_space(ui.available_size());
                    }),
                    add_center: Box::new(|ui, a| {
                        a.middle_rect = ui.max_rect();
                        ui.label("middle child");
                    }),
                    add_floating_buttons: Box::new(|_ui, _a| {}),
                    add_left_bottom: Box::new(|_ui, _a| {}),
                },
            );
            self.left_open = left;
            self.right_open = right;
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
            page: Page::Settings,
            right_open: false,
            ..Default::default()
        };
        shell.open_main_right(MainRight::Variables);
        assert_eq!(shell.page, Page::MainPage);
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
    fn settings_opens_right() {
        let mut shell = AppShell {
            right_open: false,
            ..Default::default()
        };
        shell.navigate_to(Page::Settings);
        assert!(shell.right_open);
    }
}
