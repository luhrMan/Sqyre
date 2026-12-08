//! Native Wayland layer-shell overlay buttons on a dedicated event thread.

use crate::host_common::{OverlayButtonMove, OverlayButtonSpec};
use crate::hub_fan::HubFanState;
use crate::linux_host::{HotkeyChooserResult, HotkeyChooserSpec};
use crate::raster::{self, ButtonPaint};
use egui::Context as EguiContext;
use parking_lot::Mutex;
use sqyre_capture::{
    attach_argb_pixels, output_desktop_rect, set_overlay_omit_hook, LayerShellConn, OutputGeom,
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use thiserror::Error;
use wayland_client::protocol::{wl_pointer, wl_surface};
use wayland_client::Proxy;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

mod host_loop;

enum HostCmd {
    SetButtons(Vec<OverlayButtonSpec>),
    SetRelocateMode(bool),
    SetRelocateKeepAbove(bool),
    SetVisibilityMap(Arc<Mutex<HashMap<String, bool>>>),
    SetWake(EguiContext),
    SetHubFanDismiss(bool),
    SetHubFan { expanded: bool, snap: bool },
    ShowChooser(HotkeyChooserSpec),
    HideChooser,
    SetCaptureOmit(bool, Sender<()>),
    Shutdown,
}

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OverlayError {
    #[error("spawn wayland overlay thread: {0}")]
    ThreadSpawn(String),
    #[error("wayland overlay: {0}")]
    Wayland(String),
}

/// Owns the layer-shell overlay thread.
pub struct LayerButtonHost {
    cmd_tx: Sender<HostCmd>,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl LayerButtonHost {
    #[expect(
        clippy::too_many_arguments,
        reason = "host owns macro, move, chooser, and context queues plus stop flags"
    )]
    pub fn start(
        pending: Arc<Mutex<Vec<String>>>,
        pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
        running_macro: Arc<Mutex<Option<String>>>,
        pending_chooser: Arc<Mutex<Option<HotkeyChooserResult>>>,
        pending_context: Arc<Mutex<Vec<crate::OverlayButtonContextAction>>>,
        visibility: Arc<Mutex<HashMap<String, bool>>>,
        run_stop: Arc<Mutex<sqyre_hotkeys::StopFlag>>,
        press_stops: Arc<AtomicBool>,
    ) -> Result<Self, OverlayError> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stop_t = Arc::clone(&stop);
        let join = thread::Builder::new()
            .name("sqyre-wl-overlay".into())
            .spawn(move || {
                host_loop::host_loop(
                    cmd_rx,
                    pending,
                    pending_moves,
                    running_macro,
                    pending_chooser,
                    pending_context,
                    visibility,
                    stop_t,
                    run_stop,
                    press_stops,
                );
            })
            .map_err(|e| OverlayError::ThreadSpawn(e.to_string()))?;
        let hook_tx = cmd_tx.clone();
        set_overlay_omit_hook(Some(Arc::new(move |omit| {
            let (ack_tx, ack_rx) = mpsc::channel();
            if hook_tx.send(HostCmd::SetCaptureOmit(omit, ack_tx)).is_err() {
                return;
            }
            let _ = ack_rx.recv_timeout(Duration::from_millis(500));
        })));
        Ok(Self {
            cmd_tx,
            stop,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn set_buttons(&self, buttons: Vec<OverlayButtonSpec>) {
        let _ = self.cmd_tx.send(HostCmd::SetButtons(buttons));
    }
    pub fn set_relocate_mode(&self, enabled: bool) {
        let _ = self.cmd_tx.send(HostCmd::SetRelocateMode(enabled));
    }
    pub fn set_relocate_keep_above(&self, enabled: bool) {
        let _ = self.cmd_tx.send(HostCmd::SetRelocateKeepAbove(enabled));
    }
    pub fn set_visibility_map(&self, map: Arc<Mutex<HashMap<String, bool>>>) {
        let _ = self.cmd_tx.send(HostCmd::SetVisibilityMap(map));
    }
    pub fn set_wake(&self, ctx: EguiContext) {
        let _ = self.cmd_tx.send(HostCmd::SetWake(ctx));
    }
    pub fn set_hub_fan_dismiss(&self, enabled: bool) {
        let _ = self.cmd_tx.send(HostCmd::SetHubFanDismiss(enabled));
    }
    pub fn set_hub_fan(&self, expanded: bool, snap: bool) {
        let _ = self.cmd_tx.send(HostCmd::SetHubFan { expanded, snap });
    }
    pub fn show_chooser(&self, spec: HotkeyChooserSpec) -> bool {
        self.cmd_tx.send(HostCmd::ShowChooser(spec)).is_ok()
    }
    pub fn hide_chooser(&self) {
        let _ = self.cmd_tx.send(HostCmd::HideChooser);
    }
    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(HostCmd::Shutdown);
        set_overlay_omit_hook(None);
        if let Some(join) = self.join.lock().take() {
            let _ = join.join();
        }
    }
}

impl Drop for LayerButtonHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

struct LiveButton {
    id: String,
    spec: OverlayButtonSpec,
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    mapped: bool,
    hovered: bool,
}

struct TipSurface {
    for_id: String,
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
}

struct ChooserSurface {
    spec: HotkeyChooserSpec,
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    row_h: i32,
    title_h: i32,
    w: i32,
    h: i32,
}

struct HostState {
    conn: LayerShellConn,
    pointer: Option<wl_pointer::WlPointer>,
    buttons: HashMap<String, LiveButton>,
    /// wl_surface id → button id
    surface_to_button: HashMap<u32, String>,
    tip: Option<TipSurface>,
    chooser: Option<ChooserSurface>,
    visibility: Arc<Mutex<HashMap<String, bool>>>,
    pending: Arc<Mutex<Vec<String>>>,
    pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
    running_macro: Arc<Mutex<Option<String>>>,
    pending_chooser: Arc<Mutex<Option<HotkeyChooserResult>>>,
    #[expect(
        dead_code,
        reason = "context menu enqueue wired with right-click seat events"
    )]
    pending_context: Arc<Mutex<Vec<crate::OverlayButtonContextAction>>>,
    run_stop: Arc<Mutex<sqyre_hotkeys::StopFlag>>,
    press_stops: Arc<AtomicBool>,
    wake: Option<EguiContext>,
    relocate_mode: bool,
    relocate_keep_above: bool,
    hub_fan: HubFanState,
    hub_fan_dismiss: bool,
    capture_omit: bool,
    /// Button id armed for left release fire.
    armed_id: Option<String>,
    drag_id: Option<String>,
    drag_off: (i32, i32),
    last_ptr: (i32, i32),
    outputs: Vec<OutputGeom>,
}

