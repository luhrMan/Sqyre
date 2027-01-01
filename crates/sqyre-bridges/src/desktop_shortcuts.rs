//! Shortcuts the desktop delivers itself: what Sqyre offers it, and what
//! each one does (`docs/examples/runtime/global-keys.md`).

use crate::{Bridges, Chord, ChordBinding, Fired, ShortcutEdge, Stop};
use sqyre_domain::{Key, NameKey, FAILSAFE_KEYS};
use std::collections::HashSet;

const MACRO_ID: &str = "macro:";
const STOP_ID: &str = "stop";
const FAILSAFE_ID: &str = "failsafe";
const RECORD_ID: &str = "record";

/// One shortcut offered to the desktop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutOffer {
    /// What the desktop names when it delivers the shortcut.
    pub id: String,
    /// What the desktop shows for it.
    pub description: String,
    /// The keys to suggest; `None` leaves them to the user.
    pub chord: Option<Chord>,
}

/// Whether some press could be both chords, a modifier's sides folded.
fn same_keys(a: &Chord, b: &Chord) -> bool {
    let set = |c: &Chord| c.keys().iter().copied().collect::<HashSet<_>>();
    a.held_in(&set(b)) && b.held_in(&set(a))
}

/// What Sqyre offers the desktop now: each macro hotkey, then stop,
/// failsafe and record.
///
/// Macros sharing a chord are left to the hook, which offers them together
/// in the chooser. A lone Esc is never suggested: the desktop would keep it
/// from every other program. A chord that holds a side button stays on the
/// hook: the desktop cannot deliver those buttons.
pub fn shortcut_offers(bridges: &Bridges) -> Vec<ShortcutOffer> {
    let bindings = bridges.chords.bindings();
    let shared = |b: &ChordBinding| {
        bindings
            .iter()
            .any(|o| o.macro_ != b.macro_ && same_keys(&o.chord, &b.chord))
    };
    let desktop_can_hold = |b: &ChordBinding| {
        b.chord
            .keys()
            .iter()
            .all(|key| key.mouse_button().is_none())
    };
    let macros = bindings
        .iter()
        .filter(|b| !shared(b) && desktop_can_hold(b))
        .map(|b| ShortcutOffer {
            id: format!("{MACRO_ID}{}", b.macro_.as_str()),
            description: format!("Run macro “{}”", b.macro_.as_str()),
            chord: Some(b.chord.clone()),
        });
    let own = |id: &str, description: &str, chord| ShortcutOffer {
        id: id.into(),
        description: description.into(),
        chord,
    };
    let panic = bridges
        .panic_key
        .get()
        .filter(|key| *key != Key::Esc && key.mouse_button().is_none());
    macros
        .chain([
            own(
                STOP_ID,
                "Stop the running macro",
                panic.map(|key| Chord::new(&[key])),
            ),
            own(
                FAILSAFE_ID,
                "Stop the running macro (failsafe)",
                Some(Chord::new(FAILSAFE_KEYS)),
            ),
            own(RECORD_ID, "Start or end a macro recording", None),
        ])
        .collect()
}

/// The macro a shortcut id runs, when it is a macro's.
fn macro_of(id: &str) -> Option<NameKey> {
    id.strip_prefix(MACRO_ID).map(NameKey::of)
}

/// Whether `offer` runs a macro.
pub fn is_macro_offer(offer: &ShortcutOffer) -> bool {
    macro_of(&offer.id).is_some()
}

/// Runs what the desktop delivers, over the same bridges as the hook.
pub struct DesktopShortcuts {
    bridges: Bridges,
    /// The record shortcut now held ended a recording, so letting go of it
    /// starts no other.
    ended_recording: bool,
}

impl DesktopShortcuts {
    pub fn new(bridges: Bridges) -> Self {
        Self {
            bridges,
            ended_recording: false,
        }
    }

    /// The shortcuts the desktop delivers from now on. The hook skips their
    /// macros, so none fires twice; it still reads the panic key and the
    /// failsafe itself.
    pub fn set_owned<'a>(&self, ids: impl IntoIterator<Item = &'a str>) {
        let macros = ids.into_iter().filter_map(macro_of).collect();
        self.bridges.chords.set_desktop_owned(macros);
    }

    /// The desktop delivered `id`.
    pub fn on_shortcut(&mut self, id: &str, edge: ShortcutEdge) -> Fired {
        if let Some(key) = macro_of(id) {
            let fired = self.bridges.chords.on_desktop_shortcut(&key, edge);
            return Fired {
                macros: fired.into_iter().collect(),
                ..Fired::default()
            };
        }
        match (id, edge) {
            (STOP_ID, ShortcutEdge::Activated) => self.stop(Stop::PanicKey),
            (FAILSAFE_ID, ShortcutEdge::Activated) => self.stop(Stop::Failsafe),
            (RECORD_ID, _) => self.record(edge),
            _ => Fired::default(),
        }
    }

    fn stop(&self, stop: Stop) -> Fired {
        self.bridges.stop.raise();
        Fired {
            stop: Some(stop),
            ..Fired::default()
        }
    }

    /// Ends a recording on the press, and starts one on the release, so the
    /// shortcut's own keys stay out of both.
    fn record(&mut self, edge: ShortcutEdge) -> Fired {
        let record = match edge {
            ShortcutEdge::Activated => {
                self.ended_recording = self.bridges.recording.end_from_shortcut();
                false
            }
            // A recorder or a pick that has the keys keeps them.
            ShortcutEdge::Deactivated => {
                !std::mem::take(&mut self.ended_recording) && !self.bridges.chords.is_suspended()
            }
        };
        Fired {
            record,
            ..Fired::default()
        }
    }
}

#[cfg(test)]
mod tests;
