//! Shared app chrome: top is caller-owned; push left/right panels; central middle.
//!
//! Data Editor and Settings use the same region contract as Main — no parallel
//! `Window` hosts for those surfaces.

use eframe::egui;

/// Which primary surface fills the shell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ShellMode {
    #[default]
    Main,
    DataEditor,
    Settings,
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
    pub mode: ShellMode,
    pub main_right: MainRight,
    pub left_open: bool,
    /// Main right visibility is independent of Data Editor / Settings.
    pub main_right_open: bool,
    /// Data Editor entity-panel visibility (Settings has no right panel).
    pub right_open: bool,
    /// Left nav width as a fraction of the window body (Main / Settings / DE nav).
    pub left_frac: f32,
}

impl Default for AppShell {
    fn default() -> Self {
        Self {
            mode: ShellMode::Main,
            main_right: MainRight::MacroList,
            left_open: true,
            main_right_open: true,
            right_open: true,
            left_frac: DEFAULT_APP_SHELL_LEFT_FRAC,
        }
    }
}

impl AppShell {
    /// Restore in-session shell chrome from persisted layout settings.
    pub fn from_settings(ui: &sqyre_persist::UiLayout) -> Self {
        Self {
            left_frac: clamp_left_frac(ui.app_shell_left_frac),
            left_open: ui.app_shell_left_open,
            main_right_open: ui.app_shell_main_right_open,
            right_open: ui.app_shell_right_open,
            ..Self::default()
        }
    }

    pub fn open_main_right(&mut self, kind: MainRight) {
        self.mode = ShellMode::Main;
        self.main_right = kind;
        self.main_right_open = true;
    }

    pub fn open_mode(&mut self, mode: ShellMode) {
        self.mode = mode;
        match mode {
            ShellMode::Main => {}
            ShellMode::DataEditor => {
                self.left_open = true;
                self.right_open = true;
            }
            ShellMode::Settings => self.left_open = true,
        }
    }
}

pub use sqyre_persist::{DEFAULT_APP_SHELL_LEFT_FRAC, MAX_SIDE_FRAC, MIN_SIDE_FRAC};

/// Below this viewport width, panel-width sync + persistence are skipped.
const MIN_WIDTH_FOR_SYNC_W: f32 = 300.0;
/// Re-apply `PanelState` width when it drifts from the target by this many px.
const WIDTH_SYNC_EPSILON: f32 = 1.0;
/// Only persist a fraction change larger than this.
const FRAC_PERSIST_EPSILON: f32 = 0.005;
/// Side-panel open/close animation duration (seconds).
const SIDE_ANIM_SECS: f32 = 0.15;
/// Animation completion epsilon.
const SIDE_ANIM_EPSILON: f32 = 0.001;

/// Config for one push side panel.
pub struct SideSpec<'a> {
    pub id_salt: &'static str,
    pub open: &'a mut bool,
    pub frac: f32,
}

fn panel_margin() -> egui::Margin {
    egui::Margin {
        left: crate::theme::SPACE_8 as i8,
        right: crate::theme::SCROLL_HOST_TRAILING,
        top: crate::theme::SPACE_2 as i8,
        bottom: crate::theme::SPACE_8 as i8,
    }
}

fn sync_panel_width(ui: &egui::Ui, panel_id: egui::Id, win_w: f32, frac: f32) {
    if win_w < MIN_WIDTH_FOR_SYNC_W
        || ui
            .ctx()
            .read_response(panel_id.with("__resize"))
            .is_some_and(|r| r.dragged())
    {
        return;
    }
    if let Some(mut state) = egui::containers::panel::PanelState::load(ui.ctx(), panel_id) {
        let want_w = win_w * frac;
        if (state.size().x - want_w).abs() > WIDTH_SYNC_EPSILON {
            state.outer_rect = egui::Rect::from_min_size(
                state.outer_rect.min,
                egui::vec2(want_w, state.outer_rect.height()),
            );
            ui.ctx().data_mut(|d| d.insert_persisted(panel_id, state));
        }
    }
}

fn shell_body_width(ui: &egui::Ui) -> f32 {
    // Panel::show shrinks the parent Ui's remaining rect. Use the stable
    // viewport width so the right fraction and its persisted value do not
    // depend on whether the left panel has already been painted.
    ui.ctx().content_rect().width().max(WIDTH_SYNC_EPSILON)
}

