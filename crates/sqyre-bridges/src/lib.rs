//! Pure bridges between a global input hook and the UI and run
//! (`structure/README.md`).
//!
//! A hook backend only turns its native events into [`HookEvent`]s; the
//! [`Router`] decides what each one does, once for every OS
//! (`docs/examples/runtime/global-keys.md`). Each bridge is a shared value
//! the hook thread writes and the UI or run reads. Nothing here starts a
//! thread or calls the OS: a wait blocks on a condvar a test can drive.

#![forbid(unsafe_code)]

mod chord;
mod continue_wait;
mod desktop_shortcuts;
mod macro_chords;
mod pending;
mod pointer;
mod recording;
mod router;
mod screen_click;
mod stop;

pub use chord::Chord;
pub use continue_wait::{ContinueSource, ContinueWait};
pub use desktop_shortcuts::{is_macro_offer, shortcut_offers, DesktopShortcuts, ShortcutOffer};
pub use macro_chords::{ChordBinding, MacroChords, ShortcutEdge};
pub use pending::{partition_pending, ChordGroup, Pending};
pub use pointer::{PanicKey, PointerButtons};
pub use recording::{RecordEvent, Recording, RecordingStatus};
pub use router::{Bridges, Effects, Fired, HookEvent, Router, Stop};
pub use screen_click::{ClickTarget, Picked, PointerSource, ScreenClick, ScreenClickDraft};
pub use stop::StopFlag;
