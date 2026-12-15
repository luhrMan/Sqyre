//! Allowed range of every ranged setting: what the editor offers, what
//! [`super::Settings::unusable_rows`] reports, and what a value clamps to
//! at its point of use. Ranges live here, nowhere else.

use sqyre_next_domain::Bounded;

pub const ACTION_LOG_MAX_ENTRIES: Bounded = Bounded::new("action log entries", 50.0, 50_000.0);
pub const CLICK_FLASH_MS: Bounded = Bounded::new("click flash (ms)", 50.0, 5_000.0);
pub const DEFAULT_DELAY_MS: Bounded = Bounded::new("default delay (ms)", 0.0, 60_000.0);
pub const MEMORY_SAMPLE_INTERVAL_MS: Bounded =
    Bounded::new("memory sample interval (ms)", 250.0, 300_000.0);
pub const RECORD_WAIT_THRESHOLD_MS: Bounded =
    Bounded::new("record wait threshold (ms)", 5.0, 2_000.0);
pub const RECORD_MOVE_MIN_DISTANCE: Bounded = Bounded::new("record move distance (px)", 1.0, 100.0);
pub const RECORD_TAP_MAX_MS: Bounded = Bounded::new("record tap (ms)", 50.0, 2_000.0);
pub const RECORD_SNAP_POINT_PX: Bounded = Bounded::new("record snap distance (px)", 0.0, 200.0);
pub const BACKUP_INTERVAL_HOURS: Bounded = Bounded::new("backup interval (h)", 1.0, 720.0);
pub const BACKUP_MAX_KEEP: Bounded = Bounded::new("backups kept", 1.0, 100.0);
pub const UPDATE_CHECK_INTERVAL_HOURS: Bounded =
    Bounded::new("update check interval (h)", 0.0, 720.0);
pub const UI_SCALE: Bounded = Bounded::new("UI scale", 0.5, 2.5);
pub const UI_FONT_SIZE: Bounded = Bounded::new("font size", 10.0, 28.0);
pub const MONO_FONT_SIZE: Bounded = Bounded::new("code font size", 0.0, 40.0);
pub const SOUND_VOLUME: Bounded = Bounded::new("sound volume", 0.0, 1.0);

/// How many worker threads this machine has.
pub fn available_worker_threads() -> i32 {
    std::thread::available_parallelism()
        .map(|n| n.get() as i32)
        .unwrap_or(1)
}

/// Worker threads: 1 up to the CPUs this machine has.
pub fn worker_threads() -> Bounded {
    Bounded::new("worker threads", 1.0, f64::from(available_worker_threads()))
}

/// Default worker-thread count: `min(16, available CPUs)`.
pub fn default_worker_threads() -> i32 {
    available_worker_threads().min(16)
}
