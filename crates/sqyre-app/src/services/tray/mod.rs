//! System tray: Focus window / Hide application (checkable) / Quit (GSR-style).
//!
//! The title-bar close button quits Sqyre. Hide the window from the tray menu only.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
mod unsupported;
#[cfg(not(any(target_os = "linux", target_os = "windows")))]
use unsupported as platform;
#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
use win as platform;

use egui::Context;

use egui::ViewportCommand;
use std::sync::atomic::{AtomicBool, Ordering};

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(
        dead_code,
        reason = "no system tray on this platform, so nothing sends commands"
    )
)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayCommand {
    /// Show and focus the main window.
    Focus,
    /// Flip between hidden and shown (the checkable Hide item).
    ToggleHidden,
    Quit,
}

/// The tray menu, top to bottom; `None` is a separator. Every backend builds
/// its menu from this.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(dead_code, reason = "no system tray on this platform")
)]
const MENU: [Option<TrayCommand>; 4] = [
    Some(TrayCommand::Focus),
    Some(TrayCommand::ToggleHidden),
    None,
    Some(TrayCommand::Quit),
];

#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(dead_code, reason = "no system tray on this platform")
)]
impl TrayCommand {
    fn label(self) -> &'static str {
        match self {
            Self::Focus => "Focus window",
            Self::ToggleHidden => "Hide application",
            Self::Quit => "Quit",
        }
    }
}

/// What a backend holds onto: where menu clicks go and the shared hidden flag.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(dead_code, reason = "no system tray on this platform")
)]
struct BackendLink {
    cmd_tx: Sender<TrayCommand>,
    wake: Context,
    /// [`SystemTray::application_hidden`]; the UI thread owns writes.
    hidden: Arc<AtomicBool>,
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(dead_code, reason = "no system tray on this platform")
)]
impl BackendLink {
    fn send(&self, cmd: TrayCommand) {
        if self.cmd_tx.send(cmd).is_ok() {
            self.wake.request_repaint();
        }
    }

    fn hidden(&self) -> bool {
        self.hidden.load(Ordering::SeqCst)
    }
}

/// Retains the OS tray icon for the process lifetime.
pub struct SystemTray {
    cmd_rx: Option<Receiver<TrayCommand>>,
    wake_poller: Mutex<Option<(Arc<AtomicBool>, JoinHandle<()>)>>,

    root_window: Option<Arc<winit::window::Window>>,

    /// Whether the main window is hidden. The one copy: tray backends read it
    /// for the Hide check mark and left-click, every hide / show writes it.
    application_hidden: Arc<AtomicBool>,
    /// The OS tray icon; `None` when installing failed.
    backend: Option<platform::Backend>,
}