fn show_side(
    ui: &mut egui::Ui,
    left: bool,
    spec: SideSpec<'_>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let win_w = shell_body_width(ui);
    let frac = spec.frac.clamp(MIN_SIDE_FRAC, MAX_SIDE_FRAC);
    let panel_id = egui::Id::new(spec.id_salt);
    // Animated open/close: width eases between 0 and frac*win_w. Fully
    // collapsed renders nothing; reopen from the shared top bar.
    let target = if *spec.open { 1.0 } else { 0.0 };
    let anim = ui
        .ctx()
        .animate_value_with_time(panel_id.with("open"), target, SIDE_ANIM_SECS);
    let cur_w = win_w * frac * anim;
    if !*spec.open && anim <= SIDE_ANIM_EPSILON {
        return;
    }
    // Skip sync at collapsed/zero so it doesn't fight the animation.
    if anim > SIDE_ANIM_EPSILON {
        sync_panel_width(ui, panel_id, win_w, frac * anim);
    }
    let panel = if left {
        egui::Panel::left(spec.id_salt)
    } else {
        egui::Panel::right(spec.id_salt)
    };
    panel
        .default_size(cur_w)
        .size_range(0.0..=(win_w * MAX_SIDE_FRAC))
        .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(panel_margin()))
        .show(ui, |ui| {
            ui.add_space(crate::theme::SPACE_4);
            let pane_w = ui.available_width();
            ui.set_max_width(pane_w);
            add_contents(ui);
        });
}

/// Push left panel (collapsible). Call before the right panel and CentralPanel.
pub fn show_left(ui: &mut egui::Ui, spec: SideSpec<'_>, add_contents: impl FnOnce(&mut egui::Ui)) {
    show_side(ui, true, spec, add_contents);
}

/// Push right panel (collapsible). Call before CentralPanel.
pub fn show_right(ui: &mut egui::Ui, spec: SideSpec<'_>, add_contents: impl FnOnce(&mut egui::Ui)) {
    show_side(ui, false, spec, add_contents);
}

/// Clamp helper for left nav fractions stored on [`AppShell`].
pub fn clamp_left_frac(frac: f32) -> f32 {
    frac.clamp(MIN_SIDE_FRAC, MAX_SIDE_FRAC)
}

/// Persist side-panel width fraction when the divider drag ends.
pub fn persist_frac_on_drag_end(
    ui: &egui::Ui,
    id_salt: &str,
    min_frac: f32,
    max_frac: f32,
    stored: &mut f32,
    save: impl FnOnce(),
) {
    let win_w = shell_body_width(ui);
    if win_w < MIN_WIDTH_FOR_SYNC_W {
        return;
    }
    let panel_id = egui::Id::new(id_salt);
    let divider_released = ui
        .ctx()
        .read_response(panel_id.with("__resize"))
        .is_some_and(|r| r.drag_stopped());
    if !divider_released {
        return;
    }
    let Some(state) = egui::containers::panel::PanelState::load(ui.ctx(), panel_id) else {
        return;
    };
    let frac = (state.size().x / win_w).clamp(min_frac, max_frac);
    if (frac - *stored).abs() > FRAC_PERSIST_EPSILON {
        *stored = frac;
        save();
    }
}

pub mod data_editor;
pub mod main;
pub mod settings;