fn rgba_to_wayland_argb(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    out
}

/// Premultiplied Wayland ARGB8888 pixels with their own dimensions — which
/// need not match the surface buffer (see [`attach_face`]).
struct ArgbImage<'a> {
    w: u32,
    h: u32,
    data: &'a [u8],
}

fn paint_button_pixels(spec: &OverlayButtonSpec, hovered: bool, busy: bool) -> (u32, u32, Vec<u8>) {
    let paint = ButtonPaint::from_face(&spec.face, hovered, busy, 0.0);
    let w = paint.w;
    let h = paint.h;
    let rgba = raster::rasterize_argb(&paint);
    (w, h, rgba_to_wayland_argb(&rgba))
}

/// Attach `pixels` to a `logical_w`×`logical_h` surface on `geom`.
///
/// The buffer is `logical × scale`. Faces and popups are painted at desktop
/// size, which on COSMIC HiDPI is already physical (`logical × scale`) and
/// elsewhere is the logical size — so resample from the image's real
/// dimensions, never assume it is logical-sized.
fn attach_face(
    conn: &mut LayerShellConn,
    surface: &wl_surface::WlSurface,
    geom: &OutputGeom,
    logical_w: u32,
    logical_h: u32,
    pixels: ArgbImage<'_>,
) -> Result<(), OverlayError> {
    let scale = geom.scale.max(1);
    let buf_w = (logical_w as i32).saturating_mul(scale).max(1);
    let buf_h = (logical_h as i32).saturating_mul(scale).max(1);
    let scaled = resample_argb_nn(&pixels, buf_w as u32, buf_h as u32);
    let shm = conn
        .state
        .shm
        .clone()
        .ok_or_else(|| OverlayError::Wayland("shm gone".into()))?;
    let qh = conn.queue.handle();
    let attached = attach_argb_pixels(surface, &shm, &qh, buf_w, buf_h, scale, &scaled)
        .ok_or_else(|| OverlayError::Wayland("attach failed".into()))?;
    let _ = conn.roundtrip();
    attached.destroy();
    Ok(())
}

/// Nearest-neighbor resample of `src` to `dw`×`dh`; a straight copy when the
/// sizes already match. Out-of-range source pixels stay transparent.
fn resample_argb_nn(src: &ArgbImage<'_>, dw: u32, dh: u32) -> Vec<u8> {
    if src.w == dw && src.h == dh && src.data.len() == (dw * dh * 4) as usize {
        return src.data.to_vec();
    }
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    if src.w == 0 || src.h == 0 {
        return out;
    }
    for y in 0..dh {
        let sy = (u64::from(y) * u64::from(src.h) / u64::from(dh)) as u32;
        for x in 0..dw {
            let sx = (u64::from(x) * u64::from(src.w) / u64::from(dw)) as u32;
            let si = ((sy * src.w + sx) * 4) as usize;
            let di = ((y * dw + x) * 4) as usize;
            if let Some(px) = src.data.get(si..si + 4) {
                out[di..di + 4].copy_from_slice(px);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One distinct pixel per position so misplaced rows show up.
    fn ramp(w: u32, h: u32) -> Vec<u8> {
        (0..w * h)
            .flat_map(|i| [i as u8, (i >> 8) as u8, 0, 255])
            .collect()
    }

    #[test]
    fn physical_image_on_hidpi_buffer_is_copied_unchanged() {
        // COSMIC scale 2: a 40px physical face on a 20×20 logical surface.
        let data = ramp(40, 40);
        let image = ArgbImage {
            w: 40,
            h: 40,
            data: &data,
        };
        assert_eq!(resample_argb_nn(&image, 40, 40), data);
    }

    #[test]
    fn logical_image_is_upscaled_row_aligned() {
        let data = ramp(3, 2);
        let image = ArgbImage {
            w: 3,
            h: 2,
            data: &data,
        };
        let out = resample_argb_nn(&image, 6, 4);
        for y in 0..4u32 {
            for x in 0..6u32 {
                let di = ((y * 6 + x) * 4) as usize;
                let si = (((y / 2) * 3 + x / 2) * 4) as usize;
                assert_eq!(out[di..di + 4], data[si..si + 4], "pixel ({x},{y})");
            }
        }
    }
}
