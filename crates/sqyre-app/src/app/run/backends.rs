//! Runtime adapters shared by macro execution (OCR, continue-wait, stop-watch).

use crate::app::status_line::StatusLine;
use sqyre_hotkeys::StopFlag;
#[cfg(feature = "native-runtime")]
use sqyre_hotkeys::{ContinueWaitBridge, HotkeyError, MacroHotkeyBridge};
#[cfg(feature = "native-runtime")]
use sqyre_ports::PortError;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

#[cfg(feature = "native-runtime")]
pub(crate) struct BridgeContinueWait {
    pub(crate) continue_wait: ContinueWaitBridge,
    pub(crate) macro_hotkeys: MacroHotkeyBridge,
}

#[cfg(feature = "native-runtime")]
fn to_port_error(e: HotkeyError) -> PortError {
    match e {
        HotkeyError::Stopped => PortError::Stopped,
        other => PortError::Message(other.to_string()),
    }
}

#[cfg(feature = "native-runtime")]
impl sqyre_ports::ContinueKeyWaiter for BridgeContinueWait {
    fn wait_for_continue(
        &self,
        keys: &[sqyre_domain::Key],
        pass_through: bool,
        stop: &AtomicBool,
    ) -> Result<(), PortError> {
        self.macro_hotkeys.suspend();
        let result = self
            .continue_wait
            .wait_for_continue(keys, pass_through, stop);
        self.macro_hotkeys.resume();
        result.map_err(to_port_error)
    }

    fn wait_for_any_chord(
        &self,
        chords: &[Vec<sqyre_domain::Key>],
        hold_repeat: &[bool],
        pass_through: bool,
        stop: &AtomicBool,
    ) -> Result<usize, PortError> {
        self.macro_hotkeys.suspend();
        let result = self
            .continue_wait
            .wait_for_any_chord(chords, hold_repeat, pass_through, stop);
        self.macro_hotkeys.resume();
        result.map_err(to_port_error)
    }
}

pub(crate) struct RunState {
    pub(crate) stop: StopFlag,
    pub(crate) running: Arc<AtomicBool>,
    pub(crate) status: StatusLine,
}

impl Default for RunState {
    fn default() -> Self {
        Self {
            stop: StopFlag::new(),
            running: Arc::new(AtomicBool::new(false)),
            status: StatusLine::default(),
        }
    }
}

#[cfg(feature = "native-runtime")]
mod native {
    use super::StopFlag;
    use sqyre_input::OsAutomation;
    use sqyre_ports::{AutomationBackend, AutomationError, MoveOptions};

    pub(crate) fn os_automation() -> Result<OsAutomation, AutomationError> {
        #[cfg(all(target_os = "linux", feature = "portal-capture"))]
        {
            use sqyre_capture::{LinuxSessionInfo, LinuxSessionKind, PortalEisInput};
            use std::sync::Arc;
            if LinuxSessionInfo::detect().session_kind == LinuxSessionKind::Wayland {
                return OsAutomation::new_with_portal(Some(Arc::new(PortalEisInput)));
            }
        }
        OsAutomation::new()
    }

    /// Forwards automation but surfaces stop via milli_sleep / between calls.
    pub(crate) struct StopWatchAutomation<'a> {
        pub(crate) inner: &'a mut OsAutomation,
        pub(crate) stop: &'a StopFlag,
    }

    impl AutomationBackend for StopWatchAutomation<'_> {
        fn milli_sleep(&mut self, ms: i32) {
            let mut left = ms.max(0);
            while left > 0 {
                if self.stop.is_stopped() {
                    return;
                }
                let chunk = left.min(50);
                self.inner.milli_sleep(chunk);
                left -= chunk;
            }
        }
        fn move_to(&mut self, x: i32, y: i32, opts: MoveOptions) {
            if !self.stop.is_stopped() {
                self.inner.move_to(x, y, opts);
            }
        }
        fn cursor_position(&mut self) -> Option<(i32, i32)> {
            self.inner.cursor_position()
        }
        fn click(
            &mut self,
            button: sqyre_domain::MouseButton,
            down: bool,
        ) -> Result<(), AutomationError> {
            if down && self.stop.is_stopped() {
                return Ok(());
            }
            self.inner.click(button, down)
        }
        fn scroll(&mut self, up: bool) -> Result<(), AutomationError> {
            if self.stop.is_stopped() {
                return Ok(());
            }
            self.inner.scroll(up)
        }
        fn key_down(&mut self, key: sqyre_domain::Key) -> Result<(), AutomationError> {
            if self.stop.is_stopped() {
                return Ok(());
            }
            self.inner.key_down(key)
        }
        fn key_up(&mut self, key: sqyre_domain::Key) -> Result<(), AutomationError> {
            self.inner.key_up(key)
        }
        fn type_char(&mut self, ch: char) -> Result<(), AutomationError> {
            if self.stop.is_stopped() {
                return Ok(());
            }
            self.inner.type_char(ch)
        }
        fn write_clipboard(&mut self, s: &str) -> Result<(), AutomationError> {
            if self.stop.is_stopped() {
                return Ok(());
            }
            self.inner.write_clipboard(s)
        }
    }

    /// Cap glibc arenas early so Rayon FFT scratch free-lists cannot multiply
    /// across dozens of thread arenas (main cause of post-run RSS ratchet after
    /// `clear_match_scratch`). Safe no-op on non-glibc.
    pub(crate) fn tune_process_heap() {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: `mallopt` only tunes this process's glibc allocator; values
            // are within documented ranges. Must run before the Rayon pool grows.
            unsafe {
                extern "C" {
                    fn mallopt(param: i32, value: i32) -> i32;
                }
                // From malloc.h — keep local so we do not need the C header.
                const M_TRIM_THRESHOLD: i32 = -1;
                const M_ARENA_MAX: i32 = -8;
                // Enough arenas for parallel match without ~8×cores free-list hoarding.
                let _ = mallopt(M_ARENA_MAX, 4);
                // Pin trim threshold (glibc may raise it dynamically otherwise).
                let _ = mallopt(M_TRIM_THRESHOLD, 128 * 1024);
            }
        }
    }

    /// Ask glibc to return freed pages after large image/OCR / FFT scratch drops.
    pub(crate) fn trim_process_heap() {
        #[cfg(target_os = "linux")]
        {
            // SAFETY: glibc `malloc_trim` only inspects this process's allocator; pad=0 is always valid.
            // Modern glibc walks every arena (including Rayon worker arenas) from any caller.
            unsafe {
                extern "C" {
                    fn malloc_trim(pad: usize) -> i32;
                }
                let _ = malloc_trim(0);
            }
        }
    }
}

#[cfg(feature = "native-runtime")]
pub(crate) use native::{os_automation, trim_process_heap, tune_process_heap, StopWatchAutomation};
