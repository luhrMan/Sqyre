//! Backups: zip archives of the data folder, and putting one back.
//!
//! Restoring is two halves. [`Backups::open`] unpacks an archive beside the
//! live data and checks it, touching nothing (slow: run it on a job).
//! [`OpenedBackup::restore`] then only moves files, all or none, and what it
//! replaces waits in the trash like any deleted file.

#[cfg(test)]
mod tests;

use crate::dirs::{LOGS_FOLDER, PARTS_FOLDER};
use crate::error::at;
use crate::files::{self, confined_join, FileError, Moved, TrashDir, TRASH_FOLDER};
use crate::{DataDir, EncodeError, Library, PersistError, Settings, SettingsError, DB_FILE};
use sqyre_domain::{Entities, Kind, NameKey, Program};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use thiserror::Error;
use zip::read::ZipReadOptions;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// The backups folder in the data folder, unless the user chose another.
const BACKUPS_FOLDER: &str = "backups";
const NAME_PREFIX: &str = "sqyre-backup-";
const NAME_SUFFIX: &str = ".zip";

/// The most files one archive may hold, and the most they may unpack to:
/// an archive from elsewhere must not fill the disk.
const MAX_FILES: usize = 10_000;
const MAX_UNPACKED_BYTES: u64 = 512 * 1024 * 1024;

/// Why a backup could not be made or put back.
#[derive(Debug, Error)]
pub enum BackupError {
    #[error(transparent)]
    Persist(Box<PersistError>),
    #[error(transparent)]
    File(Box<FileError>),
    #[error("the archive could not be read or written: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("a backup holds at most {MAX_FILES} files")]
    TooManyFiles,
    #[error("a backup holds at most {} MB", MAX_UNPACKED_BYTES / (1024 * 1024))]
    TooLarge,
    #[error("the archive is not a Sqyre backup: it holds no {DB_FILE}")]
    NotABackup,
    #[error("the archive's settings do not load: {0}")]
    Settings(#[from] SettingsError),
    #[error("the library to merge into does not load: {0}")]
    LiveLibrary(#[source] Box<PersistError>),
}

impl From<PersistError> for BackupError {
    fn from(error: PersistError) -> Self {
        Self::Persist(Box::new(error))
    }
}

impl From<FileError> for BackupError {
    fn from(error: FileError) -> Self {
        Self::File(Box::new(error))
    }
}

impl From<EncodeError> for BackupError {
    fn from(error: EncodeError) -> Self {
        PersistError::from(error).into()
    }
}

type Result<T> = std::result::Result<T, BackupError>;

/// What a restore does with what is there now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestoreMode {
    /// The archive replaces everything.
    Overwrite,
    /// The archive wins where both have something; the rest stays.
    Merge,
}

/// One data folder's backups, and the folder they are kept in.
#[derive(Debug, Clone)]
pub struct Backups {
    data: DataDir,
    folder: PathBuf,
}

impl Backups {
    /// The backups of `data` in `chosen`, or in the data folder when that
    /// is blank.
    pub fn new(data: &DataDir, chosen: &str) -> Self {
        let folder = match chosen.trim() {
            "" => data.path().join(BACKUPS_FOLDER),
            chosen => PathBuf::from(chosen),
        };
        Self {
            data: data.clone(),
            folder,
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Whether the entry `name` of the data folder is not part of a
    /// backup, and so stays through a restore: backups themselves
    /// (wherever in it the user keeps them), deleted files, logs, and the
    /// optional parts, which can be downloaded again.
    fn stays(&self, name: &Path) -> bool {
        [BACKUPS_FOLDER, TRASH_FOLDER, LOGS_FOLDER, PARTS_FOLDER]
            .iter()
            .any(|kept| name == Path::new(kept))
            || self.folder.starts_with(self.data.path().join(name))
    }

    /// Archive the data folder as of `now`, returning the new file. It
    /// appears under its name only once whole.
    pub fn create(&self, now: SystemTime) -> Result<PathBuf> {
        let files = files_under(self.data.path(), &|name| self.stays(name))?;
        fs::create_dir_all(&self.folder).map_err(at(&self.folder))?;
        let name = format!("{NAME_PREFIX}{}{NAME_SUFFIX}", timestamp(now));
        let path = self.folder.join(&name);
        let partial = self.folder.join(format!("{name}.tmp"));
        let written = self
            .write_archive(&partial, &files)
            .and_then(|()| Ok(fs::rename(&partial, &path).map_err(at(&path))?));
        if let Err(error) = written {
            // The backup already failed; a partial file is only clutter.
            let _ = fs::remove_file(&partial);
            return Err(error);
        }
        Ok(path)
    }

    fn write_archive(&self, path: &Path, files: &[PathBuf]) -> Result<()> {
        let mut zip = ZipWriter::new(File::create(path).map_err(at(path))?);
        for file in files {
            // A PNG is compressed already.
            let method = if file.extension().is_some_and(|ext| ext == "png") {
                CompressionMethod::Stored
            } else {
                CompressionMethod::Deflated
            };
            let parts: Vec<_> = file.iter().map(|part| part.to_string_lossy()).collect();
            zip.start_file(
                parts.join("/"),
                SimpleFileOptions::default().compression_method(method),
            )?;
            let source = self.data.path().join(file);
            let mut reader = File::open(&source).map_err(at(&source))?;
            io::copy(&mut reader, &mut zip).map_err(at(&source))?;
        }
        let file = zip.finish()?;
        file.sync_all().map_err(at(path))?;
        Ok(())
    }

    /// Every backup in the folder, newest first.
    pub fn list(&self) -> Result<Vec<PathBuf>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(at(&self.folder)(e).into()),
        };
        let mut names = Vec::new();
        for entry in entries {
            let entry = entry.map_err(at(&self.folder))?;
            if let Ok(name) = entry.file_name().into_string() {
                if name.starts_with(NAME_PREFIX) && name.ends_with(NAME_SUFFIX) {
                    names.push(name);
                }
            }
        }
        // The timestamp in the name sorts by age.
        names.sort_unstable_by(|a, b| b.cmp(a));
        Ok(names.iter().map(|name| self.folder.join(name)).collect())
    }

