//! Settings → app-owned runtime objects: the one place a preference reaches
//! the highlighter, click effect, action log, panic key, Add Action defaults,
//! and the post-reload reset.
//!
//! Process-wide toggles (diag logging, PipeWire idle suspend, autostart) go
//! through [`sqyre_ui::host::Host::apply_runtime_settings`] instead; it runs
//! when the Settings page saves. These objects belong to `SqyreApp`, and any
//! page may write settings, so this runs every frame and only touches what
//! differs.

use crate::app::SqyreApp;
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::data_editor::DataEditor;
use sqyre_ui::icons::cache::IconCache;
use sqyre_ui::preview_tooltip::PreviewTooltipCache;
use sqyre_ui::variables_panel::VariablesPanelUi;

impl SqyreApp {
    /// Bring app-owned runtime objects in line with the current settings.
    /// Runs from `logic`, so it keeps working while the window is hidden.
    pub(crate) fn sync_settings(&mut self) {
        let runtime = &self.settings_ui.settings().runtime;
        if self.run_session.highlighter.is_enabled() != runtime.highlight_active_action {
            self.run_session
                .highlighter
                .set_enabled(runtime.highlight_active_action);
        }
        if self.run_session.click_fx.is_enabled() != runtime.click_effect {
            self.run_session.click_fx.set_enabled(runtime.click_effect);
        }
        let log = &self.run_session.action_log;
        log.set_log_images(runtime.save_meta_images);
        log.set_log_verbose(runtime.save_meta_images);
        log.set_max_entries(runtime.action_log_max_entries.max(1) as usize);
        // The hook thread reads the panic key from this slot, so Settings
        // edits apply without restarting it.
        let panic_key = sqyre_persist::PanicKey::active_key(&runtime.panic_key);
        if *self.hotkey.panic_key_slot.read() != panic_key {
            *self.hotkey.panic_key_slot.write() = panic_key;
        }
        self.add_action_picker
            .sync_from_settings(self.settings_ui.settings());
        if self.settings_ui.reload_requested {
            self.settings_ui.reload_requested = false;
            self.reset_after_reload();
        }
    }

    /// The data directory was reloaded from disk: drop selection, history,
    /// drafts and caches that point at the old data.
    fn reset_after_reload(&mut self) {
        self.workspace
            .library
            .catalog_mut()
            .apply_monitor_layout(sqyre_ui::host::get().monitors());
        self.workspace.selected_macro = 0;
        self.editor().clear_selected_actions();
        self.tree.histories.clear();
        self.tree.tooltip.cancel();
        self.add_action_picker = AddActionPicker::default();
        self.add_action_picker
            .load_from_settings(self.settings_ui.settings());
        self.data_editor = DataEditor::default();
        self.variables_panel = VariablesPanelUi::default();
        self.macro_list.close_page_popups();
        self.assets.icon_cache = IconCache::new();
        self.assets.preview_tooltips = PreviewTooltipCache::new();
        self.refresh_macro_hotkey_bindings();
    }
}
