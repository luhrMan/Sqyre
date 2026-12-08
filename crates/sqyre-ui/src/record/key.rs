//! Single-key record dialog.

use crate::record::chord::{Capture, ChordRecord};
use crate::widgets::dismiss_row;
use egui;
use sqyre_hotkeys::MacroHotkeyBridge;

/// Records one key; the first key pressed is saved.
pub type KeyRecordUi = ChordRecord<()>;

impl ChordRecord<()> {
    pub fn open(&mut self, macro_hotkeys: &MacroHotkeyBridge) {
        self.start(macro_hotkeys, ());
    }

    /// Draw the prompt; returns the recorded key once, when it is pressed.
    ///
    /// Escape is a recordable key. Use Cancel to dismiss without saving.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        macro_hotkeys: &MacroHotkeyBridge,
    ) -> Option<String> {
        self.show_with(
            ctx,
            macro_hotkeys,
            "Record key",
            "Release the key to finish…",
            |(), ui, pressed| {
                ui.label(
                    "Press the key you want to use.\nThe first key you press is saved.\nUse Cancel to dismiss without saving.",
                );
                crate::layout::section_separator(ui);
                ui.monospace("(no key)");
                // Escape is recordable — button only (no Esc dismiss).
                if dismiss_row(ui, false) {
                    Capture::Cancel
                } else if let Some(key) = pressed.into_iter().next() {
                    Capture::Done {
                        chord: vec![key.clone()],
                        out: key,
                    }
                } else {
                    Capture::Waiting
                }
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui;
    use egui_kittest::kittest::Queryable;
    use std::collections::HashSet;

    struct Host {
        ui: KeyRecordUi,
        keys: MacroHotkeyBridge,
        saved: Option<String>,
    }

    fn harness() -> egui_kittest::Harness<'static, Host> {
        crate::widgets::test_util::harness_ui(
            egui::vec2(640.0, 480.0),
            |ui, host: &mut Host| {
                if let Some(key) = host.ui.show(ui.ctx(), &host.keys) {
                    host.saved = Some(key);
                }
            },
            Host {
                ui: KeyRecordUi::default(),
                keys: MacroHotkeyBridge::new(),
                saved: None,
            },
        )
    }

    fn open(harness: &mut egui_kittest::Harness<'static, Host>) {
        let keys = harness.state().keys.clone();
        harness.state_mut().ui.open(&keys);
    }

    fn hold(harness: &egui_kittest::Harness<'static, Host>, names: &[&'static str]) {
        let pressed: HashSet<&'static str> = names.iter().copied().collect();
        harness.state().keys.on_pressed_keys(&pressed, &|_| {});
    }

    #[test]
    fn esc_is_recorded_and_release_resumes() {
        let mut harness = harness();
        open(&mut harness);
        hold(&harness, &["esc"]);
        harness.run_steps(2);
        assert_eq!(harness.state().saved.as_deref(), Some("esc"));
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        hold(&harness, &[]);
        harness.run_steps(2);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
        assert_eq!(harness.state().saved.as_deref(), Some("esc"));
    }

    #[test]
    fn escape_key_does_not_dismiss_cancel_does() {
        let mut harness = harness();
        open(&mut harness);
        harness.run_steps(2);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        assert!(harness.state().saved.is_none());
        harness.get_by_label("Cancel").click();
        harness.run_steps(2);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
        assert!(harness.state().saved.is_none());
    }
}
