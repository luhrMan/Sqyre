//! Updates (`settings-preferences.md`, Updates): looking for a newer
//! release, installing it, and starting it in this one's place.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use sqyre_ports::{BackendCause, Release};
use sqyre_ui::JobId;

use crate::backups::{unix_secs, why};
use crate::changelog;
use crate::view::settings::{SettingsSection, UpdateView};
use crate::view::PageKind;
use crate::SqyreApp;

/// How long after a failed check the next is made.
const RETRY: Duration = Duration::from_secs(60 * 60);

/// What `main` starts once the app has ended, when that is a restart.
pub type AfterQuit = Arc<Mutex<Option<PathBuf>>>;

#[derive(Default)]
pub(crate) struct UpdateState {
    step: Step,
    /// A check ended since Sqyre started.
    checked: bool,
    /// No automatic check before this: the last one failed.
    retry_at: Option<SystemTime>,
    /// The user closed the notice.
    dismissed: bool,
    pub(crate) after_quit: AfterQuit,
}

#[derive(Default)]
enum Step {
    #[default]
    Idle,
    Checking(JobId),
    UpToDate,
    Found(Arc<dyn Release>),
    Installing(Arc<dyn Release>, JobId),
    Installed {
        release: Arc<dyn Release>,
        start: PathBuf,
    },
    Failed(String),
}

type Checked = Result<Option<Arc<dyn Release>>, BackendCause>;
type Installed = Result<PathBuf, BackendCause>;

/// What the status line offers.
pub enum UpdateNotice {
    Available(String),
    Installed(String),
}

impl SqyreApp {
    /// Adopt what finished, and look for an update when it is time.
    pub(crate) fn poll_updates(&mut self, now: SystemTime) {
        self.finish_update_job(now);
        let settings = &self.core.settings.value.data;
        let looking = matches!(
            self.update.step,
            Step::Idle | Step::UpToDate | Step::Failed(_)
        );
        if !settings.auto_update_check || !looking || self.updates_unavailable().is_some() {
            return;
        }
        let hours = sqyre_persist::settings::bounds::UPDATE_CHECK_INTERVAL_HOURS
            .clamp(settings.update_check_interval_hours);
        if hours == 0 && self.update.checked && self.update.retry_at.is_none() {
            return;
        }
        let last = settings.last_update_check_unix;
        // Zero hours is every launch; a last check in the future is a
        // clock that was set back.
        let due = if hours == 0 || last > unix_secs(now) {
            now
        } else {
            let last = Duration::from_secs(u64::try_from(last).unwrap_or(0));
            UNIX_EPOCH + last + Duration::from_secs(hours as u64 * 3600)
        };
        let due = self.update.retry_at.map_or(due, |retry| retry.max(due));
        match due.duration_since(now) {
            Ok(wait) if !wait.is_zero() => self.core.platform.jobs.wake_after(wait),
            _ => self.check_for_updates(),
        }
    }

    /// Why this copy cannot update itself, when it cannot.
    fn updates_unavailable(&self) -> Option<String> {
        match &self.core.platform.adapters.updates {
            Some(updates) => updates.unavailable(),
            None => Some("Sqyre cannot update itself on this platform".to_string()),
        }
    }

    /// Look for a newer release on a job, unless one is under way.
    pub(crate) fn check_for_updates(&mut self) {
        let busy = matches!(
            self.update.step,
            Step::Checking(_) | Step::Installing(..) | Step::Installed { .. }
        );
        let Some(updates) = self.core.platform.adapters.updates.clone() else {
            return;
        };
        if busy || updates.unavailable().is_some() {
            return;
        }
        let prereleases = self.core.settings.value.data.update_include_prerelease;
        let check = move || -> Checked { updates.check(prereleases) };
        self.update.step = Step::Checking(self.core.platform.jobs.spawn(check));
    }

    /// Download the release that was found and put it in place.
    pub(crate) fn install_update(&mut self) {
        if let Step::Found(release) = &self.update.step {
            let release = Arc::clone(release);
            let installing = Arc::clone(&release);
            let install = move || -> Installed { installing.install() };
            let job = self.core.platform.jobs.spawn(install);
            self.update.step = Step::Installing(release, job);
        }
    }

    /// Quit and start the installed release.
    pub(crate) fn restart_for_update(&mut self) {
        if self
            .gate()
            .refuses(&self.core.report, sqyre_ui::Path::root(), "restart")
        {
            return;
        }
        if let Step::Installed { start, .. } = &self.update.step {
            *self.update.after_quit.lock() = Some(start.clone());
            self.quit();
        }
    }

    /// Quitting was called off, so nothing starts after a later quit.
    pub(crate) fn call_off_restart(&mut self) {
        *self.update.after_quit.lock() = None;
    }

    pub(crate) fn dismiss_update(&mut self) {
        self.update.dismissed = true;
    }

