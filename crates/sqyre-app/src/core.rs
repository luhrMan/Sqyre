//! What every area shares: the library and what derives from it. Nothing a
//! page selects, types, filters or opens belongs here.

use std::collections::HashMap;
use std::sync::Arc;

use sqyre_bridges::Bridges;
use sqyre_domain::{NameKey, TagName};
use sqyre_persist::{DataDir, LibraryHandle};
use sqyre_ui::Jobs;

use crate::catalog::{ItemIcons, LibraryCatalog, LibraryLookup};
use crate::services::{AdapterSet, SharedSinks};

/// The services and library data every area can reach.
pub(crate) struct Core {
    pub(crate) library: LibraryData,
    pub(crate) platform: Platform,
}

/// The library, where it lives, and the caches rebuilt from it on a
/// commit.
pub(crate) struct LibraryData {
    pub(crate) handle: LibraryHandle,
    pub(crate) data_dir: DataDir,
    pub(crate) live_filters: Vec<TagName>,
    pub(crate) lookup: Arc<LibraryLookup>,
    pub(crate) catalog: Arc<LibraryCatalog>,
    /// Every bound program's saved process icon bytes, by name
    /// key (derived at refresh; the selected program's entry may
    /// freshen when its file derivation runs).
    pub(crate) program_icons: HashMap<NameKey, Arc<[u8]>>,
    /// Every item's icon variants, for the icon grids (rebuilt at
    /// commit).
    pub(crate) item_icons: ItemIcons,
}

/// What the app reaches the machine, its runs and its background work
/// through, all built once at startup.
pub(crate) struct Platform {
    pub(crate) adapters: AdapterSet,
    pub(crate) shared: SharedSinks,
    pub(crate) services: Arc<sqyre_ui::Services>,
    pub(crate) bridges: Bridges,
    pub(crate) jobs: Jobs,
}
