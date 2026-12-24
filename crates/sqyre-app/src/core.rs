//! What every area shares: the library and what derives from it. Nothing a
//! page selects, types, filters or opens belongs here.

use std::collections::HashMap;
use std::sync::Arc;

use sqyre_domain::{NameKey, TagName};
use sqyre_persist::{DataDir, LibraryHandle};

use crate::catalog::{ItemIcons, LibraryCatalog, LibraryLookup};

/// The services and library data every area can reach.
pub(crate) struct Core {
    pub(crate) library: LibraryData,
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