/// Left-panel id per mode (shared width + open-state key).
pub fn left_panel_id(mode: ShellMode) -> &'static str {
    match mode {
        ShellMode::Main => "shell_nav_left",
        ShellMode::DataEditor => "shell_de_left",
        ShellMode::Settings => "shell_settings_left",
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

/// Persist `app_shell_main_right_open`.
pub fn persist_main_right_open(app: &mut crate::SqyreApp, open: bool) {
    persist_ui_bool(
        app,
        |u| u.app_shell_main_right_open,
        |u, v| u.app_shell_main_right_open = v,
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
    frac: f32,
    add_contents: impl FnOnce(&mut crate::SqyreApp, &mut egui::Ui),
) {
    let mut open = app.shell.left_open;
    {
        let app = &mut *app;
        show_left(
            ui,
            SideSpec {
                id_salt,
                open: &mut open,
                frac,
            },
            |ui| add_contents(app, ui),
        );
    }
    let prev_open = app.shell.left_open;
    app.shell.left_open = open;
    if open != prev_open {
        persist_left_open(app, open);
    }
}

/// Persist a persisted settings fraction on divider drag end + save settings.
pub fn persist_setting_frac_on_drag_end(
    app: &mut crate::SqyreApp,
    ui: &egui::Ui,
    id_salt: &str,
    min_frac: f32,
    max_frac: f32,
    current: f32,
    set: impl FnOnce(&mut crate::SqyreApp, f32),
) {
    let mut split = current;
    let mut need_save = false;
    persist_frac_on_drag_end(ui, id_salt, min_frac, max_frac, &mut split, || {
        need_save = true
    });
    if need_save {
        set(app, split);
        let _ = app.settings_ui.save_settings();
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
    if crate::widgets::icon_button(ui, left_glyph, left_tip).clicked() {
        let open = !left_open;
        app.shell.left_open = open;
        persist_left_open(app, open);
    }
}

/// Right-panel collapse/reopen (placed under window controls, right side).
pub fn shell_toggle_right(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    let right_open = match app.shell.mode {
        ShellMode::Main => app.shell.main_right_open,
        ShellMode::DataEditor => app.shell.right_open,
        ShellMode::Settings => return,
    };
    let right_tip = if right_open {
        "Collapse right panel"
    } else {
        "Expand right panel"
    };
    let right_glyph = if right_open { "▶" } else { "◀" };
    if crate::widgets::icon_button(ui, right_glyph, right_tip).clicked() {
        let open = !right_open;
        match app.shell.mode {
            ShellMode::Main => {
                app.shell.main_right_open = open;
                persist_main_right_open(app, open);
            }
            ShellMode::DataEditor => {
                app.shell.right_open = open;
                persist_right_open(app, open);
            }
            ShellMode::Settings => {}
        }
    }
}

/// Back-to-main navigation (no text); lives in the collapser row.
pub fn back_to_main(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    if !matches!(app.shell.mode, ShellMode::Main)
        && crate::widgets::icon_button(ui, "←", "Back to main").clicked()
    {
        app.macro_prompt_builder.open = false;
        app.macro_yaml_builder.open = false;
        app.shell.open_mode(ShellMode::Main);
    }
}

/// Top bar, push side panels, central surface, floating chrome.
pub fn show_panels(app: &mut crate::SqyreApp, ui: &mut egui::Ui) {
    crate::ui_toolbar::top_bar(app, ui);
    app.persist_selected_macro();

    let left_frac = clamp_left_frac(app.shell.left_frac);
    let right_frac = app
        .settings_ui
        .settings()
        .ui
        .main_right_split
        .clamp(sqyre_persist::MIN_SIDE_FRAC, sqyre_persist::MAX_SIDE_FRAC);

    match app.shell.mode {
        ShellMode::Main => main::panels(app, ui, left_frac, right_frac),
        ShellMode::Settings => settings::panels(app, ui, left_frac),
        ShellMode::DataEditor => data_editor::panels(app, ui, left_frac),
    }

    let left_panel = left_panel_id(app.shell.mode);
    let mut left_frac = app.shell.left_frac;
    let mut left_resized = false;
    persist_frac_on_drag_end(
        ui,
        left_panel,
        MIN_SIDE_FRAC,
        MAX_SIDE_FRAC,
        &mut left_frac,
        || left_resized = true,
    );
    if left_resized {
        app.shell.left_frac = clamp_left_frac(left_frac);
        app.settings_ui.settings_mut().ui.app_shell_left_frac = app.shell.left_frac;
        let _ = app.settings_ui.save_settings();
    }

    egui::CentralPanel::default()
        .frame(
            // Trailing [`SCROLL_HOST_TRAILING`] keeps the tree V-bar near the
            // side panel with tip/hit room. Left/top/bottom keep the usual
            // breathing room from the window chrome.
            egui::Frame::central_panel(ui.style()).inner_margin(egui::Margin {
                left: crate::theme::SPACE_8 as i8,
                right: crate::theme::SCROLL_HOST_TRAILING,
                top: crate::theme::SPACE_4 as i8,
                bottom: crate::theme::SPACE_4 as i8,
            }),
        )
        .show(ui, |ui| match app.shell.mode {
            ShellMode::Settings => settings::central(app, ui),
            ShellMode::DataEditor => data_editor::central(app, ui),
            ShellMode::Main => main::central(app, ui),
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    const INITIAL_RIGHT_FRAC: f32 = 0.30;
    const FIXTURE_WIN_W: f32 = 1000.0;
    const FIXTURE_WIN_H: f32 = 700.0;
    const RESIZED_WIN_W: f32 = 800.0;
    const DRAG_WIDEN_PX: f32 = 120.0;

    struct ShellFixture {
        left_open: bool,
        right_open: bool,
        left_frac: f32,
        right_frac: f32,
        saves: usize,
        middle_rect: egui::Rect,
    }

    impl Default for ShellFixture {
        fn default() -> Self {
            Self {
                left_open: true,
                right_open: true,
                left_frac: DEFAULT_APP_SHELL_LEFT_FRAC,
                right_frac: INITIAL_RIGHT_FRAC,
                saves: 0,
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
                    frac: self.left_frac,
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
                    frac: self.right_frac,
                },
                |ui| {
                    ui.label("right child");
                    ui.allocate_space(ui.available_size());
                },
            );
            let mut right_frac = self.right_frac;
            let mut resized = false;
            persist_frac_on_drag_end(
                ui,
                "fixture_right",
                sqyre_persist::MIN_SIDE_FRAC,
                sqyre_persist::MAX_SIDE_FRAC,
                &mut right_frac,
                || resized = true,
            );
            if resized {
                self.right_frac = right_frac;
                self.saves += 1;
            }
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

    fn right_panel_size(ctx: &egui::Context) -> egui::Vec2 {
        egui::containers::panel::PanelState::load(ctx, egui::Id::new("fixture_right"))
            .expect("fixture right panel state")
            .outer_rect
            .size()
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
    fn side_width_writes_only_on_drag_end_and_tracks_window_resize() {
        let mut h = fixture();
        h.run();
        let start = h
            .ctx
            .read_response(egui::Id::new("fixture_right").with("__resize"))
            .expect("fixture resize handle")
            .rect
            .center();
        let end = egui::pos2(start.x - DRAG_WIDEN_PX, start.y);

        h.hover_at(start);
        h.drag_at(start);
        h.hover_at(end);
        h.run();
        assert_eq!(h.state().right_frac, INITIAL_RIGHT_FRAC);
        assert_eq!(h.state().saves, 0);
        h.drop_at(end);
        h.run();
        assert!(h.state().right_frac > INITIAL_RIGHT_FRAC);
        assert_eq!(h.state().saves, 1);

        let saved = h.state().right_frac;
        h.set_size(egui::vec2(RESIZED_WIN_W, FIXTURE_WIN_H));
        h.run();
        assert_eq!(h.state().right_frac, saved);
        assert_eq!(h.state().saves, 1);
        let resized = right_panel_size(&h.ctx);
        assert!((resized.x - RESIZED_WIN_W * saved).abs() < WIDTH_SYNC_EPSILON * 2.0);
    }

    #[test]
    fn open_main_right_forces_main_mode_and_opens_panel() {
        let mut shell = AppShell {
            mode: ShellMode::Settings,
            main_right_open: false,
            right_open: false,
            ..Default::default()
        };
        shell.open_main_right(MainRight::Variables);
        assert_eq!(shell.mode, ShellMode::Main);
        assert_eq!(shell.main_right, MainRight::Variables);
        assert!(shell.main_right_open);
        assert!(!shell.right_open, "Data Editor visibility is independent");
    }

    #[test]
    fn open_mode_opens_both_sides_for_editor_surfaces() {
        let mut shell = AppShell {
            left_open: false,
            right_open: false,
            ..Default::default()
        };
        shell.open_mode(ShellMode::DataEditor);
        assert!(shell.left_open && shell.right_open);
    }

    #[test]
    fn settings_does_not_change_main_right_visibility() {
        let mut shell = AppShell {
            main_right_open: false,
            ..Default::default()
        };
        shell.open_mode(ShellMode::Settings);
        assert!(!shell.main_right_open);
        shell.open_mode(ShellMode::Main);
        assert!(!shell.main_right_open);
    }
}
