//! The Permissions section: the desktop probe and its rows.

#[cfg(test)]
mod tests;

use sqyre_probe::{PermStatus, PermissionFix, PermissionRow, PermissionsEpoch, ProbeError};
use sqyre_ui::{JobId, Path};

use crate::core::Platform;
use crate::view::settings::{PermissionRowView, PermissionsView};

/// What Sqyre may do here, as last probed.
#[derive(Default)]
pub(crate) struct Permissions {
    rows: Vec<PermissionRow>,
    /// The probe under way.
    probe: Option<JobId>,
    /// Why the last probe, or a row's button, did not work.
    error: Option<String>,
    only_needed: bool,
    /// What the last probe started under: a new epoch probes again.
    epoch: PermissionsEpoch,
}

/// Revoking the portal grants marks the portal rows needed
/// again (settings-preferences.md), before the re-probe lands.
fn mark_portal_revoked(rows: &mut [PermissionRow]) {
    for row in rows.iter_mut() {
        if row.revoked_to_needed() {
            row.status = PermStatus::Needed;
            row.detail = Some("Portal grant revoked.".into());
            row.setup_steps.clear();
        }
    }
}

impl Permissions {
    /// Take the rows of a probe that finished, and probe again when what
    /// the last one ran under has changed.
    pub(crate) fn poll(&mut self, platform: &Platform) {
        self.take_probed(platform);
        if self.epoch != sqyre_probe::permissions_epoch() {
            self.probe(platform);
        }
    }

    fn take_probed(&mut self, platform: &Platform) {
        let jobs = &platform.jobs;
        let Some(id) = self.probe.take_if(|id| jobs.is_done(*id)) else {
            return;
        };
        match jobs.drain::<Result<Vec<PermissionRow>, ProbeError>>(id) {
            Some(Ok(rows)) => {
                self.rows = rows;
                self.error = None;
            }
            Some(Err(error)) => {
                self.error = Some(error.to_string());
            }
            None => {
                self.error = Some("the permissions probe result was lost".into());
            }
        }
    }

    /// Start a probe off the UI thread (Jobs is the only way the
    /// UI starts background work), unless one is already running.
    /// The first visit probes on its own; Refresh re-probes.
    pub(crate) fn probe(&mut self, platform: &Platform) {
        if self.probe.is_some() {
            return;
        }
        self.epoch = sqyre_probe::permissions_epoch();
        self.error = None;
        self.probe = Some(platform.jobs.spawn(sqyre_probe::probe_permissions));
    }

    /// Whether `path` is one of the section's buttons, which is then
    /// carried out.
    pub(crate) fn edited(&mut self, platform: &Platform, path: &Path) -> bool {
        let mut fixes = PermissionFix::ALL.iter();
        if path.has_field("perm-refresh") {
            self.probe(platform);
        } else if path.has_field("perm-share") {
            sqyre_probe::request_share_screen();
        } else if path.has_field("perm-revoke") {
            if sqyre_probe::revoke_portal_grants() {
                mark_portal_revoked(&mut self.rows);
                self.probe(platform);
            }
        } else if path.has_field("perm-shortcuts") {
            sqyre_probe::open_system_shortcuts();
        } else if let Some(&fix) = fixes.find(|fix| path.has_field(fix.field())) {
            if let Err(error) = sqyre_probe::open_fix(fix) {
                self.error = Some(error.to_string());
            }
        } else {
            return false;
        }
        true
    }

    /// Whether Sqyre is missing a permission it needs.
    pub(crate) fn any_needed(&self) -> bool {
        self.rows.iter().any(|row| row.status == PermStatus::Needed)
    }

    /// The section, with what this session offers on each row (portal
    /// session, shortcut state).
    pub(crate) fn view(&mut self) -> PermissionsView<'_> {
        let portal = sqyre_probe::portal_session();
        let shortcuts = sqyre_probe::system_shortcuts_button();
        let rows = self.rows.iter().map(|row| PermissionRowView {
            row,
            share_label: (portal && row.id == "screen_recording").then_some(
                if row.status == PermStatus::Granted {
                    "Change shared screen"
                } else {
                    "Share screen"
                },
            ),
            show_revoke: portal && row.portal_revocable(),
            shortcuts_label: (row.id == "global_shortcuts")
                .then_some(shortcuts)
                .flatten(),
        });
        PermissionsView {
            rows: rows.collect(),
            only_needed: &mut self.only_needed,
            probing: self.probe.is_some(),
            error: self.error.as_deref(),
        }
    }
}
