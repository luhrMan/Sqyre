//! Each old type a kept crate still speaks, as its new one.

use sqyre_next_ports::BackendCause;
use std::sync::Arc;

/// A kept crate's error, as a port error's source.
pub(crate) fn cause(e: impl std::error::Error + Send + Sync + 'static) -> BackendCause {
    Arc::new(e)
}

/// One way only (the probe reads old rows, nothing writes them
/// back): exhaustive over the old list, held to the new list's
/// length by the mapping test.
#[cfg(any(test, target_os = "linux", target_os = "windows"))]
pub(crate) mod perm_status {
    pub(crate) fn from_old(v: sqyre_ports::PermStatus) -> crate::probe::PermStatus {
        use crate::probe::PermStatus;
        match v {
            sqyre_ports::PermStatus::Granted => PermStatus::Granted,
            sqyre_ports::PermStatus::Needed => PermStatus::Needed,
            sqyre_ports::PermStatus::Checking => PermStatus::Checking,
            sqyre_ports::PermStatus::NotRequired => PermStatus::NotRequired,
            sqyre_ports::PermStatus::Unavailable => PermStatus::Unavailable,
            sqyre_ports::PermStatus::Unknown => PermStatus::Unknown,
        }
    }
}

/// One probe permission row, in the new row type.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn permission_row(item: &sqyre_probe::PermissionItem) -> crate::probe::PermissionRow {
    crate::probe::PermissionRow {
        id: item.id.to_string(),
        title: item.title.to_string(),
        summary: item.summary.to_string(),
        status: perm_status::from_old(item.status),
        detail: item.detail.clone(),
        setup_steps: item.setup_steps.clone(),
        copy_command: item.copy_command.clone(),
    }
}

#[cfg(test)]
mod tests;
