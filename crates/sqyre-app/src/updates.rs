//! Updates (`settings-preferences.md`, Updates): looking for a newer
//! release, installing it, and starting it in this one's place.

use sqyre_domain::LogType;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use sqyre_ports::{BackendCause, Release};
use sqyre_ui::{JobId, Path};

use crate::backups::{unix_secs, why};
use crate::changelog;
use crate::core::Core;
use crate::gate::Gate;
use crate::request::Request;
use crate::view::settings::{SettingsSection, UpdateView};
use crate::view::PageKind;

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
    after_quit: AfterQuit,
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

impl Step {
    /// Looking for an update, or installing one, is under way.
    fn under_way(&self) -> bool {
        matches!(self, Self::Checking(_) | Self::Installing(..))
    }
}

type Checked = Result<Option<Arc<dyn Release>>, BackendCause>;
type Installed = Result<PathBuf, BackendCause>;

/// What the status line offers.
pub enum UpdateNotice {
    Available(String),
    Installed(String),
}

/// Why this copy cannot update itself, when it cannot.
fn unavailable(core: &Core) -> Option<String> {
    match &core.platform.adapters.updates {
        Some(updates) => updates.unavailable(),
        None => Some("Sqyre cannot update itself on this platform".to_string()),
    }
}

/// A button about updates: of the status line's notice or of the Data
/// section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum UpdatePress {
    Check,
    Install,
    Restart,
    /// Show what the found release, or else this version, brings.
    Notes,
    Dismiss,
}

impl UpdatePress {
    /// The button that is the control `field`.
    pub(crate) fn of(field: &str) -> Option<Self> {
        Some(match field {
            "update-check" => Self::Check,
            "update-install" => Self::Install,
            "update-restart" => Self::Restart,
            "update-notes" => Self::Notes,
            "update-dismiss" => Self::Dismiss,
            _ => return None,
        })
    }
}

