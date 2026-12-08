//! One handle for the X11, Wayland layer-shell, and Windows button host threads.
//!
//! A backend supplies only its thread body and how it hides buttons from
//! detection captures; the setters, shutdown, and `Drop` live here.

use crate::host_common::{HostQueues, HotkeyChooserSpec, OverlayButtonSpec};
use egui::Context as EguiContext;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
#[cfg(target_os = "linux")]
use std::time::Duration;
use thiserror::Error;

/// Command from the app to a host thread. A backend ignores the ones it does not support.
pub(crate) enum HostCmd {
    SetButtons(Vec<OverlayButtonSpec>),
    /// When true, left-drag relocates buttons instead of enqueueing macros.
    SetRelocateMode(bool),
    /// Keep buttons above the Sqyre editor during relocate (same XWayland stack).
    /// Off while a foreign/game window has focus — MapRaised over fullscreen
    /// XWayland games latches a freeze on the next drag.
    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    SetRelocateKeepAbove(bool),
    /// Replace the image-gate found map Arc (poller recreate / late wire-up).
    SetVisibilityMap(Arc<Mutex<HashMap<String, bool>>>),
    /// egui context woken right after a click (busy UI / drain).
    SetWake(EguiContext),
    /// Listen for a global left-press outside hub chrome and enqueue dismiss.
    SetHubFanDismiss(bool),
    /// Expand/collapse the hub fan on the host clock (`snap` skips travel).
    SetHubFan {
        expanded: bool,
        snap: bool,
    },
    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    ShowChooser(HotkeyChooserSpec),
    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    HideChooser,
    /// Unmap every button for a detection grab, then ack. `false` maps them again.
    #[cfg(target_os = "linux")]
    SetCaptureOmit(bool, Sender<()>),
    Shutdown,
}

/// Capture-omit callback installed with `sqyre_capture::set_overlay_omit_hook`.
pub(crate) type OmitHook = Arc<dyn Fn(bool) + Send + Sync>;

/// Omit hook for hosts that hide their own surfaces: send
/// [`HostCmd::SetCaptureOmit`] and wait briefly for the host thread's ack.
#[cfg(target_os = "linux")]
pub(crate) fn ack_omit_hook(cmd_tx: Sender<HostCmd>) -> OmitHook {
    Arc::new(move |omit| {
        let (ack_tx, ack_rx) = mpsc::channel();
        if cmd_tx.send(HostCmd::SetCaptureOmit(omit, ack_tx)).is_err() {
            return;
        }
        let _ = ack_rx.recv_timeout(Duration::from_millis(500));
    })
}

/// Which native button host runs the overlay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostBackend {
    #[cfg(target_os = "linux")]
    X11,
    #[cfg(target_os = "linux")]
    LayerShell,
    #[cfg(target_os = "windows")]
    Win32,
}

impl HostBackend {
    /// Name for diagnostics.
    pub(crate) fn name(self) -> &'static str {
        match self {
            #[cfg(target_os = "linux")]
            Self::X11 => "X11",
            #[cfg(target_os = "linux")]
            Self::LayerShell => "layer-shell",
            #[cfg(target_os = "windows")]
            Self::Win32 => "Win32",
        }
    }

    /// Log prefix suffix: `overlay-<tag>: …`.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            #[cfg(target_os = "linux")]
            Self::X11 => "x11",
            #[cfg(target_os = "linux")]
            Self::LayerShell => "wl",
            #[cfg(target_os = "windows")]
            Self::Win32 => "win",
        }
    }
}

/// Failure starting an overlay button host.
///
/// Not `Clone`/`Eq`: it keeps the `io::Error` from the thread spawn as its source.
#[derive(Debug, Error)]
pub(crate) enum HostStartError {
    #[error("spawn {} overlay thread", backend.name())]
    Spawn {
        backend: HostBackend,
        #[source]
        source: std::io::Error,
    },
}

/// Owns one button host thread. Clicks enqueue into [`HostQueues::pending`]
/// on that thread, without waiting for an egui frame.
pub(crate) struct HostHandle {
    cmd_tx: Sender<HostCmd>,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
    backend: HostBackend,
}

impl HostHandle {
    /// Spawn `body` on a named thread, then install the hook `omit_hook` builds
    /// from the command sender.
    pub(crate) fn spawn<F>(
        backend: HostBackend,
        thread_name: &str,
        queues: HostQueues,
        omit_hook: impl FnOnce(Sender<HostCmd>) -> OmitHook,
        body: F,
    ) -> Result<Self, HostStartError>
    where
        F: FnOnce(Receiver<HostCmd>, HostQueues, Arc<AtomicBool>) + Send + 'static,
    {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let join = thread::Builder::new()
            .name(thread_name.into())
            .spawn(move || body(cmd_rx, queues, stop_t))
            .map_err(|source| HostStartError::Spawn { backend, source })?;
        let hook = omit_hook(cmd_tx.clone());
        sqyre_capture::set_overlay_omit_hook(Some(hook));
        Ok(Self {
            cmd_tx,
            stop,
            join: Mutex::new(Some(join)),
            backend,
        })
    }

    pub(crate) fn backend(&self) -> HostBackend {
        self.backend
    }

    fn send(&self, cmd: HostCmd) -> bool {
        self.cmd_tx.send(cmd).is_ok()
    }

    pub(crate) fn set_buttons(&self, buttons: Vec<OverlayButtonSpec>) {
        self.send(HostCmd::SetButtons(buttons));
    }

    pub(crate) fn set_relocate_mode(&self, enabled: bool) {
        self.send(HostCmd::SetRelocateMode(enabled));
    }

    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    pub(crate) fn set_relocate_keep_above(&self, enabled: bool) {
        self.send(HostCmd::SetRelocateKeepAbove(enabled));
    }

    pub(crate) fn set_visibility_map(&self, map: Arc<Mutex<HashMap<String, bool>>>) {
        self.send(HostCmd::SetVisibilityMap(map));
    }

    pub(crate) fn set_wake(&self, ctx: EguiContext) {
        self.send(HostCmd::SetWake(ctx));
    }

    pub(crate) fn set_hub_fan_dismiss(&self, enabled: bool) {
        self.send(HostCmd::SetHubFanDismiss(enabled));
    }

    pub(crate) fn set_hub_fan(&self, expanded: bool, snap: bool) {
        self.send(HostCmd::SetHubFan { expanded, snap });
    }

    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    /// Returns false when the host thread is gone.
    pub(crate) fn show_chooser(&self, spec: HotkeyChooserSpec) -> bool {
        self.send(HostCmd::ShowChooser(spec))
    }

    #[cfg_attr(
        target_os = "windows",
        expect(dead_code, reason = "Windows MacroOverlay does not send it yet")
    )]
    pub(crate) fn hide_chooser(&self) {
        self.send(HostCmd::HideChooser);
    }

    /// Stop the thread and drop the capture-omit hook.
    ///
    /// Display close or window teardown under a busy game can stall for
    /// seconds, so on process exit the thread is abandoned instead of joined.
    pub(crate) fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        self.send(HostCmd::Shutdown);
        sqyre_capture::set_overlay_omit_hook(None);
        if let Some(join) = self.join.lock().take() {
            if sqyre_ports::process_exiting() {
                sqyre_ports::note(&format!(
                    "overlay-{}: shutdown abandon join",
                    self.backend.tag()
                ));
                std::mem::forget(join);
            } else {
                let _ = join.join();
            }
        }
    }
}

impl Drop for HostHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}
