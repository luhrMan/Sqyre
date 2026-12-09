//! App side of global hotkeys: the near-cursor chooser for shared chords,
//! while-focused tag filtering, the egui wake on queued macros, and feeding
//! focused-window key state into the hotkey bridges.

pub(crate) mod chooser;
#[cfg(feature = "native-runtime")]
pub(crate) mod focus_tags;
#[cfg(all(
    feature = "native-runtime",
    any(target_os = "linux", target_os = "windows")
))]
pub(crate) mod focused_keys;
pub(crate) mod wake;
