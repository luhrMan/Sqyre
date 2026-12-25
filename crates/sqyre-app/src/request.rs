//! What an area asks to have done outside itself (`SqyreApp::carry_out`).

use sqyre_domain::{kind, EntityName};
use sqyre_executor::Launch;
use sqyre_ui::{Command, Path};

use crate::view::data::DataTab;
use crate::view::PageKind;

/// One step for the app to take, in the order asked. Commits need none.
#[derive(Clone)]
pub(crate) enum Request {
    ShowPage(PageKind),
    Select(Path),
    /// Open the surface at a path.
    Open(Path),
    Run(Path, Command),
    /// Start a macro, from an origin.
    Launch(EntityName<kind::Macro>, Launch),
    /// Hide Sqyre's window in the tray, or show it again.
    ToggleWindow,
    /// Make an entity of the tab's kind in the selected program, and show
    /// that tab even when none can be made.
    NewEntity(DataTab),
}
