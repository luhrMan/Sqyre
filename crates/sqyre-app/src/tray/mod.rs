//! The system tray over ksni (Linux), tray-icon (Windows) and a status
//! bar notification (Android): the icon and its menu. Menu picks queue on a
//! channel the app drains each frame; a pick also runs the wake
//! closure the app installed with, so it lands on a frame even while
//! the window is shown and idle (or hidden, where the shell ticks).

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
use android as platform;
#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "windows")]
mod win;
#[cfg(target_os = "windows")]
use win as platform;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use sqyre_ports::{Tray, TrayCommand, TrayError};

fn backend(op: &'static str, source: impl std::error::Error + Send + Sync + 'static) -> TrayError {
    TrayError::Backend {
        op,
        source: Arc::new(source),
    }
}

/// What a backend holds onto: where menu picks go, the app's wake
/// closure, the app's hidden state (read for the Hide check mark and
/// the left click), and the identity the icon registers under.
struct BackendLink {
    cmd_tx: Sender<TrayCommand>,
    wake: Arc<dyn Fn() + Send + Sync>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    hidden: Arc<AtomicBool>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    id: String,
    title: String,
}

impl BackendLink {
    fn send(&self, command: TrayCommand) {
        if self.cmd_tx.send(command).is_ok() {
            (self.wake)();
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn hidden(&self) -> bool {
        self.hidden.load(Ordering::SeqCst)
    }
}

/// The OS tray icon, retained for the process lifetime on the UI thread.
pub struct OsTray {
    cmd_rx: Receiver<TrayCommand>,
    /// The one hidden flag: the app writes it through
    /// [`Tray::set_hidden`], the backend reads it for its menu.
    hidden: Arc<AtomicBool>,
    backend: platform::Backend,
}

impl OsTray {
    /// Register the tray icon under `id`/`title`. `wake` runs on
    /// every menu pick. On failure the caller logs and runs trayless.
    pub fn install(
        #[cfg_attr(
            target_os = "android",
            expect(unused_variables, reason = "a notification has the app's own id")
        )]
        id: &str,
        title: &str,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, TrayError> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let hidden = Arc::new(AtomicBool::new(false));
        let link = BackendLink {
            cmd_tx,
            wake,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            hidden: Arc::clone(&hidden),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            id: id.to_string(),
            title: title.to_string(),
        };
        Ok(Self {
            cmd_rx,
            hidden,
            backend: platform::Backend::install(link)?,
        })
    }
}

impl Tray for OsTray {
    fn can_hide_window(&self) -> bool {
        platform::CAN_HIDE_WINDOW
    }

    fn poll(&self) -> Vec<TrayCommand> {
        let mut commands = Vec::new();
        while let Ok(command) = self.cmd_rx.try_recv() {
            commands.push(command);
        }
        commands
    }

    fn set_hidden(&self, hidden: bool) {
        self.hidden.store(hidden, Ordering::SeqCst);
        self.backend.sync_hidden(hidden);
    }

    fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32) {
        self.backend.set_icon(rgba, width, height);
    }
}

/// The tray pixmap's side, in pixels.
#[cfg(any(target_os = "linux", target_os = "windows"))]
const TRAY_ICON_SIZE: u32 = 32;
/// The picture beside the notification's text, 64 dp on a dense screen.
#[cfg(target_os = "android")]
const TRAY_ICON_SIZE: u32 = 192;

/// The app icon as unpremultiplied RGBA at [`TRAY_ICON_SIZE`].
pub(crate) fn load_tray_rgba(accent: sqyre_theme::Color) -> Result<(Vec<u8>, u32, u32), TrayError> {
    sqyre_theme::app_icon::app_icon_rgba(TRAY_ICON_SIZE, accent).ok_or(TrayError::Rasterize)
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn the_tray_icon_rasterizes_at_32px() {
        let (rgba, width, height) =
            load_tray_rgba(sqyre_theme::BRAND_GOLD).expect("rasterize tray icon");
        assert_eq!((width, height), (TRAY_ICON_SIZE, TRAY_ICON_SIZE));
        assert_eq!(rgba.len(), (TRAY_ICON_SIZE * TRAY_ICON_SIZE * 4) as usize);
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn the_tray_icon_takes_the_accent() {
        let (gold, _, _) = load_tray_rgba(sqyre_theme::BRAND_GOLD).expect("gold tray icon");
        let (blue, _, _) =
            load_tray_rgba(sqyre_theme::Color::rgb(40, 90, 230)).expect("blue tray icon");
        assert_ne!(gold, blue);
    }
}
