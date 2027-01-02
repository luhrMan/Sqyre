//! [`LibraryHandle`]: the one door into the library.
//!
//! The library loads writable or read-only. Only a [`Writer`] changes it,
//! and only by committing a [`Checked`] preview: the preview borrows the
//! writer, so a second preview while one is held, or a commit of a stale
//! one, does not compile. A commit saves `db.yaml` before it takes effect:
//! when the save fails, nothing changes.

use crate::db::{self, Written};
use crate::error::PersistError;
use crate::files::{self, FileStep, TrashDir};
use crate::fs::atomic_write;
use crate::history::{History, Step, UndoState};
use crate::op::{ChangeReport, CommitError, Op, Preview};
use crate::{DataDir, Library};
use sqyre_domain::{apply_tag_change, RefEdit, TagName};
use std::sync::Arc;
use thiserror::Error;

/// The library as loaded: writable, or read-only because `db.yaml` did not
/// load. A read-only library has no [`Writer`], so it is never saved over.
#[derive(Debug)]
pub enum LibraryHandle {
    Writable(Writer),
    /// `db.yaml` did not load: an empty library stands in for it, never
    /// saved. Loading again replaces it.
    ReadOnly {
        library: Library,
        error: PersistError,
    },
}

impl LibraryHandle {
    /// Load `db.yaml` from `data`, saving back there; read-only when it does
    /// not load.
    pub fn load(data: &DataDir) -> Self {
        match Library::load(data).and_then(|mut library| {
            library.scan_variants(data)?;
            library.read_paths(data);
            Ok(library)
        }) {
            Ok(library) => Self::Writable(Writer::new(library, Saves::To(data.clone()))),
            Err(error) => Self::ReadOnly {
                library: Library::default(),
                error,
            },
        }
    }

    /// A writable handle on `library`, saving to `saves`.
    pub fn writable(library: Library, saves: Saves) -> Self {
        Self::Writable(Writer::new(library, saves))
    }

    /// The library, to read.
    pub fn library(&self) -> &Library {
        match self {
            Self::Writable(writer) => &writer.library,
            Self::ReadOnly { library, .. } => library,
        }
    }

    /// The writer; `None` for a library that did not load.
    pub fn writer(&mut self) -> Option<&mut Writer> {
        match self {
            Self::Writable(writer) => Some(writer),
            Self::ReadOnly { .. } => None,
        }
    }

    /// Why `db.yaml` did not load.
    pub fn load_error(&self) -> Option<&PersistError> {
        match self {
            Self::Writable(_) => None,
            Self::ReadOnly { error, .. } => Some(error),
        }
    }
}

/// Why seeding the Temporary program failed.
#[derive(Debug, Error)]
pub enum SeedTemporaryError {
    #[error(transparent)]
    Preview(Box<CommitError>),
    #[error(transparent)]
    Save(#[from] SaveError),
}

impl From<CommitError> for SeedTemporaryError {
    fn from(error: CommitError) -> Self {
        Self::Preview(Box::new(error))
    }
}

/// Why seeding the Quick Access Hub failed.
#[derive(Debug, Error)]
pub enum SeedHubError {
    #[error(transparent)]
    Preview(Box<CommitError>),
    #[error(transparent)]
    Save(#[from] SaveError),
}

impl From<CommitError> for SeedHubError {
    fn from(error: CommitError) -> Self {
        Self::Preview(Box::new(error))
    }
}

/// Where a [`Writer`] saves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Saves {
    /// `db.yaml` in this data folder.
    To(DataDir),
    /// Nowhere: demos and tests.
    Never,
}

/// What follows a commit besides the library: the references that live in
/// settings.
#[derive(Debug)]
pub struct LiveHolders<'a> {
    /// The hotkey tag filters.
    pub hotkey_tag_filters: &'a mut Vec<TagName>,
}

