//! Runtime, run-safety, search and recording preferences.

use super::bounds;
use super::{PanicKey, Retained};
use serde::{Deserialize, Serialize};
use sqyre_domain::{Bounded, HotkeyTrigger, RunOptions};
use std::num::NonZeroU32;

fn default_loop_limit() -> i32 {
    100_000
}
fn default_run_macro_depth() -> i32 {
    32
}
fn default_log_image_edge() -> i32 {
    640
}
fn default_worker_threads() -> i32 {
    bounds::default_worker_threads()
}
fn default_panic_key() -> Option<PanicKey> {
    Some(PanicKey::Key(sqyre_domain::Key::Esc))
}

/// The preferences a run and the hook thread read. Run tunables are kept
/// as plain numbers here — never clamped on load (a stored value outside
/// its range is kept as written and reported, `Settings::unusable_rows`)
/// — and become a [`RunOptions`] only through
/// [`RuntimeSettings::run_options`], which clamps at the point of use.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct RuntimeSettings {
    /// Keep a screenshot with each action-log entry.
    #[field(section = "Logs")]
    pub save_meta_images: bool,
    /// Log entries kept in the action log; the oldest are dropped past this.
    #[field(kind = Bounded(bounds::ACTION_LOG_MAX_ENTRIES))]
    pub action_log_max_entries: i32,
    /// Outline the desktop action being played.
    #[field(section = "Feedback")]
    pub highlight_active_action: bool,
    /// Flash a marker on the desktop where each automated mouse press lands.
    pub click_effect: bool,
    /// How long the click marker stays, in milliseconds.
    #[field(kind = Bounded(bounds::CLICK_FLASH_MS))]
    pub click_flash_ms: i32,
    /// The most passes a loop or repeating detection makes when it sets no limit.
    #[serde(default = "default_loop_limit")]
    #[field(kind = Bounded(Bounded::LOOP_LIMIT), section = "Runs")]
    pub loop_limit: i32,
    /// How deep Run Macro may nest, the running macro included.
    #[serde(default = "default_run_macro_depth")]
    #[field(kind = Bounded(Bounded::RUN_MACRO_DEPTH))]
    pub run_macro_depth: i32,
    /// Matches within this many pixels of each other are one match; 0 for the matcher's own distance.
    #[field(kind = Bounded(Bounded::CLOSE_MATCH_DISTANCE))]
    pub close_match_distance: i32,
    /// Stop trying an item's other images once one is found.
    pub variant_exit_early: bool,
    /// Release keys and buttons still held when a macro ends.
    pub release_held_inputs: bool,
    /// The longest edge of an image kept in the action log, in pixels.
    #[serde(default = "default_log_image_edge")]
    #[field(kind = Bounded(Bounded::LOG_IMAGE_EDGE), section = "Logs")]
    pub log_image_edge: i32,
    /// Active macro hotkey tag filters (empty entry means untagged).
    #[field(skip)]
    pub hotkey_tag_filters: Vec<String>,
    /// Follow the focused program's tags as the hotkey filters.
    #[field(advanced, section = "Hotkeys")]
    pub hotkey_tags_while_focused: bool,
    /// The macro selected when Sqyre last ran.
    #[field(skip)]
    pub last_selected_macro: String,
    /// Worker threads for image search and capture conversion; applied at startup.
    #[field(advanced, section = "Performance")]
    pub worker_threads: i32,
    /// The first-start permissions intro was confirmed.
    #[field(skip)]
    pub permissions_intro_done: bool,
    /// Write diagnostics to the data directory's log.
    #[field(advanced, section = "Diagnostics")]
    pub diagnostic_logging: bool,
    /// Suspend idle Wayland screen sharing until the next capture wakes it.
    #[field(advanced, section = "Performance")]
    pub suspend_screen_capture_when_idle: bool,
    /// Sample memory use into a log.
    #[field(advanced, section = "Diagnostics")]
    pub memory_logging: bool,
    /// Milliseconds between memory samples when memory logging is on.
    #[field(kind = Bounded(bounds::MEMORY_SAMPLE_INTERVAL_MS))]
    #[field(advanced)]
    pub memory_logging_interval_ms: i32,
    /// Reselect the macro that was selected last time.
    #[field(advanced, section = "Restore")]
    pub restore_last_macro: bool,
    /// Move the cursor back to where it was before a run.
    #[field(advanced)]
    pub restore_cursor_on_end: bool,
    /// Keyboard delay seeded into newly created macros, in milliseconds.
    #[field(kind = Bounded(bounds::DEFAULT_DELAY_MS), section = "New macros")]
    pub default_keyboard_delay_ms: i32,
    /// Mouse delay seeded into newly created macros, in milliseconds.
    #[field(kind = Bounded(bounds::DEFAULT_DELAY_MS))]
    pub default_mouse_delay_ms: i32,
    /// The key that stops a running macro; unset turns the panic key off.
    #[field(skip)]
    pub panic_key: Option<PanicKey>,
    /// What a running macro's hotkey does when pressed again.
    #[field(section = "Hotkeys")]
    pub hotkey_while_running: Retained<super::HotkeyWhileRunning>,
    /// The hotkey trigger seeded into newly created macros.
    pub default_hotkey_trigger: Retained<HotkeyTrigger>,
    /// Idle gap in milliseconds that becomes a Wait action while recording.
    #[field(kind = Bounded(bounds::RECORD_WAIT_THRESHOLD_MS))]
    #[field(advanced, section = "Recording")]
    pub record_wait_threshold_ms: i32,
    /// Minimum mouse travel in pixels recorded as a point while recording.
    #[field(kind = Bounded(bounds::RECORD_MOVE_MIN_DISTANCE))]
    #[field(advanced)]
    pub record_move_min_distance: i32,
    /// Press duration in milliseconds at or below which recording emits a tap.
    #[field(kind = Bounded(bounds::RECORD_TAP_MAX_MS))]
    #[field(advanced)]
    pub record_tap_max_ms: i32,
    /// Snap radius in pixels to existing points while recording.
    #[field(kind = Bounded(bounds::RECORD_SNAP_POINT_PX))]
    #[field(advanced)]
    pub record_snap_point_px: i32,
}

