//! Backups from Settings → Data (`settings-preferences.md`, Backups):
//! making them, on a schedule or now, and putting one back.

use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqyre_persist::{BackupError, Backups, OpenedBackup, RestoreMode, Settings};
use sqyre_ports::{FileFilter, FilePickError, FilePickRequest, PickOutcome};
use sqyre_ui::{JobId, Path, Segment};

use crate::core::SettingsStore;
use crate::surfaces::Surface;
use crate::view::overlays::restore_path;
use crate::view::settings::DataToolsView;
use crate::view::PageKind;
use crate::SqyreApp;

/// How long after a failed scheduled backup the next is tried.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// What Settings → Data has under way.
#[derive(Default)]
pub(crate) struct BackupState {
    job: Option<BackupJob>,
    /// A checked archive, waiting for how to restore it.
    pub(crate) opened: Option<OpenedArchive>,
    /// No scheduled backup before this: the last one failed.
    retry_at: Option<SystemTime>,
}

/// One runs at a time.
enum BackupJob {
    Make(JobId),
    Open(JobId),
    ChooseFolder(JobId),
}

pub(crate) struct OpenedArchive {
    pub(crate) archive: PathBuf,
    pub(crate) backup: OpenedBackup,
}

#[derive(Debug, thiserror::Error)]
enum OpenError {
    #[error(transparent)]
    Pick(#[from] FilePickError),
    #[error(transparent)]
    Backup(#[from] BackupError),
}

/// When the next backup is due; `None` while they are off.
fn due_at(settings: &sqyre_persist::DataSettings) -> Option<SystemTime> {
    use sqyre_persist::settings::bounds::BACKUP_INTERVAL_HOURS;
    if !settings.backup_enabled {
        return None;
    }
    let hours = BACKUP_INTERVAL_HOURS.clamp(settings.backup_interval_hours);
    let last = u64::try_from(settings.last_backup_unix).unwrap_or(0);
    let last = UNIX_EPOCH + Duration::from_secs(last);
    Some(last + Duration::from_secs(hours as u64 * 3600))
}

fn tools_scope() -> Path {
    Path::named("page")
        .child(Segment::Named("basic"))
        .child(Segment::Field("backup"))
}

impl SqyreApp {
    fn backups(&self) -> Backups {
        Backups::new(
            &self.core.library.data_dir,
            &self.core.settings.value.data.backup_dir,
        )
    }

    /// Adopt what finished, and start the scheduled backup when it is
    /// due. Not during a run, which wants the disk for itself.
    pub(crate) fn poll_backups(&mut self, now: SystemTime) {
        self.finish_backup_job(now);
        let Some(due) = due_at(&self.core.settings.value.data) else {
            return;
        };
        let due = self.backup.retry_at.map_or(due, |retry| retry.max(due));
        // A last backup in the future is a clock that was set back.
        let clock_was_set_back = self.core.settings.value.data.last_backup_unix > unix_secs(now);
        match due.duration_since(now) {
            Ok(wait) if !wait.is_zero() && !clock_was_set_back => {
                self.core.platform.jobs.wake_after(wait);
            }
            _ if !self.run.is_running() => self.back_up(now),
            _ => {}
        }
    }

    pub(crate) fn reveal_data_folder(&mut self) {
        let folder = self.core.library.data_dir.path().to_path_buf();
        self.core.reveal(&folder, tools_scope());
    }

    /// Make a backup on a job, unless something is under way.
    pub(crate) fn back_up(&mut self, now: SystemTime) {
        if self.backup.job.is_some() {
            return;
        }
        let backups = self.backups();
        let keep = self.core.settings.value.data.backup_max_keep;
        let keep = usize::try_from(keep).unwrap_or(1);
        let job = self
            .core
            .platform
            .jobs
            .spawn(move || -> Result<(), BackupError> {
                backups.create(now)?;
                backups.prune(keep)
            });
        self.backup.job = Some(BackupJob::Make(job));
    }

    /// Ask for an archive, then unpack and check it, on a job.
    pub(crate) fn pick_backup(&mut self) {
        if self.backup.job.is_some() || self.run.is_running() {
            return;
        }
        let picker = self.core.platform.adapters.picker.clone();
        let backups = self.backups();
        let request = FilePickRequest {
            title: "Restore from backup".to_string(),
            start_dir: Some(backups.folder().to_path_buf()).filter(|folder| folder.is_dir()),
            filter: FileFilter::Zip,
        };
        let job =
            self.core
                .platform
                .jobs
                .spawn(move || -> Result<Option<OpenedArchive>, OpenError> {
                    match picker.pick_file(&request)? {
                        PickOutcome::Cancelled => Ok(None),
                        PickOutcome::Picked(archive) => {
                            let backup = backups.open(&archive)?;
                            Ok(Some(OpenedArchive { archive, backup }))
                        }
                    }
                });
        self.backup.job = Some(BackupJob::Open(job));
    }

    pub(crate) fn choose_backups_folder(&mut self) {
        if self.backup.job.is_some() {
            return;
        }
        let picker = self.core.platform.adapters.picker.clone();
        let request = FilePickRequest {
            title: "Choose backups folder".to_string(),
            start_dir: Some(self.backups().folder().to_path_buf()).filter(|folder| folder.is_dir()),
            filter: FileFilter::Zip,
        };
        let job = self
            .core
            .platform
            .jobs
            .spawn(move || picker.pick_folder(&request));
        self.backup.job = Some(BackupJob::ChooseFolder(job));
    }

    fn finish_backup_job(&mut self, now: SystemTime) {
        let id = match &self.backup.job {
            Some(BackupJob::Make(id) | BackupJob::Open(id) | BackupJob::ChooseFolder(id)) => *id,
            None => return,
        };
        let jobs = self.core.platform.jobs.clone();
        if !jobs.is_done(id) {
            return;
        }
        let problem = match self.backup.job.take() {
            Some(BackupJob::Make(id)) => match jobs.drain::<Result<(), BackupError>>(id) {
                Some(Ok(())) => {
                    self.backup.retry_at = None;
                    self.core.settings.value.data.last_backup_unix = unix_secs(now);
                    self.core
                        .settings
                        .save(&self.core.library.data_dir, &self.core.report);
                    None
                }
                failed => {
                    self.backup.retry_at = Some(now + RETRY);
                    Some(format!(
                        "Backup failed: {}",
                        why(failed.and_then(Result::err))
                    ))
                }
            },
            Some(BackupJob::Open(id)) => {
                match jobs.drain::<Result<Option<OpenedArchive>, OpenError>>(id) {
                    // Left the page while the dialog was open: dropped.
                    Some(Ok(Some(_))) if self.page != PageKind::Settings => None,
                    Some(Ok(Some(opened))) => {
                        self.ask_restore(opened);
                        None
                    }
                    Some(Ok(None)) => None,
                    failed => Some(format!(
                        "Could not open the backup: {}",
                        why(failed.and_then(Result::err))
                    )),
                }
            }
            Some(BackupJob::ChooseFolder(id)) => {
                match jobs.drain::<Result<PickOutcome, FilePickError>>(id) {
                    Some(Ok(PickOutcome::Picked(folder))) => {
                        self.set_backups_folder(&folder.to_string_lossy());
                        None
                    }
                    Some(Ok(PickOutcome::Cancelled)) => None,
                    failed => Some(format!(
                        "Could not choose a folder: {}",
                        why(failed.and_then(Result::err))
                    )),
                }
            }
            None => None,
        };
        let mut problems = self.core.report.problems.lock();
        problems.retain_not_at(&tools_scope());
        if let Some(problem) = problem {
            sqyre_ports::diag::note(&problem);
            problems.error(tools_scope(), problem);
        }
    }

    /// Ask how to restore `opened`.
    pub(crate) fn ask_restore(&mut self, opened: OpenedArchive) {
        self.opening(Surface::RestorePrompt, None);
        self.backup.opened = Some(opened);
    }

    /// Keep backups in `folder`; blank is the data folder's own.
    pub(crate) fn set_backups_folder(&mut self, folder: &str) {
        self.core.settings.value.data.backup_dir = folder.to_string();
        self.core
            .settings
            .save(&self.core.library.data_dir, &self.core.report);
    }

    /// The restore prompt's answer. The library and settings are then
    /// read again, as at startup.
    pub(crate) fn restore_backup(&mut self, mode: RestoreMode) {
        if self
            .gate()
            .refuses(&self.core.report, restore_path(), "restore a backup")
        {
            return;
        }
        let Some(opened) = self.backup.opened.take() else {
            return;
        };
        if let Err(error) = opened.backup.restore(mode) {
            let problem = format!("Nothing was restored: {error}");
            sqyre_ports::diag::note(&problem);
            self.core.report.error(tools_scope(), problem);
            return;
        }
        match Settings::load(&self.core.library.data_dir) {
            Ok(settings) => self.adopt_settings(SettingsStore::new(settings, false)),
            Err(error) => self
                .core
                .report
                .error(Path::root(), format!("Settings did not load: {error}")),
        }
        self.reload_library();
    }

    /// The Data section's buttons and what they say.
    pub(crate) fn data_tools(&self) -> DataToolsView {
        let data = &self.core.settings.value.data;
        DataToolsView {
            data_folder: self.core.library.data_dir.path().display().to_string(),
            backups_folder: self.backups().folder().display().to_string(),
            folder_chosen: !data.backup_dir.trim().is_empty(),
            last_backup: last_backup(data.last_backup_unix, unix_secs(SystemTime::now())),
            busy: self.backup.job.is_some(),
            running: self.run.is_running(),
        }
    }
}

pub(crate) fn unix_secs(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

pub(crate) fn why(error: Option<impl std::fmt::Display>) -> String {
    error.map_or_else(|| "it stopped unexpectedly".to_string(), |e| e.to_string())
}

/// How long ago the last backup was made, in words.
fn last_backup(last: i64, now: i64) -> String {
    if last <= 0 {
        return "No backup yet".to_string();
    }
    let minutes = (now - last).max(0) / 60;
    let (count, unit) = match minutes {
        0 => return "Last backup: just now".to_string(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("Last backup: {count} {unit}{plural} ago")
}

#[cfg(test)]
mod tests;