/// A save of `db.yaml` that failed. Kept by the [`Writer`] to show until a
/// save succeeds, so it is shared.
#[derive(Debug, Clone, Error)]
#[error("the library was not saved: {0}")]
pub struct SaveError(#[source] Arc<PersistError>);

impl SaveError {
    /// Why the save failed.
    pub fn cause(&self) -> &PersistError {
        &self.0
    }
}

/// A library that loaded, where it saves, and its undo history.
#[derive(Debug)]
pub struct Writer {
    library: Library,
    saves: Saves,
    save_error: Option<SaveError>,
    history: History,
    written: Written,
}

impl Writer {
    fn new(library: Library, saves: Saves) -> Self {
        Self {
            library,
            saves,
            save_error: None,
            history: History::default(),
            written: Written::default(),
        }
    }

    /// The library, to read.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// What `ops` would do, the references in `live` included, applied in
    /// order to a copy; nothing changes until [`Checked::commit`].
    pub fn preview(
        &mut self,
        ops: Vec<Op>,
        live: &LiveHolders<'_>,
    ) -> Result<Checked<'_>, CommitError> {
        let Preview {
            library,
            mut report,
            files,
            described,
        } = self.library.preview(&ops)?;
        let mut filters = live.hotkey_tag_filters.clone();
        report
            .edits
            .extend(follow_live(&mut filters, &report.changes));
        Ok(Checked {
            writer: self,
            library,
            report,
            files,
            described,
        })
    }

    /// The last save's failure, until a save succeeds.
    pub fn save_error(&self) -> Option<&SaveError> {
        self.save_error.as_ref()
    }

    /// Ensure the Temporary program (recording's reserved program)
    /// exists, committed like any other change when absent.
    /// Returns whether it was created.
    pub fn ensure_temporary_program(
        &mut self,
        live: LiveHolders<'_>,
    ) -> Result<bool, SeedTemporaryError> {
        let key = sqyre_domain::NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
        if self.library.programs().id(&key).is_some() {
            return Ok(false);
        }
        let checked = self.preview(vec![Op::seed_temporary_program()], &live)?;
        checked.commit(live)?;
        Ok(true)
    }

    /// Ensure the Quick Access Hub button exists in General with its
    /// locked face (created with General; repaired when present),
    /// committed like any other change. Returns whether the library
    /// changed (created, or a repair changed something).
    pub fn ensure_quick_access_hub(&mut self, live: LiveHolders<'_>) -> Result<bool, SeedHubError> {
        let key = sqyre_domain::NameKey::of(sqyre_domain::QUICK_ACCESS_HUB_NAME);
        let Some(general) = self
            .library
            .program(&sqyre_domain::NameKey::of(sqyre_domain::GENERAL_PROGRAM))
        else {
            return Ok(false);
        };
        let changed = general
            .overlay_buttons
            .get(&key)
            .is_none_or(|btn| crate::settings::repair_quick_access_hub(&mut btn.clone()));
        if !changed {
            return Ok(false);
        }
        let checked = self.preview(vec![Op::seed_quick_access_hub()], &live)?;
        checked.commit(live)?;
        Ok(true)
    }

    /// What there is to undo and to redo.
    pub fn undo_state(&self) -> UndoState {
        self.history.state()
    }

    /// The library as [`Self::undo`] would leave it.
    pub fn after_undo(&self) -> Option<Library> {
        self.history.next_undo().map(|step| self.after(step))
    }

    /// The library as [`Self::redo`] would leave it.
    pub fn after_redo(&self) -> Option<Library> {
        self.history.next_redo().map(|step| self.after(step))
    }

    fn after(&self, step: &Step) -> Library {
        let mut library = self.library.clone();
        step.apply(&mut library, &mut Vec::new());
        library
    }

    /// Undo the last commit (or redo), saving like a commit: when the save
    /// fails, nothing changes and the step stays. Nothing to undo is no
    /// change.
    pub fn undo(&mut self, live: LiveHolders<'_>) -> Result<(), SaveError> {
        let Some(step) = self.history.take_undo() else {
            return Ok(());
        };
        match self.take_step(&step, live) {
            Ok(redo) => {
                self.history.undone(redo);
                Ok(())
            }
            Err(e) => {
                self.history.put_back_undo(step);
                Err(e)
            }
        }
    }

    /// Redo the last undo, saving like a commit.
    pub fn redo(&mut self, live: LiveHolders<'_>) -> Result<(), SaveError> {
        let Some(step) = self.history.take_redo() else {
            return Ok(());
        };
        match self.take_step(&step, live) {
            Ok(undo) => {
                self.history.redone(undo);
                Ok(())
            }
            Err(e) => {
                self.history.put_back_redo(step);
                Err(e)
            }
        }
    }

    /// Applies `step` and saves; returns the step that reverses it. The
    /// step's file moves are carried out first: when the save fails, they
    /// are undone too.
    fn take_step(&mut self, step: &Step, live: LiveHolders<'_>) -> Result<Step, SaveError> {
        let inverse = step.inverse_in(&self.library, live.hotkey_tag_filters);
        let mut library = self.library.clone();
        let mut filters = live.hotkey_tag_filters.clone();
        step.apply(&mut library, &mut filters);
        let moved = match &self.saves {
            Saves::To(_) => match files::apply_moves(&step.moved) {
                Ok(()) => true,
                Err(e) => return Err(self.file_error(e)),
            },
            Saves::Never => false,
        };
        match self.save(&library) {
            Ok(()) => {
                self.library = library;
                *live.hotkey_tag_filters = filters;
                Ok(inverse)
            }
            Err(e) => {
                if moved {
                    let _ = files::reverse_moves(&step.moved);
                }
                Err(e)
            }
        }
    }

    /// A file step's failure, kept like a save's so the writer reports it
    /// until a commit succeeds.
    fn file_error(&mut self, error: files::FileError) -> SaveError {
        let saved = SaveError(Arc::new(PersistError::File(error)));
        self.save_error = Some(saved.clone());
        saved
    }

    /// Write `library` where the writer saves, keeping a failure until a
    /// save succeeds.
    fn save(&mut self, library: &Library) -> Result<(), SaveError> {
        let saved = match &self.saves {
            Saves::To(data) => save_to(library, &mut self.written, data),
            Saves::Never => Ok(()),
        }
        .map_err(|e| SaveError(Arc::new(e)));
        self.save_error = saved.as_ref().err().cloned();
        saved
    }
}