    /// Delete the oldest backups past the newest `keep`.
    pub fn prune(&self, keep: usize) -> Result<()> {
        for path in self.list()?.into_iter().skip(keep.max(1)) {
            fs::remove_file(&path).map_err(at(&path))?;
        }
        Ok(())
    }

    /// Unpack `archive` and check that its library and settings load.
    /// Nothing live changes.
    pub fn open(&self, archive: &Path) -> Result<OpenedBackup> {
        let trash = TrashDir::for_commit(&self.data);
        // In the trash, so one left behind by a crash is pruned with it.
        let unpacked = DataDir::at(trash.ensure()?.join("unpacked"));
        let opened = OpenedBackup {
            backups: self.clone(),
            trash,
            unpacked,
        };
        unpack(archive, opened.unpacked.path())?;
        if !opened.unpacked.db_file().is_file() {
            return Err(BackupError::NotABackup);
        }
        Library::load(&opened.unpacked)?;
        Settings::load(&opened.unpacked)?;
        Ok(opened)
    }
}

/// An archive unpacked and checked, ready to be put back. Dropping it
/// without restoring leaves everything as it was.
#[derive(Debug)]
pub struct OpenedBackup {
    backups: Backups,
    trash: TrashDir,
    unpacked: DataDir,
}

impl OpenedBackup {
    /// Put the archive's files in place of the live ones. When a file
    /// cannot be moved, those already moved go back.
    pub fn restore(self, mode: RestoreMode) -> Result<()> {
        let data = &self.backups.data;
        self.keep_this_machines_settings()?;
        if mode == RestoreMode::Merge {
            let mut live =
                Library::load(data).map_err(|error| BackupError::LiveLibrary(Box::new(error)))?;
            merge(&mut live, &Library::load(&self.unpacked)?);
            let text = live.to_yaml()?;
            crate::fs::atomic_write(&self.unpacked.db_file(), text.as_bytes())?;
        }
        let stays = |name: &Path| self.backups.stays(name);
        let incoming = files_under(self.unpacked.path(), &stays)?;
        // Where each incoming file lands, and the live files that make
        // way: every one, or in a merge those landed on.
        let places: Vec<PathBuf> = match mode {
            RestoreMode::Overwrite => incoming.clone(),
            RestoreMode::Merge => incoming
                .iter()
                .map(|file| spelled_as_live(data.path(), file))
                .collect(),
        };
        let replaced: Vec<PathBuf> = match mode {
            RestoreMode::Overwrite => files_under(data.path(), &stays)?,
            RestoreMode::Merge => places
                .iter()
                .filter(|place| data.path().join(place).exists())
                .cloned()
                .collect(),
        };
        let old = self.trash.ensure()?.join("replaced");
        let mut moves = Vec::new();
        for file in &replaced {
            moves.push(Moved {
                from: data.path().join(file),
                to: confined_join(&old, file)?,
            });
        }
        for (file, place) in incoming.iter().zip(&places) {
            moves.push(Moved {
                from: self.unpacked.path().join(file),
                to: confined_join(data.path(), place)?,
            });
        }
        Ok(files::apply_moves(&moves)?)
    }

