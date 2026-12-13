//! The hotkey chooser: macros queued by a chord, grouped by the chord that
//! queued them, so macros that share one are offered together
//! (`docs/examples/runtime/overlay-buttons.md`, Hotkey chooser).

use crate::Chord;
use sqyre_next_domain::{kind, Entities, EntityName, HotkeyTrigger, Macro};
use std::collections::HashSet;

/// Macros that share one chord and trigger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordGroup {
    pub chord: Chord,
    pub trigger: HotkeyTrigger,
    pub macros: Vec<EntityName<kind::Macro>>,
}

/// The queued macros, split.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pending {
    /// Macros with a chord, one group per chord and trigger, in the order
    /// their chords were first queued.
    pub groups: Vec<ChordGroup>,
    /// Macros without a chord (an overlay click) or not in the library:
    /// started by name.
    pub direct: Vec<EntityName<kind::Macro>>,
}

/// Split `queued` into chord groups and direct starts. A name queued twice
/// shows once.
pub fn partition_pending(
    queued: &[EntityName<kind::Macro>],
    macros: &Entities<kind::Macro, Macro>,
) -> Pending {
    let mut pending = Pending::default();
    let mut seen = HashSet::new();
    for name in queued {
        if name.is_empty() || !seen.insert(name.key().clone()) {
            continue;
        }
        let chord_of = macros
            .get(name.key())
            .map(|m| (Chord::new(&m.meta.hotkey), m.meta.hotkey_trigger));
        match chord_of {
            Some((chord, trigger)) if !chord.is_empty() => {
                let group = pending
                    .groups
                    .iter_mut()
                    .find(|g| g.chord == chord && g.trigger == trigger);
                match group {
                    Some(group) => group.macros.push(name.clone()),
                    None => pending.groups.push(ChordGroup {
                        chord,
                        trigger,
                        macros: vec![name.clone()],
                    }),
                }
            }
            _ => pending.direct.push(name.clone()),
        }
    }
    pending
}

#[cfg(test)]
mod tests;