impl SystemTray {
    /// Install the tray. Failures are logged; the UI keeps running.
    pub fn install(ctx: Context, root_window: Option<Arc<winit::window::Window>>) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let application_hidden = Arc::new(AtomicBool::new(false));
        let link = BackendLink {
            cmd_tx,
            wake: ctx,
            hidden: Arc::clone(&application_hidden),
        };
        match platform::Backend::install(link) {
            Ok(backend) => Self {
                cmd_rx: Some(cmd_rx),
                wake_poller: Mutex::new(None),
                root_window,
                application_hidden,
                backend: Some(backend),
            },
            Err(err) => {
                sqyre_ui::host::log::warn(format_args!("system tray unavailable: {err}"));
                Self::inactive()
            }
        }
    }

    /// True after the user hid Sqyre from the tray menu.
    pub fn application_hidden(&self) -> bool {
        self.application_hidden.load(Ordering::SeqCst)
    }

    /// True when a tray icon was installed (close-to-tray needs a way back).
    #[cfg(any(not(target_os = "android"), feature = "native-runtime"))]
    pub fn is_active(&self) -> bool {
        self.backend.is_some()
    }

    /// Hide the app into the tray exactly like the Hide menu item.
    #[cfg(feature = "native-runtime")]
    pub fn hide(&self, ctx: &Context, frame: &eframe::Frame) {
        let window = frame.winit_window().or(self.root_window.as_ref());
        self.set_visible(ctx, window, false);
    }

    /// Hide into the tray before the first frame (start-minimized preference);
    /// no-op when no tray icon was installed.
    #[cfg(not(target_os = "android"))]
    pub fn hide_at_start(&self, ctx: &Context) {
        if !self.is_active() {
            return;
        }
        self.set_visible(ctx, self.root_window.as_ref(), false);
    }

    /// Root winit window (for immediate unmap on quit).
    #[cfg(feature = "native-runtime")]
    pub fn root_window(&self) -> Option<&Arc<winit::window::Window>> {
        self.root_window.as_ref()
    }

    /// Map/unmap the root window the same way as the tray Hide/Show path.
    ///
    /// Recording hide must call this (not only `ViewportCommand::Visible`) —
    /// on XWayland, viewport cmds alone can leave the window unmapped after
    /// search-area / point recording finishes, which looks like a freeze.
    pub fn set_root_visible(&self, ctx: &Context, visible: bool) {
        set_application_visible(ctx, self.root_window.as_ref(), visible);
    }

    /// Show and focus the main window (overlay context menu, quick-access hub eye).
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub fn show(&self, ctx: &Context) {
        self.set_visible(ctx, self.root_window.as_ref(), true);
    }

    /// Toggle main-window visibility like the tray Hide/Show item (hub eye).
    #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
    pub fn toggle_visible(&self, ctx: &Context) {
        let show = self.application_hidden();
        self.set_visible(ctx, self.root_window.as_ref(), show);
        #[cfg(feature = "native-runtime")]
        sqyre_ports::event_log(
            "SQYRE_TRAY",
            &[("visible", if show { "yes" } else { "no" }), ("via", "hub")],
        );
    }

    /// Apply tray menu actions on the egui/UI thread (`App::logic`, including while hidden).
    pub fn poll_commands(&self, ctx: &Context, frame: &eframe::Frame) {
        let window = frame.winit_window().or(self.root_window.as_ref());
        self.apply_commands(ctx, window);
    }

    fn apply_commands(&self, ctx: &Context, window: Option<&Arc<winit::window::Window>>) {
        let Some(rx) = &self.cmd_rx else {
            return;
        };
        loop {
            match rx.try_recv() {
                Ok(cmd @ (TrayCommand::Focus | TrayCommand::ToggleHidden)) => {
                    let visible = cmd == TrayCommand::Focus || self.application_hidden();
                    self.set_visible(ctx, window, visible);
                    #[cfg(feature = "native-runtime")]
                    sqyre_ports::event_log(
                        "SQYRE_TRAY",
                        &[("visible", if visible { "yes" } else { "no" })],
                    );
                }
                Ok(TrayCommand::Quit) => {
                    // Close first (and wake the loop); stop the poller after so a
                    // tray-hidden quit cannot stall waiting for another repaint.
                    quit_app(ctx, window);
                    self.stop_wake_poller();
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    /// Show or hide the main window and record it, so the tray's check mark
    /// and left-click agree however the window was hidden (tray, close button,
    /// start minimized, hub eye).
    fn set_visible(
        &self,
        ctx: &Context,
        window: Option<&Arc<winit::window::Window>>,
        visible: bool,
    ) {
        set_application_visible(ctx, window, visible);
        self.application_hidden.store(!visible, Ordering::SeqCst);
        if visible {
            self.stop_wake_poller();
        } else {
            self.start_wake_poller(ctx);
        }
        self.sync_menu();
    }

    /// Repaint the tray menu's Hide check mark from [`Self::application_hidden`].
    fn sync_menu(&self) {
        if let Some(backend) = &self.backend {
            backend.sync_hidden(self.application_hidden());
        }
    }

    fn inactive() -> Self {
        Self {
            cmd_rx: None,
            wake_poller: Mutex::new(None),

            root_window: None,

            application_hidden: Arc::default(),
            backend: None,
        }
    }

    /// While tray-hidden, egui may not paint; keep `App::logic` alive for show/quit.
    fn start_wake_poller(&self, ctx: &Context) {
        let mut poller = self.wake_poller.lock().expect("tray wake lock");
        if poller.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        let wake = ctx.clone();
        let stop_flag = Arc::clone(&stop);
        let join = thread::spawn(move || {
            while !stop_flag.load(Ordering::Relaxed) {
                wake.request_repaint();
                thread::sleep(Duration::from_millis(250));
            }
        });
        *poller = Some((stop, join));
    }

    fn stop_wake_poller(&self) {
        let mut poller = self.wake_poller.lock().expect("tray wake lock");
        if let Some((stop, join)) = poller.take() {
            stop.store(true, Ordering::Relaxed);
            #[cfg(feature = "native-runtime")]
            if sqyre_ports::process_exiting() {
                // Up to 250ms otherwise; process exit does not need a clean join.
                std::mem::forget(join);
                return;
            }
            let _ = join.join();
        }
    }
}

impl Default for SystemTray {
    fn default() -> Self {
        Self::inactive()
    }
}

impl Drop for SystemTray {
    fn drop(&mut self) {
        #[cfg(feature = "native-runtime")]
        sqyre_ports::mark_site("tray:drop:start");
        self.stop_wake_poller();
        drop(self.backend.take());
        #[cfg(feature = "native-runtime")]
        sqyre_ports::mark_site("tray:drop:done");
    }
}

fn show_window(ctx: &Context, window: Option<&Arc<winit::window::Window>>) {
    if let Some(win) = window {
        #[cfg(target_os = "windows")]
        win.set_minimized(false);
        win.set_visible(true);
        win.focus_window();
    }
    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(ViewportCommand::Focus);
    ctx.request_repaint();
}

fn hide_application(ctx: &Context, window: Option<&Arc<winit::window::Window>>) {
    if let Some(win) = window {
        #[cfg(target_os = "windows")]
        win.set_minimized(true);
        // Unmap. Do not resize to 1×1 / move off-screen — on sessions where
        // set_visible is ignored that left a vertical Alt-Tab skeleton.
        win.set_visible(false);
    }
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    #[cfg(feature = "native-runtime")]
    sqyre_ports::event_log("SQYRE_TRAY", &[("hide", "unmap")]);
    ctx.request_repaint();
}

fn set_application_visible(
    ctx: &Context,
    window: Option<&Arc<winit::window::Window>>,
    visible: bool,
) {
    if visible {
        show_window(ctx, window);
    } else {
        hide_application(ctx, window);
    }
}

fn quit_app(ctx: &Context, window: Option<&Arc<winit::window::Window>>) {
    #[cfg(feature = "native-runtime")]
    {
        sqyre_ports::set_process_exiting();
        sqyre_ports::mark_site("app:tray_quit");
    }
    // Hide immediately — do not map the window just to tear it down (that made
    // tray Quit flash the UI for the whole portal/wgpu shutdown).
    if let Some(win) = window {
        win.set_visible(false);
    }
    ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    ctx.send_viewport_cmd(ViewportCommand::Close);
    ctx.request_repaint();
}

/// Why installing the system tray failed.
#[derive(Debug, thiserror::Error)]
pub enum TrayError {
    /// The app SVG could not be rasterized for the tray icon.
    #[cfg_attr(
        not(any(target_os = "linux", target_os = "windows")),
        expect(dead_code, reason = "no system tray on this platform")
    )]
    #[error("rasterize tray icon from SVG")]
    Rasterize,
    #[error(transparent)]
    Platform(#[from] platform::BackendError),
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn load_tray_rgba(size: u32) -> Result<(Vec<u8>, u32, u32), TrayError> {
    sqyre_ui::assets::app_icon_rgba(size).ok_or(TrayError::Rasterize)
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    use super::*;

    /// A tray with a live command channel and no OS icon.
    fn tray_with_channel() -> (SystemTray, Sender<TrayCommand>) {
        let (tx, rx) = mpsc::channel();
        let mut tray = SystemTray::inactive();
        tray.cmd_rx = Some(rx);
        (tray, tx)
    }

    /// Hidden without the tray menu (close to tray, start minimized, hub eye):
    /// the menu's Hide toggle must show the window on the first click.
    #[test]
    fn toggle_after_hiding_elsewhere_shows_the_window() {
        let ctx = Context::default();
        let (tray, tx) = tray_with_channel();
        tray.set_visible(&ctx, None, false);
        assert!(tray.application_hidden());
        tx.send(TrayCommand::ToggleHidden).unwrap();
        tray.apply_commands(&ctx, None);
        assert!(!tray.application_hidden());
    }

    #[test]
    fn toggle_hides_a_shown_window_and_focus_shows_it() {
        let ctx = Context::default();
        let (tray, tx) = tray_with_channel();
        tx.send(TrayCommand::ToggleHidden).unwrap();
        tray.apply_commands(&ctx, None);
        assert!(tray.application_hidden());
        tx.send(TrayCommand::Focus).unwrap();
        tray.apply_commands(&ctx, None);
        assert!(!tray.application_hidden());
    }

    #[test]
    fn tray_icon_rgba_loads() {
        let (rgba, w, h) = super::load_tray_rgba(32).expect("tray svg");
        assert_eq!(w, 32);
        assert_eq!(h, 32);
        assert_eq!(rgba.len(), 32 * 32 * 4);
    }
}
