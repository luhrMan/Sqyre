//! What every area shares: the library and what derives from it. Nothing a
//! page selects, types, filters or opens belongs here.

use std::collections::HashMap;
use std::sync::Arc;

use parking_lot::Mutex;
use sqyre_bridges::Bridges;
use sqyre_domain::{NameKey, TagName};
use sqyre_persist::{DataDir, LibraryHandle, Settings};
use sqyre_ui::{FrameCx, Jobs, Path, Problems};

use crate::catalog::{ItemIcons, LibraryCatalog, LibraryLookup};
use crate::services::{AdapterSet, SharedSinks};

/// The services and library data every area can reach.
pub(crate) struct Core {
    pub(crate) library: LibraryData,
    pub(crate) platform: Platform,
    pub(crate) report: Report,
    pub(crate) settings: SettingsStore,
    /// What a frame draws with, rebuilt from the library on a commit.
    pub(crate) cx: FrameCx,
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

/// The problems shown to the user, and which of them the app keeps in
/// step with a value rather than reporting once.
pub(crate) struct Report {
    pub(crate) problems: Arc<Mutex<Problems>>,
    /// Settings problems currently reported, by their walk path.
    pub(crate) settings: Vec<(Path, String)>,
    /// Unknown-variable warnings currently reported, by walk path.
    pub(crate) variables: Vec<(Path, String)>,
}

impl Report {
    pub(crate) fn error(&self, scope: Path, message: impl Into<String>) {
        self.problems.lock().error(scope, message);
    }
}

/// The user's preferences, loaded at startup and saved when they settle
/// (after each intent batch, when changed).
pub(crate) struct SettingsStore {
    pub(crate) value: Settings,
    /// The settings as last saved to disk; a save happens only when
    /// `value` differs from this.
    pub(crate) saved: Settings,
    /// The settings as last attempted to save; a failed save is not
    /// retried until the settings change again.
    attempted: Settings,
    /// Whether saving is blocked (the file did not load).
    blocked: bool,
}

impl SettingsStore {
    /// `value` as loaded, or the defaults standing in for a file that
    /// did not load, which is then never written over.
    pub(crate) fn new(value: Settings, blocked: bool) -> Self {
        Self {
            saved: value.clone(),
            attempted: value.clone(),
            value,
            blocked,
        }
    }

    /// Save the settings when they differ from the last save, and once
    /// per distinct value, so a failing save is reported once and not per
    /// frame. Whether they were saved.
    pub(crate) fn save(&mut self, data_dir: &DataDir, report: &Report) -> bool {
        if self.blocked || self.value == self.saved || self.value == self.attempted {
            return false;
        }
        self.attempted = self.value.clone();
        match self.value.save(data_dir) {
            Ok(()) => {
                self.saved = self.value.clone();
                true
            }
            Err(error) => {
                report.error(Path::root(), format!("Failed to save settings: {error}"));
                false
            }
        }
    }
}
