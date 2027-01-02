//! What an area asks to have done outside itself.

use sqyre_domain::{kind, EntityName};
use sqyre_executor::Launch;
use sqyre_ui::{Command, Path, Submenu};

use crate::view::data::DataTab;
use crate::view::PageKind;

/// One step for the app to take, in the order asked. Commits need none.
#[derive(Clone)]
pub(crate) enum Request {
    ShowPage(PageKind),
    Select(Path),
    /// Open the surface at a path.
    Open(Path),
    /// Open this submenu of the Macros page's left bar.
    MacroSubmenu(Submenu),
    Run(Path, Command),
    /// Start a macro, from an origin.
    Launch(EntityName<kind::Macro>, Launch),
    /// End Sqyre, asking first while anything is unsaved.
    Quit,
    /// Hide Sqyre's window in the tray, or show it again.
    ToggleWindow,
    /// Pick two corners on the screen: a Temporary search area for Screen
    /// Cap, selected and so taken.
    PickShotArea,
    /// Make an entity of the tab's kind in the selected program, and show
    /// that tab even when none can be made.
    NewEntity(DataTab),
}
