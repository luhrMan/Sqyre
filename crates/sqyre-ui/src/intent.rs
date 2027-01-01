//! Intents the walk emits and commands they dispatch.

use crate::path::Path;
use sqyre_domain::{EntityKind, MonitorSlot};

use crate::widgets::icon::glyph;
use crate::widgets::place_tip::PlaceRef;
use crate::widgets::tree::{TreeMove, TreeNode};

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

/// A [`Place`] but for the side panels, which show a side view through
/// `ShowCx::side` so that their strips say what they hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    Toolbar,
    Center,
    Window,
}

impl From<Room> for Place {
    fn from(room: Room) -> Self {
        match room {
            Room::Toolbar => Self::Toolbar,
            Room::Center => Self::Center,
            Room::Window => Self::Window,
        }
    }
}

impl From<crate::view::SidePanel> for Place {
    fn from(side: crate::view::SidePanel) -> Self {
        match side {
            crate::view::SidePanel::Left => Self::Left,
            crate::view::SidePanel::Right => Self::Right,
        }
    }
}

/// One user command, dispatched from `Intent::Run` however it was
/// offered (button, menu, shortcut, palette).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    New,
    Duplicate,
    Rename,
    /// Make a macro a favorite, or no longer one.
    ToggleFavorite,
    /// Turn a macro's hotkey off, or on again.
    ToggleHotkey,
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

/// A step through the library's changes, as a button or a menu shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryStep {
    Undo,
    Redo,
}

impl HistoryStep {
    pub fn label(self) -> &'static str {
        match self {
            Self::Undo => "Undo",
            Self::Redo => "Redo",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Undo => glyph::ARROW_COUNTER_CLOCKWISE,
            Self::Redo => glyph::ARROW_CLOCKWISE,
        }
    }

    /// What takes the step.
    pub fn intent(self) -> Intent {
        let command = match self {
            Self::Undo => Command::Undo,
            Self::Redo => Command::Redo,
        };
        Intent::Run(Path::root(), command)
    }
}

/// Something blank to make for a field: a picker's `+` (`lists.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewEntity {
    /// The field it goes in ([`FrameCx::take_made`](crate::FrameCx::take_made)).
    pub field: Path,
    pub kind: EntityKind,
    /// The program it goes in, for a kind that programs hold.
    pub program: Option<String>,
    /// Its name; empty for the one New gives.
    pub name: String,
}

/// What a frame asks the app to do, applied after the frame.
#[derive(Clone, Debug, PartialEq)]
pub enum Intent {
    Select(Path),
    /// Select it from a closed panel's strip: no panel opens with it.
    Switch(Path),
    Open(Path),
    Close(Path),
    Run(Path, Command),
    Confirm(Path),
    /// A widget changed a draft at `path`; derived data recomputes
    /// before the next frame.
    Edited(Path),
    /// Make this and put it in its field.
    Make(NewEntity),
    /// Several of the action tree's rows are selected, or none.
    SelectRows(Vec<TreeNode>),
    /// Empty space of an inner list, tree or grid: unselect what it held.
    Deselect(Path),
    /// Add the actions this clipboard text holds.
    Paste(String),
    /// The pointer is on what names this place: outline it on the
    /// desktop. Said each frame while it is, for each place named.
    Preview(PlaceRef),
    /// Look at this monitor: a canvas has no picture of it to draw over,
    /// or a new one was asked for.
    Look(MonitorSlot),
    /// A tree drag completed: move its actions to their new list/slot.
    MoveActions(TreeMove),
    /// Go to the problem at `path`: open what hides it and focus its field.
    GoTo(Path),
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
