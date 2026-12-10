//! Data Editor mode shell: programs left (editor tabs in its bottom bar),
//! form middle, the selected program's entities right.

use eframe::egui;

use crate::app::SqyreApp;
use sqyre_ui::layout::{PageExit, PanelSlots, ShellPage};
use sqyre_ui::widgets::status_banner::StatusBanner;

/// The Data Editor: programs left with the editor tabs below, form center,
/// entities right.
pub struct DataEditorShell;

impl ShellPage<SqyreApp> for DataEditorShell {
    fn toolbar(&self, ui: &mut egui::Ui, app: &mut SqyreApp) {
        crate::shell::toolbar::app_top_row1_data_editor(app, ui);
    }
    fn status<'s>(&self, app: &'s SqyreApp) -> Option<&'s StatusBanner> {
        Some(&app.data_editor.status_banner)
    }
    fn left(&self) -> PanelSlots<'static, SqyreApp> {
        PanelSlots {
            add_top: Some(Box::new(|ui, app| {
                let de_ctx = ui.ctx().clone();
                app.data_editor
                    .paint_program_bar(ui, crate::data_editor_ctx!(app, &de_ctx));
            })),
            add_middle: Box::new(|ui, app| {
                app.data_editor.paint_programs(
                    ui,
                    app.workspace.library.catalog(),
                    &mut app.assets.icon_cache,
                    app.settings_ui.settings(),
                );
            }),
            add_bottom: Some(Box::new(|ui, app| {
                app.data_editor.paint_tabs(
                    ui,
                    app.workspace.library.catalog(),
                    app.settings_ui.settings(),
                );
            })),
        }
    }
    fn right(&self) -> PanelSlots<'static, SqyreApp> {
        right_panel()
    }
    fn center(&self, ui: &mut egui::Ui, app: &mut SqyreApp) -> PageExit {
        central(app, ui)
    }
    fn enter(&self, app: &mut SqyreApp) {
        app.shell.open_sides();
    }
    fn leave(&self, app: &mut SqyreApp) {
        app.data_editor.close_page_popups();
    }
}

/// Build a [`sqyre_ui::data_editor::DataEditorCtx`] from an app's disjoint parts.
/// A macro (not a `&mut self` method) so `icons` and `preview_tooltips`, both
/// under `app.assets`, can be borrowed at once.
#[macro_export]
macro_rules! data_editor_ctx {
    ($app:expr, $ctx:expr) => {
        &mut {
            let (macros, catalog) = $app.workspace.library.parts_mut();
            sqyre_ui::data_editor::DataEditorCtx {
                ctx: $ctx,
                db: &mut $app.workspace.db,
                macros,
                catalog,
                icons: &mut $app.assets.icon_cache,
                screen_click: &$app.hotkey.screen_click,
                settings: $app.settings_ui.settings_mut(),
                hotkey_tag_filters: &mut $app.workspace.hotkey_tag_filters,
            }
        }
    };
}

pub fn right_panel() -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    sqyre_ui::layout::PanelSlots::middle(|ui: &mut egui::Ui, app: &mut SqyreApp| {
        let de_ctx = ui.ctx().clone();
        app.data_editor.paint_entities(
            ui,
            crate::data_editor_ctx!(app, &de_ctx),
            &mut app.assets.preview_tooltips,
        );
    })
}

pub fn central(app: &mut SqyreApp, ui: &mut egui::Ui) -> PageExit {
    let selected = app.workspace.selected_macro;
    let de_ctx = ui.ctx().clone();
    app.data_editor.paint_form(
        ui,
        crate::data_editor_ctx!(app, &de_ctx),
        selected,
        &mut app.assets.preview_tooltips,
    )
}

impl SqyreApp {
    /// Snapshot the focused catalog program for New / Screen Cap targeting.
    pub(crate) fn refresh_focused_program_hint(&mut self) {
        #[cfg(feature = "native-runtime")]
        {
            let hint = self.overlay.macro_overlay.last_foreign_focus();
            let program = crate::hotkeys::focus_tags::focused_editor_program(
                sqyre_persist::CatalogView::from(self.workspace.library.catalog()),
                hint.as_ref(),
                || sqyre_capture::get_active_window().ok().flatten(),
            );
            self.data_editor.set_focused_program_hint(program);
        }
        #[cfg(not(feature = "native-runtime"))]
        {
            self.data_editor.set_focused_program_hint(None);
        }
    }
}
