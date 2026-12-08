//! Shared app chrome: top is caller-owned; push left/right panels; central middle.
//!
//! Data Editor and Settings use the same region contract as MacroPage — no parallel
//! `Window` hosts for those surfaces.

use eframe::egui;

/// Which primary surface fills the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[expect(
    clippy::enum_variant_names,
    reason = "`MacroPage` names the macro view"
)]
pub enum Page {
    #[default]
    MacroPage,
    DataEditor,
    Settings,
}

impl Page {
    /// What this page puts in each shell region.
    pub fn shell(self) -> &'static dyn sqyre_ui::layout::ShellPage<crate::SqyreApp> {
        match self {
            Page::MacroPage => &macro_page::MacroPageShell,
            Page::DataEditor => &data_editor::DataEditorShell,
            Page::Settings => &settings::SettingsShell,
        }
    }

    /// `(target, icon, name)` icon-only page tabs, in display order (sqyre-lite).
    pub const NAV_TARGETS: &'static [(Page, &'static str, &'static str)] = &[
        (Page::MacroPage, egui_phosphor::regular::HOUSE, "Macros"),
        (Page::Settings, egui_phosphor::regular::GEAR, "Settings"),
        (
            Page::DataEditor,
            egui_phosphor::regular::FOLDER,
            "Data Editor",
        ),
    ];
}

/// Macro-page right panel payload (mutually exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MacroRight {
    #[default]
    MacroList,
    AddAction,
}

/// Macro-page view: what fills the middle (mutually exclusive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MacroCenter {
    #[default]
    MacroTree,
    Variables,
    AiBuilder,
    YamlBuilder,
}

impl MacroCenter {
    /// `(view, icon, name)` icon tabs in the macro page's left bottom bar.
    pub const VIEW_TABS: &'static [(MacroCenter, &'static str, &'static str)] = &[
        (
            MacroCenter::MacroTree,
            egui_phosphor::regular::TREE_STRUCTURE,
            "Macro tree",
        ),
        (
            MacroCenter::Variables,
            egui_phosphor::regular::BRACKETS_SQUARE,
            "Variables",
        ),
        (
            MacroCenter::AiBuilder,
            egui_phosphor::regular::SPARKLE,
            "AI Macro Builder",
        ),
        (
            MacroCenter::YamlBuilder,
            egui_phosphor::regular::BRACKETS_CURLY,
            "YAML Macro Builder",
        ),
    ];
}

/// Collapse + which macro-page right payload and middle surface are showing.
#[derive(Debug, Clone)]
pub struct AppShell {
    pub page: Page,
    /// The page the last frame painted; [`leave_hidden_page`] closes its
    /// popups once `page` moves on.
    shown_page: Page,
    pub macro_right: MacroRight,
    /// Set through [`macro_page::set_center`] (it saves the YAML draft on leave).
    pub macro_center: MacroCenter,
    pub left_open: bool,
    /// Right-panel open state, shared by every page.
    pub right_open: bool,
}

