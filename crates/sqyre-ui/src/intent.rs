//! Intents the walk emits and commands they dispatch.

use crate::path::Path;
use sqyre_domain::{kind, EntityId, EntityKind, MonitorSlot};

use crate::widgets::tree::TreeMove;

/// Where a node's view sits in the shell (I15 depth → place). A view
/// type's `#[derive(View)]` fields say their place; the walk switches
/// on it exhaustively. Show order is not declaration order: the
/// derive emits placed fields toolbar, left, right, centre, window
/// (see `layout`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// The toolbar: page tabs, commands and the status line.
    Toolbar,
    /// A page's first level: its list panel.
    Left,
    /// The selected node: the centre panel.
    Center,
    /// Its child: the right panel.
    Right,
    /// Deeper than the right panel: a `Window` surface.
    Window,
}

/// One user command, dispatched from `Intent::Run` however it was
/// offered (button, menu, shortcut, palette).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Duplicate,
    Rename,
    Delete,
    Copy,
    Cut,
    Move,
    Save,
    Undo,
    Redo,
    /// Run the macro the intent's path names.
    RunMacro,
    /// Stop the running macro.
    StopRun,
    /// Dismiss every warning (the status line's dismiss button).
    DismissWarnings,
}

/// What a frame asks the app to do, applied after the frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Intent {
    Select(Path),
    Open(Path),
    Close(Path),
    Run(Path, Command),
    Confirm(Path),
    /// A widget changed a draft at `path`; derived data recomputes
    /// before the next frame.
    Edited(Path),
    /// Several of the tree's actions are selected, never none.
    SelectActions(Vec<EntityId<kind::Action>>),
    /// Add the actions this clipboard text holds.
    Paste(String),
    /// The pointer is on this option, by its wire text, in an open menu
    /// of places. Said each frame while it is.
    Preview(EntityKind, String),
    /// Look at this monitor: a canvas has no picture of it to draw over,
    /// or a new one was asked for.
    Look(MonitorSlot),
    /// A tree drag completed: move its actions to their new list/slot.
    MoveActions(TreeMove),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intents_carry_their_path() {
        let p = Path::named("macros");
        assert_eq!(Intent::Select(p.clone()), Intent::Select(p));
    }
}