/// `library` written as `data`'s `db.yaml`, whole or not at all.
fn save_to(library: &Library, written: &mut Written, data: &DataDir) -> crate::Result<()> {
    data.create()?;
    let text = db::to_yaml(library, written)?;
    atomic_write(&data.db_file(), text.as_bytes())
}

/// Every change followed through the hotkey tag filters; one edit per tag.
fn follow_live(filters: &mut Vec<TagName>, changes: &[sqyre_domain::EntityChange]) -> Vec<RefEdit> {
    changes
        .iter()
        .flat_map(|change| apply_tag_change(filters, change))
        .map(|(site, cleared)| RefEdit {
            holder: "hotkey tag filters".into(),
            site,
            cleared,
        })
        .collect()
}

/// A preview of ops, holding its writer until it is committed or dropped.
#[must_use = "a preview changes nothing until it is committed"]
#[derive(Debug)]
pub struct Checked<'w> {
    writer: &'w mut Writer,
    library: Library,
    report: ChangeReport,
    files: Vec<FileStep>,
    described: String,
}

impl Checked<'_> {
    /// What the ops do, every reference they change included.
    pub fn report(&self) -> &ChangeReport {
        &self.report
    }

    /// The library after the ops.
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Carry out the file steps, save the library after the ops and make it
    /// the writer's, following the renames and deletes through `live`; one
    /// undo step. All or nothing: when a file step or the save fails, every
    /// file move is undone and nothing changes.
    pub fn commit(self, live: LiveHolders<'_>) -> Result<ChangeReport, SaveError> {
        let Checked {
            writer,
            library,
            report,
            files,
            described,
        } = self;
        let moved = match &writer.saves {
            Saves::To(data) => {
                let trash = TrashDir::for_commit(data);
                match crate::files::carry_out(data, &trash, &files) {
                    Ok(moved) => moved,
                    Err(e) => return Err(writer.file_error(e)),
                }
            }
            Saves::Never => Vec::new(),
        };
        if let Err(e) = writer.save(&library) {
            let _ = crate::files::reverse_moves(&moved);
            return Err(e);
        }
        let mut filters = live.hotkey_tag_filters.clone();
        follow_live(&mut filters, &report.changes);
        let mut step = Step::between(
            &writer.library,
            &library,
            live.hotkey_tag_filters,
            &filters,
            &described,
        );
        step.moved = crate::files::reversed_moves(&moved);
        writer.history.committed(step);
        writer.library = library;
        *live.hotkey_tag_filters = filters;
        Ok(report)
    }
}

#[cfg(test)]
mod tests;