impl UpdateState {
    /// Adopt what finished, and look for an update when it is time.
    pub(crate) fn poll(&mut self, core: &mut Core, now: SystemTime) {
        self.finish_job(core, now);
        let settings = &core.settings.value.data;
        let looking = matches!(self.step, Step::Idle | Step::UpToDate | Step::Failed(_));
        if !settings.auto_update_check || !looking || unavailable(core).is_some() {
            return;
        }
        let hours = sqyre_persist::settings::bounds::UPDATE_CHECK_INTERVAL_HOURS
            .clamp(settings.update_check_interval_hours);
        if hours == 0 && self.checked && self.retry_at.is_none() {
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
        let due = self.retry_at.map_or(due, |retry| retry.max(due));
        match due.duration_since(now) {
            Ok(wait) if !wait.is_zero() => core.platform.jobs.wake_after(wait),
            _ => self.check(core),
        }
    }

    /// Do what `press` says, and give back what it asks of the rest of the
    /// app.
    pub(crate) fn pressed(&mut self, core: &Core, gate: &Gate, press: UpdatePress) -> Vec<Request> {
        match press {
            UpdatePress::Check => self.check(core),
            UpdatePress::Install => self.install(core),
            UpdatePress::Restart => return self.restart(core, gate),
            UpdatePress::Notes => {
                return vec![
                    Request::ShowPage(PageKind::Settings),
                    Request::Select(SettingsSection::Data.path()),
                ]
            }
            UpdatePress::Dismiss => self.dismissed = true,
        }
        Vec::new()
    }

    /// Look for a newer release on a job, unless one is under way.
    fn check(&mut self, core: &Core) {
        let busy = self.step.under_way() || matches!(self.step, Step::Installed { .. });
        let Some(updates) = core.platform.adapters.updates.clone() else {
            return;
        };
        if busy || updates.unavailable().is_some() {
            return;
        }
        let prereleases = core.settings.value.data.update_include_prerelease;
        let check = move || -> Checked { updates.check(prereleases) };
        self.step = Step::Checking(core.platform.jobs.spawn(check));
    }

    /// Download the release that was found and put it in place.
    fn install(&mut self, core: &Core) {
        if let Step::Found(release) = &self.step {
            let release = Arc::clone(release);
            let installing = Arc::clone(&release);
            let install = move || -> Installed { installing.install() };
            let job = core.platform.jobs.spawn(install);
            self.step = Step::Installing(release, job);
        }
    }

    /// Quit and start the installed release.
    fn restart(&self, core: &Core, gate: &Gate) -> Vec<Request> {
        if gate.refuses(&core.report, Path::root(), "restart") {
            return Vec::new();
        }
        let Step::Installed { start, .. } = &self.step else {
            return Vec::new();
        };
        *self.after_quit.lock() = Some(start.clone());
        vec![Request::Quit]
    }

    /// What to start once the app has ended.
    pub(crate) fn after_quit(&self) -> AfterQuit {
        Arc::clone(&self.after_quit)
    }

    /// Quitting was called off, so nothing starts after a later quit.
    pub(crate) fn call_off_restart(&self) {
        *self.after_quit.lock() = None;
    }

    fn finish_job(&mut self, core: &mut Core, now: SystemTime) {
        let jobs = core.platform.jobs.clone();
        let failed = |what: &str, cause: Option<BackendCause>| {
            let problem = format!("{what}: {}", why(cause));
            sqyre_ports::diag::note(LogType::Application.failed(), &problem);
            Step::Failed(problem)
        };
        self.step = match &self.step {
            Step::Checking(job) if jobs.is_done(*job) => {
                let result = jobs.drain::<Checked>(*job);
                self.checked = true;
                self.retry_at = None;
                match result {
                    Some(Ok(found)) => {
                        core.settings.value.data.last_update_check_unix = unix_secs(now);
                        core.settings.save(&core.platform.jobs);
                        self.dismissed = false;
                        found.map_or(Step::UpToDate, Step::Found)
                    }
                    other => {
                        self.retry_at = Some(now + RETRY);
                        failed("Could not look for updates", other.and_then(Result::err))
                    }
                }
            }
            Step::Installing(release, job) if jobs.is_done(*job) => {
                match jobs.drain::<Installed>(*job) {
                    Some(Ok(start)) => {
                        self.dismissed = false;
                        Step::Installed {
                            release: Arc::clone(release),
                            start,
                        }
                    }
                    other => {
                        self.retry_at = Some(now + RETRY);
                        let problem = failed("The update failed", other.and_then(Result::err));
                        if let Step::Failed(problem) = &problem {
                            core.report.error(Path::root(), problem.clone());
                        }
                        problem
                    }
                }
            }
            _ => return,
        };
    }

    /// What the status line says about updates, if anything.
    pub(crate) fn notice(&self) -> Option<UpdateNotice> {
        match &self.step {
            _ if self.dismissed => None,
            Step::Found(release) => Some(UpdateNotice::Available(release.version().to_string())),
            Step::Installed { release, .. } => {
                Some(UpdateNotice::Installed(release.version().to_string()))
            }
            _ => None,
        }
    }

    /// The Data section's line and button about updates.
    pub(crate) fn view(&self, core: &Core, gate: &Gate) -> UpdateView {
        let unavailable = unavailable(core);
        let status = match &self.step {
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
            working: unavailable.is_none() && self.step.under_way(),
            can_check: unavailable.is_none()
                && !(self.step.under_way() || matches!(self.step, Step::Installed { .. })),
            can_install: matches!(self.step, Step::Found(_)),
            can_restart: matches!(self.step, Step::Installed { .. }),
            running: gate.running,
            notes: match &self.step {
                Step::Found(release)
                | Step::Installing(release, _)
                | Step::Installed { release, .. } => {
                    changelog::between(release.changelog(), crate::VERSION, release.version())
                }
                _ => changelog::between(changelog::OWN, crate::VERSION, crate::VERSION),
            },
        }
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
