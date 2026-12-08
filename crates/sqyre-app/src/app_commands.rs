//! Runs a [`CommandKind`] from the palette, toolbar, or shortcuts.

use crate::status_line::OpError;
use crate::SqyreApp;
use eframe::egui;
use sqyre_ui::command_palette::CommandKind;

impl SqyreApp {
    /// Dispatch a shell command from the palette, toolbar, or shortcuts.
    pub(crate) fn run_command(&mut self, ctx: &egui::Context, kind: CommandKind) {
        match kind {
            CommandKind::AddAction { action_type } => {
                let action = self.add_action_picker.create_action(action_type);
                let anchor = ctx
                    .pointer_interact_pos()
                    .unwrap_or_else(|| ctx.content_rect().center());
                self.insert_blank_action(action, anchor);
            }
            CommandKind::OpenAddActionPicker => {
                self.add_action_picker.reset();
                self.shell
                    .open_macro_right(crate::app_shell::MacroRight::AddAction);
            }
            CommandKind::OpenMacro { name } => {
                self.shell
                    .open_macro_right(crate::app_shell::MacroRight::MacroList);
                self.select_macro_by_name(&name);
            }
            CommandKind::NewMacro => self.create_macro(),
            CommandKind::OpenDataEditor => {
                self.shell.navigate_to(crate::app_shell::Page::DataEditor);
            }
            CommandKind::OpenEditorTab { tab } => {
                self.shell.navigate_to(crate::app_shell::Page::DataEditor);
                self.data_editor.open_tab(
                    tab,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::OpenSettings => {
                self.shell.navigate_to(crate::app_shell::Page::Settings);
            }
            CommandKind::OpenVariables => {
                self.shell.navigate_to(crate::app_shell::Page::MacroPage);
                crate::app_shell::macro_page::set_center(
                    self,
                    crate::app_shell::MacroCenter::Variables,
                );
            }
            CommandKind::OpenAiMacroBuilder => {
                self.shell.navigate_to(crate::app_shell::Page::MacroPage);
                self.macro_prompt_builder.start();
                crate::app_shell::macro_page::set_center(
                    self,
                    crate::app_shell::MacroCenter::AiBuilder,
                );
            }
            CommandKind::OpenYamlMacroBuilder => {
                self.shell.navigate_to(crate::app_shell::Page::MacroPage);
                if self
                    .run_session
                    .state
                    .running
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    crate::app_shell::macro_page::set_center(
                        self,
                        crate::app_shell::MacroCenter::MacroTree,
                    );
                    self.run_session.state.status.set_err(&OpError::new(
                        "Open YAML Macro Builder",
                        "a macro is running.",
                    ));
                } else {
                    let selected = self.workspace.macros.get(self.workspace.selected_macro);
                    self.macro_yaml_builder.start(selected);
                    crate::app_shell::macro_page::set_center(
                        self,
                        crate::app_shell::MacroCenter::YamlBuilder,
                    );
                }
            }
            CommandKind::ShowMacroList => {
                self.shell
                    .open_macro_right(crate::app_shell::MacroRight::MacroList);
            }
            CommandKind::NewCatalogEntity { tab } => {
                self.shell.navigate_to(crate::app_shell::Page::DataEditor);
                self.refresh_focused_program_hint();
                self.data_editor
                    .open_new(tab, crate::data_editor_ctx!(self, ctx));
            }
            CommandKind::OpenProgram { name } => {
                self.shell.navigate_to(crate::app_shell::Page::DataEditor);
                self.data_editor.open_program(
                    &name,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::OpenCatalogEntity {
                tab,
                program,
                entity,
            } => {
                self.shell.navigate_to(crate::app_shell::Page::DataEditor);
                self.data_editor.open_entity(
                    tab,
                    &program,
                    &entity,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::CopySelection => {
                let _ = self.copy_selection(ctx);
            }
            CommandKind::CutSelection => {
                let _ = self.cut_selection(ctx);
            }
            CommandKind::PasteClipboard => {
                let _ = self.paste_clipboard();
            }
            CommandKind::UndoTree => {
                self.undo_tree();
            }
            CommandKind::RedoTree => {
                self.redo_tree();
            }
            CommandKind::NudgeSelection { up } => {
                let _ = self.nudge_selection(up);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Toolbar + shortcut tree/shell ops share these `CommandKind`s.
    fn shell_tree_dispatch_kinds() -> [CommandKind; 8] {
        [
            CommandKind::CopySelection,
            CommandKind::CutSelection,
            CommandKind::PasteClipboard,
            CommandKind::UndoTree,
            CommandKind::RedoTree,
            CommandKind::NudgeSelection { up: true },
            CommandKind::NudgeSelection { up: false },
            CommandKind::OpenAddActionPicker,
        ]
    }

    #[test]
    fn shell_tree_kinds_dispatch_through_run_command() {
        let ctx = egui::Context::default();
        let mut app = crate::SqyreApp::for_tests();
        for kind in shell_tree_dispatch_kinds() {
            // Smoke: each shared kind has a `run_command` arm (no panic).
            app.run_command(&ctx, kind);
        }
        app.shell.navigate_to(crate::app_shell::Page::Settings);
        app.run_command(&ctx, CommandKind::OpenVariables);
        assert_eq!(app.shell.page, crate::app_shell::Page::MacroPage);
        assert_eq!(
            app.shell.macro_center,
            crate::app_shell::MacroCenter::Variables,
            "OpenVariables shows the selected macro's variables in the middle"
        );
    }

    /// Opening a builder from another page shows it on the macro page.
    #[test]
    fn builder_commands_show_the_macro_page() {
        let ctx = egui::Context::default();
        for (kind, center) in [
            (
                CommandKind::OpenAiMacroBuilder,
                crate::app_shell::MacroCenter::AiBuilder,
            ),
            (
                CommandKind::OpenYamlMacroBuilder,
                crate::app_shell::MacroCenter::YamlBuilder,
            ),
        ] {
            let mut app = crate::SqyreApp::for_tests();
            app.shell.navigate_to(crate::app_shell::Page::Settings);
            app.run_command(&ctx, kind);
            assert_eq!(app.shell.page, crate::app_shell::Page::MacroPage);
            assert_eq!(app.shell.macro_center, center);
        }
    }
}
