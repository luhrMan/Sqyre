//! Backup, update-check and session lifecycle preferences. The data
//! directory itself is not a setting: persist's pointer file owns it.

use super::bounds;
use serde::{Deserialize, Serialize};

/// Backup schedule, update checks and how the window starts and closes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct DataSettings {
    /// Zip the data directory on a schedule.
    #[field(advanced, section = "Backups")]
    pub backup_enabled: bool,
    /// Hours between automatic backups.
    #[field(kind = Bounded(bounds::BACKUP_INTERVAL_HOURS))]
    #[field(advanced)]
    pub backup_interval_hours: i32,
    /// How many managed backups to keep.
    #[field(kind = Bounded(bounds::BACKUP_MAX_KEEP))]
    #[field(advanced)]
    pub backup_max_keep: i32,
    /// When the last backup succeeded, in Unix seconds (0 = never).
    #[field(skip)]
    pub last_backup_unix: i64,
    /// Check for a newer Sqyre on startup.
    #[field(section = "Updates")]
    pub auto_update_check: bool,
    /// When the last update check ran, in Unix seconds (0 = never).
    #[field(skip)]
    pub last_update_check_unix: i64,
    /// Hide to the system tray instead of quitting on window close.
    #[field(section = "Startup")]
    pub close_to_tray: bool,
    /// Start Sqyre automatically on login.
    pub launch_on_login: bool,
    /// Start with the main window hidden.
    pub start_minimized: bool,
    /// Custom backups folder (empty = the data directory's `backups`).
    #[field(skip)]
    pub backup_dir: String,
    /// Hours between update checks (0 = every launch).
    #[field(advanced, kind = Bounded(bounds::UPDATE_CHECK_INTERVAL_HOURS), section = "Updates")]
    pub update_check_interval_hours: i32,
    /// Include prerelease builds in update checks.
    #[field(advanced)]
    pub update_include_prerelease: bool,
}

impl Default for DataSettings {
    fn default() -> Self {
        Self {
            backup_enabled: false,
            backup_interval_hours: 24,
            backup_max_keep: 10,
            last_backup_unix: 0,
            auto_update_check: true,
            last_update_check_unix: 0,
            close_to_tray: false,
            launch_on_login: false,
            start_minimized: false,
            backup_dir: String::new(),
            update_check_interval_hours: 0,
            update_include_prerelease: false,
        }
    }
}

impl sqyre_domain::Unused for DataSettings {}