impl Default for AppShell {
    fn default() -> Self {
        Self {
            page: Page::MacroPage,
            shown_page: Page::MacroPage,
            macro_right: MacroRight::MacroList,
            macro_center: MacroCenter::MacroTree,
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

    pub fn open_macro_right(&mut self, kind: MacroRight) {
        self.page = Page::MacroPage;
        self.macro_right = kind;
        self.right_open = true;
    }

    pub fn navigate_to(&mut self, mode: Page) {
        self.page = mode;
        match mode {
            Page::MacroPage => {}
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
pub mod macro_page;
pub mod macro_tree;
pub mod picker_panel;
pub mod settings;
pub mod toolbar;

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
    app.settings_ui.save_or_warn("ui toggle");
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

/// Shared shell (`sqyre_ui::layout::sqyre_main_page`): top toolbar + push left +
/// right + central + floating; collect-then-apply. All three `Page`s use the
/// same constructors; only page contents + `add_left_bottom` differ.
/// Run before anything paints: when the page changed since the last frame,
/// the page that went away closes its popups (they never follow you to
/// another page or wait for your return).
pub fn leave_hidden_page(app: &mut crate::SqyreApp) {
    let left = app.shell.shown_page;
    if left != app.shell.page {
        app.shell.shown_page = app.shell.page;
        left.shell().leave(app);
    }
}

pub fn show_panels(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    app.persist_selected_macro();

    let mode = app.shell.page;
    let undecorated = !app.settings_ui.settings().ui.window_decorations;

    let mut left = app.shell.left_open;
    let mut right = app.shell.right_open;
    let mut page_clicked: Option<Page> = None;
    let mut exit = sqyre_ui::layout::PageExit::Stay;
    let prev_left = left;
    let prev_right = right;

    let page = mode.shell();
    // An open picker owns the right panel (shown even when collapsed; the
    // stored open state is left alone so closing the picker restores it).
    let picker = picker_panel::open_host(app, mode);
    if picker.is_some() {
        right = true;
    }

    if undecorated {
        // Interact first so later chrome keeps click priority; empty gaps still
        // drag/double-click the native window.
        sqyre_ui::layout::window_frame::top_bar_window_drag(ui, ui.max_rect());
    }

    sqyre_ui::layout::sqyre_main_page(
        ui,
        egui::Id::new("app_top_bar").with("shell"),
        &mut left,
        &mut right,
        app,
        sqyre_ui::layout::ShellSlots {
            toolbar: sqyre_ui::layout::ToolbarSlots {
                // page-specific middle of row 1 (permanents via sqyre_top_toolbar)
                add_row1: Box::new(|ui, app| {
                    page.toolbar(ui, app);
                    if let Some(status) = page.status(app) {
                        status.paint(ui);
                    }
                }),
                // page tabs beside the left-panel toggle (collect then apply)
                add_page_tabs: Box::new(|ui, _app| {
                    if let Some(p) = sqyre_ui::layout::shell::icon_tabs(ui, Page::NAV_TARGETS, mode)
                    {
                        page_clicked = Some(p);
                    }
                }),
                // permanent brand (top-left)
                add_brand: Box::new(|ui, app| {
                    crate::app_shell::toolbar::paint_brand_button(app, ui);
                }),
                // permanent window controls + update banner (top-right)
                add_window_controls: Box::new(|ui, app| {
                    crate::app_shell::toolbar::app_top_window(app, ui, undecorated)
                }),
                ..sqyre_ui::layout::ToolbarSlots::empty()
            },
            add_center: Box::new(|ui, app| exit = page.center(ui, app)),
            add_floating_buttons: Box::new(|ui, app| page.floating(ui, app)),
            left: page.left(),
            right: match picker {
                Some(host) => picker_panel::right_panel(host),
                None => page.right(app),
            },
        },
    );

    // apply after painting
    app.shell.left_open = left;
    if picker.is_some() {
        right = prev_right;
    }
    // Pickers open / close in the central paint, after the right panel —
    // paint again so the panel follows this frame's change.
    if picker_panel::open_host(app, mode) != picker {
        ui.ctx().request_repaint();
    }
    app.shell.right_open = right;
    if left != prev_left {
        persist_left_open(app, left);
    }
    if right != prev_right {
        persist_right_open(app, right);
    }

    // Esc leaves for the macro page; page tab navigation applied after paint
    if exit == sqyre_ui::layout::PageExit::Back {
        app.shell.navigate_to(Page::MacroPage);
    }
    if let Some(target) = page_clicked {
        if target == Page::MacroPage {
            macro_page::set_center(app, MacroCenter::MacroTree);
        }
        app.shell.navigate_to(target);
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
            sqyre_ui::theme::apply(ui.ctx());
            let mut left = self.left_open;
            let mut right = self.right_open;
            sqyre_ui::layout::sqyre_main_page(
                ui,
                egui::Id::new("fixture"),
                &mut left,
                &mut right,
                self,
                sqyre_ui::layout::ShellSlots {
                    toolbar: sqyre_ui::layout::ToolbarSlots::empty(),
                    left: sqyre_ui::layout::PanelSlots::middle(|ui, _a| {
                        ui.label("left child");
                    }),
                    right: sqyre_ui::layout::PanelSlots::middle(|ui, _a| {
                        ui.label("right child");
                        ui.allocate_space(ui.available_size());
                    }),
                    add_center: Box::new(|ui, a| {
                        a.middle_rect = ui.max_rect();
                        ui.label("middle child");
                    }),
                    add_floating_buttons: Box::new(|_ui, _a| {}),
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
    fn open_macro_right_forces_macro_page_and_opens_panel() {
        let mut shell = AppShell {
            page: Page::Settings,
            right_open: false,
            ..Default::default()
        };
        shell.open_macro_right(MacroRight::AddAction);
        assert_eq!(shell.page, Page::MacroPage);
        assert_eq!(shell.macro_right, MacroRight::AddAction);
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
    fn macro_page_is_the_default_and_only_macro_view_name() {
        assert_eq!(Page::default(), Page::MacroPage);
        assert_eq!(Page::NAV_TARGETS[0].0, Page::MacroPage);
        assert_eq!(Page::NAV_TARGETS[0].2, "Macros");
    }

    #[test]
    fn page_tab_active_tab_is_selected() {
        // Exactly one tab in the strip paints the active-state selection fill.
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = sqyre_ui::layout::shell::icon_tabs(ui, Page::NAV_TARGETS, Page::MacroPage);
        });
        let filled = out
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(r) => r.fill != egui::Color32::TRANSPARENT,
                _ => false,
            })
            .count();
        out.drop_without_applying_deltas();
        assert_eq!(filled, 1, "exactly one active tab is selected");
    }

    /// Top of the painted text `needle`, if any frame shape shows it.
    fn text_top(shapes: &[egui::epaint::ClippedShape], needle: &str) -> Option<f32> {
        fn find(shape: &egui::Shape, needle: &str) -> Option<f32> {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == needle => Some(t.pos.y),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|s| find(s, needle)),
                _ => None,
            }
        }
        shapes
            .iter()
            .find_map(|clipped| find(&clipped.shape, needle))
    }

    /// Every page's status line paints in toolbar row 1, not in the page body.
    #[test]
    fn page_status_paints_in_the_toolbar() {
        for page in [Page::Settings, Page::DataEditor] {
            let mut app = crate::SqyreApp::for_tests();
            app.shell.navigate_to(page);
            match page {
                Page::Settings => app.settings_ui.status_banner.set_ok("Status here"),
                _ => app.data_editor.status_banner.set_ok("Status here"),
            }
            let ctx = egui::Context::default();
            sqyre_ui::theme::install_fonts(&ctx, Default::default());
            sqyre_ui::theme::apply(&ctx);
            let screen = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H),
            );
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| show_panels(&mut app, ui),
            );
            out.textures_delta.clear();
            let top = text_top(&out.shapes, "Status here");
            assert!(
                top.is_some_and(|y| y < 40.0),
                "{page:?} status not in toolbar row 1: {top:?}"
            );
        }
    }

