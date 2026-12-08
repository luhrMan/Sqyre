//! The one key / hotkey record prompt: opening suspends macro hotkeys, the
//! prompt shows what was pressed until Save or Cancel, then waits for the
//! keys to be released before resuming.

use crate::layout::show_prompt;
use crate::record::target::ChordRecordTarget;
use crate::widgets::{confirm_cancel_buttons, ConfirmCancel};
use egui;
use sqyre_hotkeys::{chord_fully_released, format_hotkey, MacroHotkeyBridge};
use std::collections::HashSet;
use std::time::Duration;

/// Key / hotkey record prompt state.
#[derive(Debug, Clone, Default)]
pub enum ChordRecordUi {
    #[default]
    Closed,
    Recording {
        /// Keys down last frame.
        held: Vec<String>,
        /// What Save records: the keys down when a key was last pressed (one
        /// key for [`ChordRecordTarget::Key`]). Releasing keys keeps it.
        chord: Vec<String>,
        target: ChordRecordTarget,
    },
    /// Saved; wait for release before resuming macro hotkeys.
    WaitingRelease { chord: Vec<String> },
}

impl ChordRecordUi {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Start recording for `target` unless a prompt is already up.
    pub fn open(&mut self, macro_hotkeys: &MacroHotkeyBridge, target: ChordRecordTarget) {
        if self.is_open() {
            return;
        }
        macro_hotkeys.suspend();
        *self = Self::Recording {
            held: Vec::new(),
            chord: Vec::new(),
            target,
        };
    }

    /// Cancel a recording that was not saved (resumes macro hotkeys). A saved
    /// chord still waits for its release.
    pub fn cancel(&mut self, macro_hotkeys: &MacroHotkeyBridge) {
        if matches!(self, Self::Recording { .. }) {
            macro_hotkeys.resume();
            *self = Self::Closed;
        }
    }

    /// Paint the prompt; returns the saved chord and its target once.
    ///
    /// Every key (Esc and Enter too) is recordable, so only the buttons
    /// save or cancel.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        macro_hotkeys: &MacroHotkeyBridge,
    ) -> Option<(Vec<String>, ChordRecordTarget)> {
        let id = egui::Id::new("sqyre_chord_record");
        match self {
            Self::Closed => None,
            Self::WaitingRelease { chord } => {
                let pressed: HashSet<String> = macro_hotkeys.pressed_keys().into_iter().collect();
                if chord_fully_released(&pressed, chord) {
                    macro_hotkeys.resume();
                    *self = Self::Closed;
                    return None;
                }
                show_prompt(ctx, id, |ui, _| {
                    ui.label("Release the keys to finish…");
                });
                ctx.request_repaint();
                None
            }
            Self::Recording {
                held,
                chord,
                target,
            } => {
                let pressed = macro_hotkeys.pressed_keys();
                if let Some(new) = pressed.iter().rfind(|k| !held.contains(k)) {
                    *chord = if *target == ChordRecordTarget::Key {
                        vec![new.clone()]
                    } else {
                        pressed.clone()
                    };
                }
                *held = pressed;

                let mut outcome = ConfirmCancel::None;
                show_prompt(ctx, id, |ui, _| {
                    ui.label(if *target == ChordRecordTarget::Key {
                        "Press the key you want to use, then Save."
                    } else {
                        "Press your hotkey, then Save."
                    });
                    crate::layout::section_separator(ui);
                    ui.monospace(if chord.is_empty() {
                        "(nothing pressed)".to_owned()
                    } else {
                        format_hotkey(chord)
                    });
                    outcome = confirm_cancel_buttons(ui, "Save", !chord.is_empty());
                });
                match outcome {
                    ConfirmCancel::None => {
                        ctx.request_repaint_after(Duration::from_millis(16));
                        None
                    }
                    ConfirmCancel::Cancel => {
                        macro_hotkeys.resume();
                        *self = Self::Closed;
                        None
                    }
                    ConfirmCancel::Confirm => {
                        let (chord, target) = (std::mem::take(chord), *target);
                        *self = Self::WaitingRelease {
                            chord: chord.clone(),
                        };
                        ctx.request_repaint();
                        Some((chord, target))
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    struct Host {
        ui: ChordRecordUi,
        keys: MacroHotkeyBridge,
        saved: Option<(Vec<String>, ChordRecordTarget)>,
    }

    fn harness(target: ChordRecordTarget) -> egui_kittest::Harness<'static, Host> {
        let keys = MacroHotkeyBridge::new();
        let mut ui = ChordRecordUi::default();
        ui.open(&keys, target);
        crate::widgets::test_util::harness_ui(
            egui::vec2(640.0, 480.0),
            |ui, host: &mut Host| {
                if let Some(saved) = host.ui.show(ui.ctx(), &host.keys) {
                    host.saved = Some(saved);
                }
            },
            Host {
                ui,
                keys,
                saved: None,
            },
        )
    }

    fn hold(harness: &mut egui_kittest::Harness<'static, Host>, names: &[&'static str]) {
        let pressed: HashSet<&'static str> = names.iter().copied().collect();
        harness.state().keys.on_pressed_keys(&pressed, &|_| {});
        harness.run_steps(2);
    }

    fn click(harness: &mut egui_kittest::Harness<'static, Host>, label: &str) {
        harness.get_by_label(label).click();
        harness.run_steps(2);
    }

    /// A chord stays after release; Save returns it and resumes hotkeys.
    #[test]
    fn released_chord_is_kept_until_save() {
        let mut harness = harness(ChordRecordTarget::Inferred);
        hold(&mut harness, &["ctrl"]);
        hold(&mut harness, &["ctrl", "a"]);
        hold(&mut harness, &[]);
        assert!(harness.state().keys.is_suspended());
        click(&mut harness, "Save");
        let (chord, target) = harness.state().saved.clone().expect("saved");
        assert_eq!(chord.len(), 2);
        assert_eq!(target, ChordRecordTarget::Inferred);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }

    /// Esc is a key like any other; only Cancel dismisses.
    #[test]
    fn esc_is_recorded_and_cancel_dismisses() {
        let mut harness = harness(ChordRecordTarget::Key);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().ui.is_open());
        hold(&mut harness, &["esc"]);
        harness.get_by_label("esc");
        click(&mut harness, "Cancel");
        assert!(harness.state().saved.is_none());
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }

    /// A single-key target keeps only the newest key pressed.
    #[test]
    fn key_target_keeps_the_newest_key() {
        let mut harness = harness(ChordRecordTarget::Key);
        hold(&mut harness, &["a"]);
        hold(&mut harness, &["a", "b"]);
        click(&mut harness, "Save");
        let (chord, _) = harness.state().saved.clone().expect("saved");
        assert_eq!(chord, ["b".to_string()]);
    }

    /// Save is disabled until something was pressed.
    #[test]
    fn save_waits_for_a_key() {
        let mut harness = harness(ChordRecordTarget::Inferred);
        harness.run_steps(2);
        click(&mut harness, "Save");
        assert!(harness.state().saved.is_none());
        assert!(harness.state().ui.is_open());
    }

    /// Saved while held: hotkeys stay suspended until the keys come up.
    #[test]
    fn saved_chord_waits_for_release() {
        let mut harness = harness(ChordRecordTarget::Inferred);
        hold(&mut harness, &["a"]);
        click(&mut harness, "Save");
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        hold(&mut harness, &[]);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }
}
