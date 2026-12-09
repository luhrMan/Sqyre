//! System tray: Focus window / Hide application (checkable) / Quit (GSR-style).
//!
//! The title-bar close button quits Sqyre. Hide the window from the tray menu only.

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

/// Retains the OS tray icon for the process lifetime.
pub struct SystemTray {
    cmd_rx: Option<Receiver<TrayCommand>>,
    wake_poller: Mutex<Option<(Arc<AtomicBool>, JoinHandle<()>)>>,

    root_window: Option<Arc<winit::window::Window>>,

    /// Whether the main window is hidden. The one copy: tray backends read it
    /// for the Hide check mark and left-click, every hide / show writes it.
    application_hidden: Arc<AtomicBool>,
    #[cfg(target_os = "linux")]
    _handle: Option<ksni::blocking::Handle<LinuxTray>>,
    #[cfg(target_os = "windows")]
    _icon: Option<tray_icon::TrayIcon>,
    #[cfg(target_os = "windows")]
    hide_item: Option<tray_icon::menu::CheckMenuItem>,
}

impl SystemTray {
    /// Install the tray. Failures are logged; the UI keeps running.
    pub fn install(ctx: Context, root_window: Option<Arc<winit::window::Window>>) -> Self {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        match install_inner(ctx, cmd_tx, cmd_rx, root_window) {
            Ok(tray) => tray,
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
        self.cmd_rx.is_some()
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
        #[cfg(target_os = "linux")]
        if let Some(handle) = &self._handle {
            // `menu()` reads the shared flag; `update` re-publishes it.
            let _ = handle.update(|_| {});
        }
        #[cfg(target_os = "windows")]
        if let Some(item) = &self.hide_item {
            item.set_checked(self.application_hidden());
        }
    }

    fn inactive() -> Self {
        Self {
            cmd_rx: None,
            wake_poller: Mutex::new(None),

            root_window: None,

            application_hidden: Arc::default(),
            #[cfg(target_os = "linux")]
            _handle: None,
            #[cfg(target_os = "windows")]
            _icon: None,
            #[cfg(target_os = "windows")]
            hide_item: None,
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
        #[cfg(target_os = "linux")]
        {
            let t0 = std::time::Instant::now();
            if let Some(handle) = self._handle.take() {
                // ksni unregister is a sync D-Bus round-trip; abandon on process
                // exit — the connection drop cleans up the StatusNotifierItem.
                #[cfg(feature = "native-runtime")]
                if sqyre_ports::process_exiting() {
                    sqyre_ports::cap_log("TRAY", "drop", "handle=abandon");
                    std::mem::forget(handle);
                } else {
                    drop(handle);
                    sqyre_ports::cap_log(
                        "TRAY",
                        "drop",
                        &format!("handle_ms={}", t0.elapsed().as_millis()),
                    );
                }
                #[cfg(not(feature = "native-runtime"))]
                drop(handle);
            }
        }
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
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[error("rasterize tray icon from SVG")]
    Rasterize,
    /// Linux: no StatusNotifierItem host / watcher, or D-Bus failed.
    #[cfg(target_os = "linux")]
    #[error("StatusNotifierItem: {0}")]
    StatusNotifier(#[source] ksni::Error),
    /// Windows: the rasterized icon was rejected by `tray-icon`.
    #[cfg(target_os = "windows")]
    #[error("tray icon: {0}")]
    Icon(#[source] tray_icon::BadIcon),
    /// Windows: building the tray context menu failed.
    #[cfg(target_os = "windows")]
    #[error("tray menu: {0}")]
    Menu(#[source] tray_icon::menu::Error),
    /// Windows: creating the notification-area icon failed.
    #[cfg(target_os = "windows")]
    #[error("tray build: {0}")]
    Build(#[source] tray_icon::Error),
    /// Windows: the menu-event listener thread could not start.
    #[cfg(target_os = "windows")]
    #[error("tray menu thread: {0}")]
    Thread(#[source] std::io::Error),
    /// This platform has no system tray.
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    #[error("system tray not supported on this platform")]
    Unsupported,
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn load_tray_rgba(size: u32) -> Result<(Vec<u8>, u32, u32), TrayError> {
    sqyre_ui::assets::app_icon_rgba(size).ok_or(TrayError::Rasterize)
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn send_tray_command(tx: &Sender<TrayCommand>, wake: &Context, cmd: TrayCommand) {
    if tx.send(cmd).is_ok() {
        wake.request_repaint();
    }
}

#[cfg(target_os = "linux")]
fn install_inner(
    wake: Context,
    cmd_tx: Sender<TrayCommand>,
    cmd_rx: Receiver<TrayCommand>,
    root_window: Option<Arc<winit::window::Window>>,
) -> Result<SystemTray, TrayError> {
    use ksni::blocking::TrayMethods;

    let (rgba, w, h) = load_tray_rgba(32)?;
    let mut argb = rgba;
    for pixel in argb.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1); // RGBA → ARGB
    }
    let icon = ksni::Icon {
        width: w as i32,
        height: h as i32,
        data: argb,
    };

    let application_hidden = Arc::new(AtomicBool::new(false));
    let tray = LinuxTray {
        icon,
        application_hidden: Arc::clone(&application_hidden),
        cmd_tx,
        wake,
    };
    // Flatpak/Snap cannot own org.kde.StatusNotifierItem-PID-ID; use the
    // connection's unique name instead (Chromium-style). Host installs keep
    // the well-known name. Flatpak also needs talk-name=StatusNotifierWatcher.
    let sandboxed = sqyre_update::is_flatpak_install()
        || std::path::Path::new("/.flatpak-info").exists()
        || std::env::var_os("SNAP").is_some();
    let handle = tray
        .disable_dbus_name(sandboxed)
        .spawn()
        .map_err(TrayError::StatusNotifier)?;

    Ok(SystemTray {
        cmd_rx: Some(cmd_rx),
        wake_poller: Mutex::new(None),
        root_window,
        application_hidden,
        _handle: Some(handle),
    })
}

#[cfg(target_os = "linux")]
struct LinuxTray {
    icon: ksni::Icon,
    /// [`SystemTray::application_hidden`]; the UI thread owns writes.
    application_hidden: Arc<AtomicBool>,
    cmd_tx: Sender<TrayCommand>,
    wake: Context,
}

#[cfg(target_os = "linux")]
impl LinuxTray {
    fn send(&self, cmd: TrayCommand) {
        send_tray_command(&self.cmd_tx, &self.wake, cmd);
    }
}

#[cfg(target_os = "linux")]
impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        sqyre_ports::APP_ID.into()
    }

    fn title(&self) -> String {
        sqyre_ports::APP_NAME.into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: sqyre_ports::APP_NAME.into(),
            ..Default::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
        vec![
            StandardItem {
                label: "Focus window".into(),
                activate: Box::new(|this: &mut Self| this.send(TrayCommand::Focus)),
                ..Default::default()
            }
            .into(),
            CheckmarkItem {
                label: "Hide application".into(),
                checked: self.application_hidden.load(Ordering::SeqCst),
                activate: Box::new(|this: &mut Self| this.send(TrayCommand::ToggleHidden)),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                icon_name: "application-exit".into(),
                activate: Box::new(|this: &mut Self| this.send(TrayCommand::Quit)),
                ..Default::default()
            }
            .into(),
        ]
    }

    /// Left-click brings a hidden window back; a shown one is left alone.
    fn activate(&mut self, _x: i32, _y: i32) {
        if self.application_hidden.load(Ordering::SeqCst) {
            self.send(TrayCommand::Focus);
        }
    }
}

#[cfg(target_os = "windows")]
fn install_inner(
    wake: Context,
    cmd_tx: Sender<TrayCommand>,
    cmd_rx: Receiver<TrayCommand>,
    root_window: Option<Arc<winit::window::Window>>,
) -> Result<SystemTray, TrayError> {
    use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
    use tray_icon::{Icon, TrayIconBuilder};

    let (rgba, w, h) = load_tray_rgba(32)?;
    let icon = Icon::from_rgba(rgba, w, h).map_err(TrayError::Icon)?;

    let menu = Menu::new();
    let focus_item = MenuItem::new("Focus window", true, None);
    let hide_item = CheckMenuItem::new("Hide application", true, false, None);
    let quit_item = MenuItem::new("Quit", true, None);
    let focus_id = focus_item.id().clone();
    let hide_id = hide_item.id().clone();
    let quit_id = quit_item.id().clone();
    menu.append(&focus_item).map_err(TrayError::Menu)?;
    menu.append(&hide_item).map_err(TrayError::Menu)?;
    menu.append(&PredefinedMenuItem::separator())
        .map_err(TrayError::Menu)?;
    menu.append(&quit_item).map_err(TrayError::Menu)?;

    let tray_icon = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip(sqyre_ports::APP_NAME)
        .with_icon(icon)
        .build()
        .map_err(TrayError::Build)?;

    std::mem::forget(focus_item);
    std::mem::forget(quit_item);

    // CheckMenuItem is !Send on Windows (Rc): it stays on the UI thread in
    // `SystemTray` (for `set_checked`); only MenuIds move into the listener.
    let wake_thread = wake.clone();
    std::thread::Builder::new()
        .name("sqyre-tray-menu".into())
        .spawn(move || {
            let rx = MenuEvent::receiver();
            while let Ok(event) = rx.recv() {
                if event.id == focus_id {
                    send_tray_command(&cmd_tx, &wake_thread, TrayCommand::Focus);
                } else if event.id == hide_id {
                    send_tray_command(&cmd_tx, &wake_thread, TrayCommand::ToggleHidden);
                } else if event.id == quit_id {
                    send_tray_command(&cmd_tx, &wake_thread, TrayCommand::Quit);
                }
            }
        })
        .map_err(TrayError::Thread)?;

    Ok(SystemTray {
        cmd_rx: Some(cmd_rx),
        wake_poller: Mutex::new(None),
        root_window,
        application_hidden: Arc::default(),
        _icon: Some(tray_icon),
        hide_item: Some(hide_item),
    })
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn install_inner(
    _wake: Context,
    _cmd_tx: Sender<TrayCommand>,
    _cmd_rx: Receiver<TrayCommand>,
    _root_window: Option<Arc<winit::window::Window>>,
) -> Result<SystemTray, TrayError> {
    Err(TrayError::Unsupported)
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
