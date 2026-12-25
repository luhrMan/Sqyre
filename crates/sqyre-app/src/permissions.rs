//! The Permissions section: the desktop probe and its rows.

#[cfg(test)]
mod tests;

use crate::SqyreApp;

/// Revoking the portal grants marks the portal rows needed
/// again (settings-preferences.md), before the re-probe lands.
pub(crate) fn mark_portal_revoked(rows: &mut [sqyre_probe::PermissionRow]) {
    for row in rows.iter_mut() {
        if row.revoked_to_needed() {
            row.status = sqyre_probe::PermStatus::Needed;
            row.detail = Some("Portal grant revoked.".into());
            row.setup_steps.clear();
        }
    }
}

impl SqyreApp {
    /// Poll a finished permissions probe job into its rows.
    pub(crate) fn poll_permissions(&mut self) {
        let Some(id) = self.permissions_job else {
            return;
        };
        if !self.core.platform.jobs.is_done(id) {
            return;
        }
        self.permissions_job = None;
        self.permissions_probing = false;
        match self
            .core
            .platform
            .jobs
            .drain::<Result<Vec<sqyre_probe::PermissionRow>, sqyre_probe::ProbeError>>(id)
        {
            Some(Ok(rows)) => {
                self.permission_rows = rows;
                self.permissions_error = None;
            }
            Some(Err(error)) => {
                self.permissions_error = Some(error.to_string());
            }
            None => {
                self.permissions_error = Some("the permissions probe result was lost".into());
            }
        }
    }

    /// Start a probe off the UI thread (Jobs is the only way the
    /// UI starts background work), unless one is already running.
    /// The first visit probes on its own; Refresh re-probes.
    pub(crate) fn maybe_start_permissions_probe(&mut self) {
        if self.permissions_probing {
            return;
        }
        self.permissions_tried = true;
        self.permissions_epoch = sqyre_probe::permissions_epoch();
        self.permissions_probing = true;
        self.permissions_error = None;
        let job = self
            .core
            .platform
            .jobs
            .spawn(sqyre_probe::probe_permissions);
        self.permissions_job = Some(job);
    }
}
