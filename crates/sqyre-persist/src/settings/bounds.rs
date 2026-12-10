//! Allowed range of every ranged setting: what `clamp` enforces and the
//! settings editors offer.

use sqyre_domain::Bounded;

pub const ACTION_LOG_MAX_ENTRIES: Bounded = Bounded::new("action log entries", 50.0, 50_000.0);
/// The run-wide While cap: at least one iteration, at most what an action may ask for.
pub const WHILE_MAX_ITERATIONS: Bounded =
    Bounded::new("while iterations", 1.0, Bounded::MAX_ITERATIONS.max);
pub const RUN_MACRO_MAX_DEPTH: Bounded = Bounded::new("run macro depth", 1.0, 256.0);
pub const CLICK_FLASH_MS: Bounded = Bounded::new("click flash (ms)", 50.0, 5_000.0);
pub const LOG_IMAGE_MAX_EDGE: Bounded = Bounded::new("log image edge (px)", 64.0, 8_192.0);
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
pub const OVERLAY_BUTTON_SIZE: Bounded = Bounded::new("button size", 12.0, 128.0);
pub const OVERLAY_CORNER_RADIUS: Bounded = Bounded::new("corner radius", 0.0, 64.0);
pub const OVERLAY_BORDER_WIDTH: Bounded = Bounded::new("border width", 0.0, 8.0);
pub const OVERLAY_GATE_INTERVAL_MS: Bounded = Bounded::new("gate interval (ms)", 100.0, 60_000.0);
pub const IMAGE_SEARCH_CLOSE_MATCHES_DISTANCE: Bounded =
    Bounded::new("close match distance (px)", 0.0, 100.0);
pub const MACRO_DELAY_MS: Bounded = Bounded::new("default delay (ms)", 0.0, 60_000.0);
pub const UI_FONT_SIZE: Bounded = Bounded::new("font size", 10.0, 28.0);
pub const MONO_FONT_SIZE: Bounded = Bounded::new("code font size", 0.0, 40.0);
pub const SOUND_VOLUME: Bounded = Bounded::new("sound volume", 0.0, 1.0);

/// Worker threads: 1 up to the CPUs this machine has.
pub fn worker_threads() -> Bounded {
    Bounded::new(
        "worker threads",
        1.0,
        super::available_worker_threads() as f64,
    )
}