    /// The backups folder and when the last backup was made are this
    /// machine's: an archive brings neither.
    fn keep_this_machines_settings(&self) -> Result<()> {
        if !self.unpacked.settings_file().is_file() {
            return Ok(());
        }
        let live = Settings::load(&self.backups.data)
            .map(|settings| settings.data)
            .unwrap_or_default();
        let mut settings = Settings::load(&self.unpacked)?;
        settings.data.backup_dir = live.backup_dir;
        settings.data.last_backup_unix = live.last_backup_unix;
        Ok(settings.save(&self.unpacked)?)
    }
}

impl Drop for OpenedBackup {
    fn drop(&mut self) {
        // Empty after a restore. What cannot be removed now is pruned
        // with the trash.
        let _ = fs::remove_dir_all(self.unpacked.path());
        let _ = fs::remove_dir(self.trash.path());
    }
}

/// Every file under `root`, relative to it, but for the top-level entries
/// `skip` names. Links are not followed.
fn files_under(root: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    let mut bytes = 0;
    let mut folders = vec![PathBuf::new()];
    while let Some(folder) = folders.pop() {
        let path = root.join(&folder);
        for entry in fs::read_dir(&path).map_err(at(&path))? {
            let entry = entry.map_err(at(&path))?;
            let relative = folder.join(entry.file_name());
            if folder.as_os_str().is_empty() && skip(&relative) {
                continue;
            }
            let meta = entry.metadata().map_err(at(entry.path()))?;
            if meta.is_dir() {
                folders.push(relative);
            } else if meta.is_file() {
                files.push(relative);
                bytes += meta.len();
            }
            check_size(files.len(), bytes)?;
        }
    }
    files.sort_unstable();
    Ok(files)
}

fn check_size(files: usize, bytes: u64) -> Result<()> {
    if files > MAX_FILES {
        return Err(BackupError::TooManyFiles);
    }
    if bytes > MAX_UNPACKED_BYTES {
        return Err(BackupError::TooLarge);
    }
    Ok(())
}

fn unpack(archive: &Path, into: &Path) -> Result<()> {
    let file = File::open(archive).map_err(at(archive))?;
    let mut zip = ZipArchive::new(file)?;
    let mut bytes = 0;
    check_size(zip.len(), bytes)?;
    fs::create_dir_all(into).map_err(at(into))?;
    for index in 0..zip.len() {
        let options = ZipReadOptions::new().enforce_header_consistency(true);
        let entry = zip.by_index_with_options(index, options)?;
        let name = entry.name()?.into_owned();
        let path = confined_join(into, Path::new(&name))?;
        if name.ends_with('/') {
            fs::create_dir_all(&path).map_err(at(&path))?;
            continue;
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(at(parent))?;
        }
        let mut out = File::create(&path).map_err(at(&path))?;
        // Counted as written: an entry's own size is only its claim.
        let room = MAX_UNPACKED_BYTES - bytes;
        bytes += io::copy(&mut entry.take(room + 1), &mut out).map_err(at(&path))?;
        check_size(index, bytes)?;
    }
    Ok(())
}

/// `file`, each part spelled as the live folder spells it: `farm/a.png`
/// lands on `Farm/A.png`, as the two are one name to the library.
fn spelled_as_live(root: &Path, file: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in file {
        let folder = root.join(&out);
        let live = if folder.join(part).exists() {
            None
        } else {
            let key = NameKey::of(&part.to_string_lossy());
            fs::read_dir(&folder)
                .into_iter()
                .flatten()
                .flatten()
                .map(|entry| entry.file_name())
                .find(|name| NameKey::of(&name.to_string_lossy()) == key)
        };
        out.push(live.unwrap_or_else(|| part.to_owned()));
    }
    out
}

/// Everything in `other` into `live`. On a name both have, `other`'s wins;
/// two programs of one name merge entity by entity.
fn merge(live: &mut Library, other: &Library) {
    live.broken_macros
        .retain(|entry| !other.macros.contains(entry.name().key()));
    live.broken_programs
        .retain(|entry| !other.programs.contains(entry.name().key()));
    take_all(&mut live.macros, &other.macros);
    for (name, program) in other.programs.iter() {
        match live.programs.get_mut(name.key()) {
            Some(mine) => merge_program(mine, program),
            None => {
                live.programs.insert(name.clone(), program.clone());
            }
        }
    }
    // An entry of the archive that does not load comes along as written,
    // unless something here has its name.
    for entry in &other.broken_macros {
        if live.macro_holding(entry.name().key()).is_none() {
            live.broken_macros.push(entry.clone());
        }
    }
    for entry in &other.broken_programs {
        if live.program_holding(entry.name().key()).is_none() {
            live.broken_programs.push(entry.clone());
        }
    }
}

fn merge_program(mine: &mut Program, other: &Program) {
    mine.meta = other.meta.clone();
    take_all(&mut mine.items, &other.items);
    take_all(&mut mine.mouse_paths, &other.mouse_paths);
    take_all(&mut mine.masks, &other.masks);
    take_all(&mut mine.atlases, &other.atlases);
    take_all(&mut mine.overlay_buttons, &other.overlay_buttons);
    for (resolution, coordinates) in &other.coordinates {
        let mine = mine.coordinates.entry(*resolution).or_default();
        take_all(&mut mine.points, &coordinates.points);
        take_all(&mut mine.search_areas, &coordinates.search_areas);
    }
}

fn take_all<K: Kind, T: Clone>(mine: &mut Entities<K, T>, other: &Entities<K, T>) {
    for (name, value) in other.iter() {
        mine.insert(name.clone(), value.clone());
    }
}

/// `YYYYMMDD-HHMMSS` in UTC.
pub(crate) fn timestamp(time: SystemTime) -> String {
    let secs = time
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    let (days, time) = (secs / 86_400, secs % 86_400);
    // The civil date from a day count (Howard Hinnant's algorithm), for
    // days on or after 1970.
    let z = days + 719_468;
    let era = z / 146_097;
    let day_of_era = z % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        time / 3600,
        time % 3600 / 60,
        time % 60
    )
}
