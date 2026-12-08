//! Shared flow of the key and hotkey record prompts: opening suspends macro
//! hotkeys, a modal prompt captures, then waits for release before resuming.

use crate::layout::{show_floater, FloaterOpts};
use egui;
use sqyre_hotkeys::{chord_fully_released, MacroHotkeyBridge};
use std::collections::HashSet;
use std::time::Duration;

/// One record prompt's lifecycle; `R` is what its recording step keeps.
#[derive(Debug, Clone, Default)]
pub enum ChordRecord<R> {
    #[default]
    Closed,
    Recording(R),
    /// Saved; wait for release before resuming macro hotkeys.
    WaitingRelease {
        chord: Vec<String>,
    },
}

/// What one recording frame decided.
pub(crate) enum Capture<O> {
    Waiting,
    Cancel,
    /// `chord` must be released before macro hotkeys resume.
    Done {
        chord: Vec<String>,
        out: O,
    },
}

impl<R> ChordRecord<R> {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::Closed)
    }

    /// Start recording unless a prompt is already up.
    pub(crate) fn start(&mut self, macro_hotkeys: &MacroHotkeyBridge, recording: R) {
        if self.is_open() {
            return;
        }
        macro_hotkeys.suspend();
        *self = Self::Recording(recording);
    }

    /// Cancel a recording that has not captured yet (resumes macro hotkeys).
    /// A captured chord still waits for its release.
    pub fn cancel(&mut self, macro_hotkeys: &MacroHotkeyBridge) {
        if matches!(self, Self::Recording(_)) {
            macro_hotkeys.resume();
            *self = Self::Closed;
        }
    }

    /// Paint the modal prompt titled `title`. While recording, `capture` draws
    /// the body for the held keys and decides; the result comes back once.
    pub(crate) fn show_with<O>(
        &mut self,
        ctx: &egui::Context,
        macro_hotkeys: &MacroHotkeyBridge,
        title: &str,
        release_hint: &str,
        capture: impl FnOnce(&mut R, &mut egui::Ui, Vec<String>) -> Capture<O>,
    ) -> Option<O> {
        match self {
            Self::Closed => None,
            Self::WaitingRelease { chord } => {
                let pressed: HashSet<String> = macro_hotkeys.pressed_keys().into_iter().collect();
                if chord_fully_released(&pressed, chord) {
                    macro_hotkeys.resume();
                    *self = Self::Closed;
                    return None;
                }
                show_floater(
                    ctx,
                    FloaterOpts::fixed(title, egui::Id::new(("sqyre_record_modal", title))),
                    |ui| {
                        ui.label(release_hint);
                    },
                );
                ctx.request_repaint();
                None
            }
            Self::Recording(recording) => {
                let pressed = macro_hotkeys.pressed_keys();
                let mut step = Capture::Waiting;
                show_floater(
                    ctx,
                    FloaterOpts::fixed(title, egui::Id::new(("sqyre_record_modal", title))),
                    |ui| {
                        step = capture(recording, ui, pressed);
                    },
                );
                match step {
                    Capture::Waiting => {
                        ctx.request_repaint_after(Duration::from_millis(16));
                        None
                    }
                    Capture::Cancel => {
                        macro_hotkeys.resume();
                        *self = Self::Closed;
                        None
                    }
                    Capture::Done { chord, out } => {
                        *self = Self::WaitingRelease { chord };
                        ctx.request_repaint();
                        Some(out)
                    }
                }
            }
        }
    }
}
