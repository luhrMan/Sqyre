//! The system tray over ksni (Linux) and tray-icon (Windows): the
//! icon and its Focus / Hide / Quit menu. Menu picks queue on a
//! channel the app drains each frame; a pick also runs the wake
//! closure the app installed with, so it lands on a frame even while
//! the window is shown and idle (or hidden, where the shell ticks).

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

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;

use sqyre_next_ports::{Tray, TrayCommand, TrayError};

/// What a backend holds onto: where menu picks go, the app's wake
/// closure, the app's hidden state (read for the Hide check mark and
/// the left click), and the identity the icon registers under.
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(
        dead_code,
        reason = "no system tray on this platform, so nothing sends commands"
    )
)]
struct BackendLink {
    cmd_tx: Sender<TrayCommand>,
    wake: Arc<dyn Fn() + Send + Sync>,
    hidden: Arc<AtomicBool>,
    id: String,
    title: String,
}

#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    expect(dead_code, reason = "no system tray on this platform")
)]
impl BackendLink {
    fn send(&self, command: TrayCommand) {
        if self.cmd_tx.send(command).is_ok() {
            (self.wake)();
        }
    }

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
        id: &str,
        title: &str,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self, TrayError> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let hidden = Arc::new(AtomicBool::new(false));
        let link = BackendLink {
            cmd_tx,
            wake,
            hidden: Arc::clone(&hidden),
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
    fn is_active(&self) -> bool {
        true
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
}

/// The brand shield SVG, rasterized for the tray icon. The overlay's
/// tracked copy is the one source until the switch-over (this crate
/// is deleted there); the ui tree holds its own for the window icon.
#[cfg(any(target_os = "linux", target_os = "windows"))]
const APP_ICON_SVG: &[u8] = include_bytes!("../../../sqyre-next-overlay/assets/sqyre.svg");

/// Rasterize the brand icon to unpremultiplied RGBA at `size`×`size`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn load_tray_rgba(size: u32) -> Result<(Vec<u8>, u32, u32), TrayError> {
    svg_rgba(APP_ICON_SVG, size).ok_or(TrayError::Rasterize)
}

/// Rasterize an SVG to unpremultiplied RGBA fitted inside `size`×`size`.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn svg_rgba(svg: &[u8], size: u32) -> Option<(Vec<u8>, u32, u32)> {
    if size == 0 {
        return None;
    }
    let tree = resvg::usvg::Tree::from_data(svg, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(size, size)?;
    let svg_w = tree.size().width();
    let svg_h = tree.size().height();
    if svg_w <= 0.0 || svg_h <= 0.0 {
        return None;
    }
    let scale = (size as f32 / svg_w).min(size as f32 / svg_h);
    let tx = (size as f32 - svg_w * scale) * 0.5;
    let ty = (size as f32 - svg_h * scale) * 0.5;
    let transform = resvg::tiny_skia::Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let mut rgba = pixmap.take();
    unpremultiply_rgba(&mut rgba);
    Some((rgba, size, size))
}

/// tiny-skia stores premultiplied RGBA; tray backends expect straight alpha.
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn unpremultiply_rgba(rgba: &mut [u8]) {
    for px in rgba.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
        } else if a < 255 {
            let af = f32::from(a) / 255.0;
            px[0] = ((f32::from(px[0]) / af).round().clamp(0.0, 255.0)) as u8;
            px[1] = ((f32::from(px[1]) / af).round().clamp(0.0, 255.0)) as u8;
            px[2] = ((f32::from(px[2]) / af).round().clamp(0.0, 255.0)) as u8;
        }
    }
}

#[cfg(all(test, any(target_os = "linux", target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn the_tray_icon_rasterizes_at_32px() {
        let (rgba, width, height) = load_tray_rgba(32).expect("rasterize tray icon");
        assert_eq!((width, height), (32, 32));
        assert_eq!(rgba.len(), 32 * 32 * 4);
        assert!(rgba.as_chunks::<4>().0.iter().any(|p| p[3] > 0));
    }

    #[test]
    fn a_zero_size_icon_refuses() {
        assert!(load_tray_rgba(0).is_err());
    }
}
