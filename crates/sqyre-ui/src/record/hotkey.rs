//! Macro hotkey record dialog.

use crate::record::chord::{Capture, ChordRecord};
use crate::record::target::ChordRecordTarget;
use crate::widgets::dismiss_row;
use egui;
use sqyre_hotkeys::{format_hotkey, MacroHotkeyBridge};
use web_time::{Duration, Instant};

const STABLE_FOR: Duration = Duration::from_secs(1);

/// Records a chord once it stays unchanged for [`STABLE_FOR`].
pub type HotkeyRecordUi = ChordRecord<HotkeyCapture>;

/// The chord being held and where it lands.
#[derive(Debug, Clone)]
pub struct HotkeyCapture {
    last_chord: Vec<String>,
    stable_since: Option<Instant>,
    target: ChordRecordTarget,
}

impl ChordRecord<HotkeyCapture> {
    /// Record for Pause / Navigate Key drafts, or the selected macro hotkey.
    pub fn open(&mut self, macro_hotkeys: &MacroHotkeyBridge) {
        self.open_for(macro_hotkeys, ChordRecordTarget::Inferred);
    }

    /// Record for a specific destination (e.g. a Navigate Select chord slot).
    pub(crate) fn open_for(
        &mut self,
        macro_hotkeys: &MacroHotkeyBridge,
        target: ChordRecordTarget,
    ) {
        self.start(
            macro_hotkeys,
            HotkeyCapture {
                last_chord: Vec::new(),
                stable_since: None,
                target,
            },
        );
    }

    /// Draw the prompt; returns the chord + destination once it held still
    /// for [`STABLE_FOR`].
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        macro_hotkeys: &MacroHotkeyBridge,
    ) -> Option<(Vec<String>, ChordRecordTarget)> {
        self.show_with(
            ctx,
            macro_hotkeys,
            "Record hotkey",
            "Release the hotkey to finish…",
            |rec, ui, pressed| {
                if pressed != rec.last_chord {
                    rec.stable_since = (!pressed.is_empty()).then(Instant::now);
                    rec.last_chord = pressed;
                }
                let held = rec.stable_since.map_or(Duration::ZERO, |s| s.elapsed());
                let progress = (held.as_secs_f32() / STABLE_FOR.as_secs_f32()).min(1.0);

                ui.label(
                    "Hold your hotkey. When it stays unchanged for 1 second, it will be saved.\nUse Cancel to dismiss (Esc when no keys are held).",
                );
                crate::layout::section_separator(ui);
                ui.monospace(if rec.last_chord.is_empty() {
                    "(no keys)".to_string()
                } else {
                    format_hotkey(&rec.last_chord)
                });
                ui.add(
                    egui::ProgressBar::new(progress)
                        .desired_width(280.0)
                        .show_percentage(),
                );
                // Esc dismisses only while no keys are held (Esc may join the chord).
                if dismiss_row(ui, rec.last_chord.is_empty()) {
                    Capture::Cancel
                } else if rec.stable_since.is_some() && held >= STABLE_FOR {
                    Capture::Done {
                        chord: rec.last_chord.clone(),
                        out: (rec.last_chord.clone(), rec.target),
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
        ui: HotkeyRecordUi,
        keys: MacroHotkeyBridge,
    }

    fn harness() -> egui_kittest::Harness<'static, Host> {
        crate::widgets::test_util::harness_ui(
            egui::vec2(640.0, 480.0),
            |ui, host: &mut Host| {
                let _ = host.ui.show(ui.ctx(), &host.keys);
            },
            Host {
                ui: HotkeyRecordUi::default(),
                keys: MacroHotkeyBridge::new(),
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
    fn esc_with_empty_chord_dismisses_and_resumes() {
        let mut harness = harness();
        open(&mut harness);
        harness.run_steps(2);
        assert!(harness.state().keys.is_suspended());
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }

    #[test]
    fn esc_held_joins_chord_without_dismiss() {
        let mut harness = harness();
        open(&mut harness);
        hold(&harness, &["esc"]);
        harness.run_steps(2);
        harness.key_press(egui::Key::Escape);
        harness.run_steps(2);
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        harness.get_by_label("esc");
    }

    #[test]
    fn cancel_while_chord_held_dismisses_and_resumes() {
        let mut harness = harness();
        open(&mut harness);
        hold(&harness, &["ctrl", "a"]);
        harness.run_steps(2);
        harness.get_by_label("Cancel").click();
        harness.run_steps(2);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }

    #[test]
    fn waiting_release_stays_suspended_until_release() {
        let mut harness = harness();
        open(&mut harness);
        harness.state_mut().ui = HotkeyRecordUi::WaitingRelease {
            chord: vec!["a".into()],
        };
        hold(&harness, &["a"]);
        harness.run_steps(2);
        assert!(harness.state().ui.is_open());
        assert!(harness.state().keys.is_suspended());
        hold(&harness, &[]);
        harness.run_steps(2);
        assert!(!harness.state().ui.is_open());
        assert!(!harness.state().keys.is_suspended());
    }
}