    /// Esc on Settings (empty search) or the Data Editor returns to the macro page.
    #[test]
    fn escape_leaves_settings_and_data_editor_for_the_macro_page() {
        for page in [Page::Settings, Page::DataEditor] {
            let mut app = crate::SqyreApp::for_tests();
            app.shell.navigate_to(page);
            let ctx = egui::Context::default();
            let screen = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H),
            );
            for events in [
                vec![],
                vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
            ] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| show_panels(&mut app, ui),
                );
                out.textures_delta.clear();
            }
            assert_eq!(app.shell.page, Page::MacroPage, "Esc on {page:?}");
        }
    }

    /// Page tabs sit in toolbar row 2 right after the left-panel toggle.
    #[test]
    fn page_tabs_sit_beside_the_left_panel_toggle() {
        let mut app = crate::SqyreApp::for_tests();
        let ctx = egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        let screen =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H));
        let mut shapes = Vec::new();
        // Panels settle their size on the second pass.
        for _ in 0..2 {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| show_panels(&mut app, ui),
            );
            out.textures_delta.clear();
            shapes = out.shapes;
        }
        let toggle = text_top(&shapes, "◀").expect("left toggle painted");
        for (_, icon, name) in Page::NAV_TARGETS {
            let tab = text_top(&shapes, icon).unwrap_or_else(|| panic!("{name} tab"));
            assert!(
                (tab - toggle).abs() < 4.0,
                "{name} tab not on the toggle's row: {tab} vs {toggle}"
            );
        }
    }

    /// The macro page's left bottom bar switches its views.
    #[test]
    fn macro_view_tabs_switch_the_middle() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H))
            .build_ui_state(
                |ui, app: &mut crate::SqyreApp| show_panels(app, ui),
                crate::SqyreApp::for_tests(),
            );
        harness.run();
        for (view, _, name) in MacroCenter::VIEW_TABS.iter().rev() {
            harness.get_by_label(name).click();
            harness.run();
            assert_eq!(harness.state().shell.macro_center, *view, "{name}");
        }
    }

    /// Variables is a view of the selected macro: it fills the middle and the
    /// right panel keeps the macro list.
    #[test]
    fn variables_view_fills_the_middle_beside_the_macro_list() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H))
            .build_ui_state(
                |ui, app: &mut crate::SqyreApp| show_panels(app, ui),
                crate::SqyreApp::for_tests(),
            );
        harness.run();
        harness.get_by_label("Variables").click();
        harness.run();
        assert_eq!(harness.state().shell.macro_center, MacroCenter::Variables);
        assert_eq!(harness.state().shell.macro_right, MacroRight::MacroList);
        let declared = harness.get_by_label("Declared variables").rect();
        // The right panel is at most 45% of the window, so anything starting
        // left of 55% is outside it.
        let middle_right = FIXTURE_WIN_W * 0.55;
        assert!(
            declared.left() < middle_right,
            "Declared variables paints in the middle, not the right panel"
        );
    }

    /// One app frame in `SqyreApp::ui` order — leave, Settings popups,
    /// panels — without the first-run permissions intro (itself a modal).
    fn app_frame(ui: &mut egui::Ui, app: &mut crate::SqyreApp) {
        leave_hidden_page(app);
        app.settings_ui.show_modals(
            ui.ctx(),
            &mut sqyre_ui::settings::SettingsData {
                db: &mut app.workspace.db,
                macros: &mut app.workspace.macros,
                catalog: &mut app.workspace.catalog,
            },
            &app.run_session.macro_hotkeys,
        );
        show_panels(app, ui);
    }

    /// A page change from outside the page (palette, quick access) closes the
    /// popups of the page that went away.
    #[test]
    fn leaving_a_page_closes_its_popups() {
        let mut app = crate::SqyreApp::for_tests();
        app.shell.navigate_to(Page::Settings);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(FIXTURE_WIN_W, FIXTURE_WIN_H))
            .build_ui_state(app_frame, app);
        harness.run();
        harness
            .state_mut()
            .settings_ui
            .seed_move_data_confirm_for_tests("/old".into(), "/new".into());
        harness.run();
        harness.state_mut().shell.navigate_to(Page::MacroPage);
        harness.run();
        assert!(!harness.state().settings_ui.test_settings_confirm_pending());
        harness.state_mut().shell.navigate_to(Page::Settings);
        harness.run();
        assert!(!harness.state().settings_ui.test_settings_confirm_pending());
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
