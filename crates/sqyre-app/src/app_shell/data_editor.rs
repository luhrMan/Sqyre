//! Data Editor mode shell: model tabs left, form middle, entities right.

use eframe::egui;

use super::Page;
use crate::SqyreApp;
use sqyre_ui::layout::{PanelSlots, ShellPage};

/// The Data Editor: model tabs left, form center, entities right.
pub struct DataEditorShell;

impl ShellPage<SqyreApp> for DataEditorShell {
    fn toolbar(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::app_shell::toolbar::app_top_row1_data_editor(app, ui);
    }
    fn left(&self) -> PanelSlots<'static, SqyreApp> {
        PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| add_left(app, ui))
    }
    fn right(&self, _app: &SqyreApp) -> PanelSlots<'static, SqyreApp> {
        right_panel()
    }
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        central(app, ui);
    }
    fn finish(&self, app: &mut SqyreApp, _right_open: bool) {
        if !app.data_editor.nav.open {
            app.shell.navigate_to(Page::MacroPage);
        }
    }
}

/// Build a [`sqyre_ui::data_editor::DataEditorCtx`] from an app's disjoint parts.
/// A macro (not a `&mut self` method) so `icons` and `preview_tooltips`, both
/// under `app.assets`, can be borrowed at once.
#[macro_export]
macro_rules! data_editor_ctx {
    ($app:expr, $ctx:expr, $pending_scale:expr) => {
        &mut sqyre_ui::data_editor::DataEditorCtx {
            ctx: $ctx,
            db: &mut $app.workspace.db,
            macros: &mut $app.workspace.macros,
            catalog: &mut $app.workspace.catalog,
            icons: &mut $app.assets.icon_cache,
            screen_click: &$app.hotkey.screen_click,
            settings: $app.settings_ui.settings_mut(),
            hotkey_tag_filters: &mut $app.workspace.hotkey_tag_filters,
            pending_scale: $pending_scale,
        }
    };
}

pub fn add_left(app: &mut SqyreApp, ui: &mut egui::Ui) {
    app.data_editor.nav.open = true;
    app.data_editor
        .paint_tabs(ui, &app.workspace.catalog, app.settings_ui.settings());
}

pub fn right_panel() -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    sqyre_ui::layout::PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
        let pending = app.viewport_scale.pending;
        let de_ctx = ui.ctx().clone();
        app.data_editor.paint_entities(
            ui,
            crate::data_editor_ctx!(app, &de_ctx, pending.as_ref()),
            &mut app.assets.preview_tooltips,
        );
    })
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let pending = app.viewport_scale.pending;
    let selected = app.workspace.selected_macro;
    let de_ctx = ui.ctx().clone();
    app.data_editor.paint_form(
        ui,
        crate::data_editor_ctx!(app, &de_ctx, pending.as_ref()),
        selected,
        &mut app.assets.preview_tooltips,
    );
    if !app.data_editor.nav.open {
        app.shell.navigate_to(Page::MacroPage);
    }
}
