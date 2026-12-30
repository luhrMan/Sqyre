//! Backups from Settings → Data (`settings-preferences.md`, Backups):
//! making them, on a schedule or now, and putting one back.

use sqyre_domain::LogType;
use std::path::{Path as FilePath, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sqyre_persist::{BackupError, Backups, OpenedBackup, RestoreMode};
use sqyre_ports::{FileFilter, FilePickError, FilePickRequest, PickOutcome};
use sqyre_ui::{JobId, Path, Segment};

use crate::core::{Core, Report};
use crate::forms::Showing;
use crate::gate::Gate;
use crate::view::settings::DataToolsView;

/// How long after a failed scheduled backup the next is tried.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// What Settings → Data has under way.
#[derive(Default)]
pub(crate) struct BackupState {
    job: Option<BackupJob>,
    /// A checked archive, waiting for how to restore it.
    opened: Option<OpenedArchive>,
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

/// The folder the settings keep backups in.
fn backups_of(core: &Core) -> Backups {
    let folder = &core.settings.value.data.backup_dir;
    Backups::new(&core.library.data_dir, folder)
}

/// Keep backups in `folder`; blank is the data folder's own.
fn set_folder(core: &mut Core, folder: &str) {
    core.settings.value.data.backup_dir = folder.to_string();
    core.settings.save(&core.platform.jobs);
}

/// A button of the Data section about the data folder and its backups.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackupPress {
    Now,
    Restore,
    ChooseFolder,
    DefaultFolder,
    OpenDataFolder,
}

impl BackupPress {
    /// The button that is the control `field`.
    pub(crate) fn of(field: &str) -> Option<Self> {
        Some(match field {
            "backup-now" => Self::Now,
            "backup-restore" => Self::Restore,
            "backup-folder" => Self::ChooseFolder,
            "backup-folder-default" => Self::DefaultFolder,
            "data-folder-open" => Self::OpenDataFolder,
            _ => return None,
        })
    }
}

impl BackupState {
    /// Adopt what finished, and start the scheduled backup when it is
    /// due. Not during a run, which wants the disk for itself. Whether that
    /// opens the restore prompt, `showing` its page or not.
    pub(crate) fn poll(
        &mut self,
        core: &mut Core,
        gate: &Gate,
        showing: Showing,
        now: SystemTime,
    ) -> bool {
        let asks = self.finish_job(core, showing, now);
        let Some(due) = due_at(&core.settings.value.data) else {
            return asks;
        };
        let due = self.retry_at.map_or(due, |retry| retry.max(due));
        // A last backup in the future is a clock that was set back.
        let clock_was_set_back = core.settings.value.data.last_backup_unix > unix_secs(now);
        match due.duration_since(now) {
            Ok(wait) if !wait.is_zero() && !clock_was_set_back => {
                core.platform.jobs.wake_after(wait);
            }
            _ if !gate.running => self.back_up(core, now),
            _ => {}
        }
        asks
    }

    pub(crate) fn pressed(&mut self, core: &mut Core, gate: &Gate, press: BackupPress) {
        match press {
            BackupPress::Now => self.back_up(core, SystemTime::now()),
            BackupPress::Restore => self.pick_backup(core, gate),
            BackupPress::ChooseFolder => self.choose_folder(core),
            BackupPress::DefaultFolder => set_folder(core, ""),
            BackupPress::OpenDataFolder => {
                let folder = core.library.data_dir.path().to_path_buf();
                core.reveal(&folder, tools_scope());
            }
        }
    }

    /// Make a backup on a job, unless something is under way.
    fn back_up(&mut self, core: &Core, now: SystemTime) {
        if self.job.is_some() {
            return;
        }
        let backups = backups_of(core);
        let keep = core.settings.value.data.backup_max_keep;
        let keep = usize::try_from(keep).unwrap_or(1);
        let settings = core.settings.file();
        let make = move || -> Result<(), BackupError> {
            // The archive holds the settings as they are now.
            settings.write_now();
            backups.create(now)?;
            backups.prune(keep)
        };
        self.job = Some(BackupJob::Make(core.platform.jobs.spawn(make)));
    }

    /// Ask for an archive, then unpack and check it, on a job.
    fn pick_backup(&mut self, core: &Core, gate: &Gate) {
        if self.job.is_some() || gate.running {
            return;
        }
        let picker = core.platform.adapters.picker.clone();
        let backups = backups_of(core);
        let request = FilePickRequest {
            title: "Restore from backup".to_string(),
            start_dir: Some(backups.folder().to_path_buf()).filter(|folder| folder.is_dir()),
            filter: FileFilter::Zip,
        };
        let open = move || -> Result<Option<OpenedArchive>, OpenError> {
            match picker.pick_file(&request)? {
                PickOutcome::Cancelled => Ok(None),
                PickOutcome::Picked(archive) => {
                    let backup = backups.open(&archive)?;
                    Ok(Some(OpenedArchive { archive, backup }))
                }
            }
        };
        self.job = Some(BackupJob::Open(core.platform.jobs.spawn(open)));
    }

    fn choose_folder(&mut self, core: &Core) {
        if self.job.is_some() {
            return;
        }
        let picker = core.platform.adapters.picker.clone();
        let backups = backups_of(core);
        let request = FilePickRequest {
            title: "Choose backups folder".to_string(),
            start_dir: Some(backups.folder().to_path_buf()).filter(|folder| folder.is_dir()),
            filter: FileFilter::Zip,
        };
        let choose = move || picker.pick_folder(&request);
        self.job = Some(BackupJob::ChooseFolder(core.platform.jobs.spawn(choose)));
    }

    /// Whether what finished opens the restore prompt.
    fn finish_job(&mut self, core: &mut Core, showing: Showing, now: SystemTime) -> bool {
        let id = match &self.job {
            Some(BackupJob::Make(id) | BackupJob::Open(id) | BackupJob::ChooseFolder(id)) => *id,
            None => return false,
        };
        let jobs = core.platform.jobs.clone();
        if !jobs.is_done(id) {
            return false;
        }
        let mut asks = false;
        let problem = match self.job.take() {
            Some(BackupJob::Make(id)) => match jobs.drain::<Result<(), BackupError>>(id) {
                Some(Ok(())) => {
                    self.retry_at = None;
                    core.settings.value.data.last_backup_unix = unix_secs(now);
                    core.settings.save(&core.platform.jobs);
                    None
                }
                failed => {
                    self.retry_at = Some(now + RETRY);
                    Some(format!(
                        "Backup failed: {}",
                        why(failed.and_then(Result::err))
                    ))
                }
            },
            Some(BackupJob::Open(id)) => {
                match jobs.drain::<Result<Option<OpenedArchive>, OpenError>>(id) {
                    // Left the page while the dialog was open: dropped.
                    Some(Ok(Some(_))) if !showing.page => None,
                    Some(Ok(Some(opened))) => {
                        self.ask_restore(opened);
                        asks = true;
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
                        set_folder(core, &folder.to_string_lossy());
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
        let mut problems = core.report.problems.lock();
        problems.retain_not_at(&tools_scope());
        if let Some(problem) = problem {
            sqyre_ports::diag::note(LogType::Application.failed(), &problem);
            problems.error(tools_scope(), problem);
        }
        asks
    }

    /// Ask how to restore `opened`.
    pub(crate) fn ask_restore(&mut self, opened: OpenedArchive) {
        self.opened = Some(opened);
    }

    /// Close that question; nothing is restored.
    pub(crate) fn drop_opened(&mut self) {
        self.opened = None;
    }

    /// The archive that question is about, while it is open.
    pub(crate) fn opened(&self) -> Option<&FilePath> {
        self.opened.as_ref().map(|opened| opened.archive.as_path())
    }

    /// Put the backup that was asked about back. Whether it is; the library
    /// and settings are then read again.
    pub(crate) fn restore(&mut self, report: &Report, mode: RestoreMode) -> bool {
        let Some(opened) = self.opened.take() else {
            return false;
        };
        let restored = opened.backup.restore(mode);
        if let Err(error) = &restored {
            let problem = format!("Nothing was restored: {error}");
            sqyre_ports::diag::note(LogType::Application.failed(), &problem);
            report.error(tools_scope(), problem);
        }
        restored.is_ok()
    }

    /// The Data section's buttons and what they say.
    pub(crate) fn view(&self, core: &Core, gate: &Gate) -> DataToolsView {
        let data = &core.settings.value.data;
        DataToolsView {
            data_folder: core.library.data_dir.path().display().to_string(),
            backups_folder: backups_of(core).folder().display().to_string(),
            folder_chosen: !data.backup_dir.trim().is_empty(),
            last_backup: last_backup(data.last_backup_unix, unix_secs(SystemTime::now())),
            busy: self.job.as_ref().map(|job| match job {
                BackupJob::Make(_) => "Backing up…",
                BackupJob::Open(_) => "Opening a backup…",
                BackupJob::ChooseFolder(_) => "Choosing a folder…",
            }),
            running: gate.running,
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