impl Default for RuntimeSettings {
    fn default() -> Self {
        Self {
            save_meta_images: false,
            action_log_max_entries: 5_000,
            highlight_active_action: false,
            click_effect: false,
            click_flash_ms: 360,
            loop_limit: default_loop_limit(),
            run_macro_depth: default_run_macro_depth(),
            close_match_distance: 0,
            variant_exit_early: true,
            release_held_inputs: true,
            log_image_edge: default_log_image_edge(),
            hotkey_tag_filters: Vec::new(),
            hotkey_tags_while_focused: false,
            last_selected_macro: String::new(),
            worker_threads: default_worker_threads(),
            permissions_intro_done: false,
            diagnostic_logging: false,
            suspend_screen_capture_when_idle: true,
            memory_logging: false,
            memory_logging_interval_ms: 5_000,
            restore_last_macro: true,
            restore_cursor_on_end: false,
            default_keyboard_delay_ms: 25,
            default_mouse_delay_ms: 25,
            panic_key: default_panic_key(),
            hotkey_while_running: Retained::Known(super::HotkeyWhileRunning::Ignore),
            default_hotkey_trigger: Retained::Known(HotkeyTrigger::Press),
            record_wait_threshold_ms: 40,
            record_move_min_distance: 8,
            record_tap_max_ms: 200,
            record_snap_point_px: 24,
        }
    }
}

impl sqyre_domain::Unused for RuntimeSettings {}

impl RuntimeSettings {
    /// The run tunables as a run reads them: every stored number clamped
    /// through its [`Bounded`] range at this point of use. A stored
    /// close-match distance of zero or less counts as unset here (and is
    /// reported unusable); it is never stored back.
    pub fn run_options(&self) -> RunOptions {
        fn positive(range: Bounded, value: i32) -> NonZeroU32 {
            NonZeroU32::new(range.clamp(value).max(1) as u32).unwrap_or(NonZeroU32::MIN)
        }
        RunOptions {
            loop_limit: positive(Bounded::LOOP_LIMIT, self.loop_limit),
            run_macro_depth: positive(Bounded::RUN_MACRO_DEPTH, self.run_macro_depth),
            close_match_distance: (self.close_match_distance > 0)
                .then(|| positive(Bounded::CLOSE_MATCH_DISTANCE, self.close_match_distance)),
            variant_exit_early: self.variant_exit_early,
            release_held_inputs: self.release_held_inputs,
            log_image_edge: positive(Bounded::LOG_IMAGE_EDGE, self.log_image_edge),
        }
    }

    /// The panic key the hooks listen for: `None` when the setting is off
    /// (unset) or its stored text names no key.
    pub fn panic_key_effective(&self) -> Option<sqyre_domain::Key> {
        PanicKey::active_key(&self.panic_key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_options_clamp_at_the_point_of_use() {
        let runtime = RuntimeSettings {
            loop_limit: 0,
            run_macro_depth: -5,
            log_image_edge: 10_000,
            ..RuntimeSettings::default()
        };
        let options = runtime.run_options();
        assert_eq!(options.loop_limit.get(), 1);
        assert_eq!(options.run_macro_depth.get(), 1);
        assert_eq!(options.close_match_distance, None);
        assert_eq!(options.log_image_edge.get(), 8_192);
        // The stored values themselves are untouched.
        assert_eq!(runtime.loop_limit, 0);
    }

    #[test]
    fn defaults_become_the_default_run_options() {
        assert_eq!(
            RuntimeSettings::default().run_options(),
            RunOptions::default()
        );
    }
}
