//! [`LibraryHandle`]: the one door into the library.

use super::{ChangeReport, EntityOp, Library, RuntimeCatalog};
use crate::{db_path, PersistError, ProgramCatalog, Result};
use sqyre_domain::{HotkeyTagFilters, Macro};
use sqyre_ports::MonitorLayout;

/// The library as loaded: writable, or read-only because `db.yaml` did not
/// load. Only a [`Writer`] commits and saves, so a library that did not
/// load is never saved over. Reads go through [`std::ops::Deref`].
#[derive(Debug)]
pub enum LibraryHandle {
    Writable(Writer),
    /// `db.yaml` did not load; the library stands in for it and is never
    /// saved. Loading again replaces it.
    ReadOnly(Library, PersistError),
}

/// What a commit keeps in step besides the library: the reference holders
/// that live in settings.
pub struct LiveHolders<'a> {
    /// `RuntimePrefs::hotkey_tag_filters`.
    pub hotkey_tag_filters: &'a mut Vec<String>,
}

/// Where a [`Writer`] saves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saves {
    /// `db.yaml` in the data folder, as it is at each save (the folder can
    /// move).
    ToDataFolder,
    /// Nowhere: demos and tests.
    Never,
}

/// A library that loaded, and where it saves.
#[derive(Debug)]
pub struct Writer {
    library: Library,
    saves: Saves,
    /// The last save's failure, for display; cleared by a save that
    /// succeeds.
    save_error: Option<String>,
}

impl LibraryHandle {
    /// Load `db.yaml` from the data folder; read-only when it does not
    /// load.
    pub fn load_default() -> Self {
        match Library::load(db_path()) {
            Ok(library) => Self::writable(library, Saves::ToDataFolder),
            Err(e) => Self::ReadOnly(Library::default(), e),
        }
    }

    /// A writable handle on `library`.
    pub fn writable(library: Library, saves: Saves) -> Self {
        Self::Writable(Writer {
            library,
            saves,
            save_error: None,
        })
    }

    /// The writer; [`PersistError::NotLoaded`] for a library that did not
    /// load.
    pub fn writer(&mut self) -> Result<&mut Writer> {
        match self {
            Self::Writable(w) => Ok(w),
            Self::ReadOnly(..) => Err(PersistError::NotLoaded),
        }
    }

    /// Why `db.yaml` did not load.
    pub fn load_error(&self) -> Option<&PersistError> {
        match self {
            Self::Writable(_) => None,
            Self::ReadOnly(_, e) => Some(e),
        }
    }

    /// The last save's failure, for display.
    pub fn save_error(&self) -> Option<&str> {
        match self {
            Self::Writable(w) => w.save_error.as_deref(),
            Self::ReadOnly(..) => None,
        }
    }

    fn library_mut(&mut self) -> &mut Library {
        match self {
            Self::Writable(w) => &mut w.library,
            Self::ReadOnly(library, _) => library,
        }
    }

    /// The reports of the commits since the last call, oldest first, for
    /// the views that follow changes.
    pub fn take_reports(&mut self) -> Vec<ChangeReport> {
        self.library_mut().take_reports()
    }

    /// The library's runtime edits; never saved by themselves.
    pub fn runtime(&mut self) -> RuntimeCatalog<'_> {
        self.library_mut().runtime()
    }

    /// The macros, to edit in place (until every edit commits).
    pub fn macros_mut(&mut self) -> &mut [Macro] {
        self.library_mut().macros_mut()
    }

    /// [`Self::macros_mut`] with the catalog to read beside them.
    pub fn macros_mut_and_catalog(&mut self) -> (&mut [Macro], &ProgramCatalog) {
        self.library_mut().macros_mut_and_catalog()
    }

    /// Seed the General program from the live monitor layout; a writable
    /// library saves when it changed. `true` when General changed.
    pub fn prepare(&mut self, layout: &dyn MonitorLayout) -> Result<bool> {
        if !self.runtime().seed_general(layout)? {
            return Ok(false);
        }
        if let Ok(w) = self.writer() {
            w.save()?;
        }
        Ok(true)
    }
}

impl std::ops::Deref for LibraryHandle {
    type Target = Library;

    fn deref(&self) -> &Library {
        match self {
            Self::Writable(w) => &w.library,
            Self::ReadOnly(library, _) => library,
        }
    }
}

impl Writer {
    /// Apply `ops` through [`Library::commit`] and save. `live` follows the
    /// renames and deletes; [`ChangeReport::live_changed`] says whether it
    /// changed, so its owner saves it. A save failure is kept until a save
    /// succeeds.
    pub fn commit(&mut self, ops: &[EntityOp], live: LiveHolders<'_>) -> Result<ChangeReport> {
        let before = live.hotkey_tag_filters.clone();
        let saves = self.saves;
        let mut save_failed = None;
        let committed = self.library.commit(
            ops,
            &mut [&mut HotkeyTagFilters(live.hotkey_tag_filters)],
            |lib| {
                let saved = save(lib, saves);
                save_failed = saved.as_ref().err().map(ToString::to_string);
                saved
            },
        );
        // A refused op never reached the save, so it leaves the last
        // failure as it was.
        if committed.is_ok() || save_failed.is_some() {
            self.save_error = save_failed;
        }
        let mut report = committed?;
        report.live_changed = *live.hotkey_tag_filters != before;
        if let Some(recorded) = self.library.reports.last_mut() {
            recorded.live_changed = report.live_changed;
        }
        Ok(report)
    }

    /// Save to `saves` from now on.
    pub fn set_saves(&mut self, saves: Saves) {
        self.saves = saves;
    }

    /// Write the library to `db.yaml`, keeping a failure until a save
    /// succeeds.
    pub fn save(&mut self) -> Result<()> {
        let saved = save(&self.library, self.saves);
        self.save_error = saved.as_ref().err().map(ToString::to_string);
        saved
    }
}

fn save(library: &Library, saves: Saves) -> Result<()> {
    match saves {
        Saves::ToDataFolder => library.save_to(db_path()),
        Saves::Never => Ok(()),
    }
}
