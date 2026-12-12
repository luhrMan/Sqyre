//! Drain native overlay-button context-menu actions into the Data Editor.

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_overlay::OverlayButtonContextAction;
use sqyre_ui::data_editor::EditorTab;

impl SqyreApp {
    /// Commit `ops` to the library (overlay-button edits), the hotkey tag
    /// filters in settings following; [`Self::observe_changes`] saves them when they changed.
    pub(crate) fn commit_library(
        &mut self,
        ops: &[sqyre_persist::EntityOp],
    ) -> Result<sqyre_persist::ChangeReport, sqyre_persist::PersistError> {
        self.workspace.commit(
            ops,
            sqyre_persist::LiveHolders {
                hotkey_tag_filters: &mut self.settings_ui.settings_mut().runtime.hotkey_tag_filters,
            },
        )
    }

    /// Apply Open settings / Disable picks from overlay hosts.
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub(crate) fn drain_overlay_context_actions(&mut self, ctx: &egui::Context) {
        let actions = self.overlay.macro_overlay.drain_context_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            self.apply_overlay_context_action(ctx, action);
        }
    }

    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    fn apply_overlay_context_action(
        &mut self,
        ctx: &egui::Context,
        action: OverlayButtonContextAction,
    ) {
        match action {
            OverlayButtonContextAction::OpenSettings { button_id } => {
                let Some((program, name)) = self
                    .workspace
                    .library
                    .catalog()
                    .overlay_button(&button_id)
                    .map(|b| (b.program.clone(), b.name.clone()))
                else {
                    return;
                };
                self.focus_main_window(ctx);
                crate::shell::navigate_to(self, crate::shell::Page::DataEditor);
                self.data_editor.open_entity(
                    EditorTab::Entity(sqyre_domain::ProgramEntityKind::OverlayButton),
                    &program,
                    &name,
                    self.workspace.library.catalog(),
                    self.settings_ui.settings(),
                );
            }
            OverlayButtonContextAction::Disable { button_id } => {
                if let Some(op) = self.data_editor.set_overlay_button_enabled(
                    self.workspace.library.catalog(),
                    &button_id,
                    false,
                ) {
                    if let Err(e) = self.commit_library(&[op]) {
                        sqyre_ui::host::log::warn(format_args!("disable overlay button: {e}"));
                    }
                }
            }
        }
    }

    /// Bring the main window forward (tray-hidden or backgrounded).
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    fn focus_main_window(&mut self, ctx: &egui::Context) {
        #[cfg(target_os = "android")]
        {
            let _ = ctx;
            if let Err(e) = sqyre_android::bridge::show_shell() {
                sqyre_ports::note(&format!("overlay: show shell: {e}"));
            }
        }
        #[cfg(not(target_os = "android"))]
        {
            self.tray.show(ctx);
        }
    }
}