    fn finish_update_job(&mut self, now: SystemTime) {
        let jobs = self.core.platform.jobs.clone();
        let failed = |what: &str, cause: Option<BackendCause>| {
            let problem = format!("{what}: {}", why(cause));
            sqyre_ports::diag::note(&problem);
            Step::Failed(problem)
        };
        self.update.step = match &self.update.step {
            Step::Checking(job) if jobs.is_done(*job) => {
                let result = jobs.drain::<Checked>(*job);
                self.update.checked = true;
                self.update.retry_at = None;
                match result {
                    Some(Ok(found)) => {
                        self.core.settings.value.data.last_update_check_unix = unix_secs(now);
                        self.core
                            .settings
                            .save(&self.core.library.data_dir, &self.core.report);
                        self.update.dismissed = false;
                        found.map_or(Step::UpToDate, Step::Found)
                    }
                    other => {
                        self.update.retry_at = Some(now + RETRY);
                        failed("Could not look for updates", other.and_then(Result::err))
                    }
                }
            }
            Step::Installing(release, job) if jobs.is_done(*job) => {
                match jobs.drain::<Installed>(*job) {
                    Some(Ok(start)) => {
                        self.update.dismissed = false;
                        Step::Installed {
                            release: Arc::clone(release),
                            start,
                        }
                    }
                    other => {
                        self.update.retry_at = Some(now + RETRY);
                        let problem = failed("The update failed", other.and_then(Result::err));
                        if let Step::Failed(problem) = &problem {
                            self.core
                                .report
                                .error(sqyre_ui::Path::root(), problem.clone());
                        }
                        problem
                    }
                }
            }
            _ => return,
        };
    }

    /// What the status line says about updates, if anything.
    pub(crate) fn update_notice(&self) -> Option<UpdateNotice> {
        match &self.update.step {
            _ if self.update.dismissed => None,
            Step::Found(release) => Some(UpdateNotice::Available(release.version().to_string())),
            Step::Installed { release, .. } => {
                Some(UpdateNotice::Installed(release.version().to_string()))
            }
            _ => None,
        }
    }

    /// The Data section's line and button about updates.
    pub(crate) fn update_view(&self) -> UpdateView {
        let unavailable = self.updates_unavailable();
        let status = match &self.update.step {
            _ if unavailable.is_some() => unavailable.clone().unwrap_or_default(),
            Step::Idle => "Not looked for updates yet".to_string(),
            Step::Checking(_) => "Looking for updates…".to_string(),
            Step::UpToDate => "Sqyre is up to date".to_string(),
            Step::Found(release) => format!("Sqyre {} is available", release.version()),
            Step::Installing(release, _) => format!("Installing Sqyre {}…", release.version()),
            Step::Installed { release, .. } => {
                format!(
                    "Sqyre {} is installed; restart to use it",
                    release.version()
                )
            }
            Step::Failed(problem) => problem.clone(),
        };
        UpdateView {
            version: crate::VERSION,
            status,
            can_check: unavailable.is_none()
                && !matches!(
                    self.update.step,
                    Step::Checking(_) | Step::Installing(..) | Step::Installed { .. }
                ),
            can_install: matches!(self.update.step, Step::Found(_)),
            can_restart: matches!(self.update.step, Step::Installed { .. }),
            running: self.run.is_running(),
            notes: match &self.update.step {
                Step::Found(release)
                | Step::Installing(release, _)
                | Step::Installed { release, .. } => {
                    changelog::between(release.changelog(), crate::VERSION, release.version())
                }
                _ => changelog::between(changelog::OWN, crate::VERSION, crate::VERSION),
            },
        }
    }

    /// Show what the found release, or else this version, brings.
    pub(crate) fn show_update_notes(&mut self) {
        self.show_page(PageKind::Settings);
        self.settings
            .show(&self.core.platform, SettingsSection::Data);
    }
}

/// GitHub's releases, for the copy that is running.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) struct GitHubUpdates;

#[cfg(any(target_os = "linux", target_os = "windows"))]
struct GitHubRelease {
    version: String,
    asset: sqyre_update::ReleaseAsset,
    changelog: String,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl sqyre_ports::Updates for GitHubUpdates {
    fn unavailable(&self) -> Option<String> {
        sqyre_update::unavailable(crate::VERSION).map(|why| why.to_string())
    }

    fn check(&self, prereleases: bool) -> Checked {
        match sqyre_update::check_latest(crate::VERSION, prereleases) {
            Ok(sqyre_update::UpdateStatus::UpToDate) => Ok(None),
            Ok(sqyre_update::UpdateStatus::Available {
                version,
                asset,
                changelog,
            }) => Ok(Some(Arc::new(GitHubRelease {
                version,
                asset,
                changelog,
            }))),
            Err(error) => Err(Arc::new(error)),
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
impl Release for GitHubRelease {
    fn version(&self) -> &str {
        &self.version
    }

    fn changelog(&self) -> &str {
        &self.changelog
    }

    fn install(&self) -> Installed {
        sqyre_update::download_and_stage(&self.asset)
            .and_then(sqyre_update::apply)
            .map_err(|error| Arc::new(error) as BackendCause)
    }
}

#[cfg(test)]
mod tests;
