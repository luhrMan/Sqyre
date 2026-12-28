//! Native Wayland layer-shell overlay buttons on a dedicated event thread.

use crate::host::{attach_argb_pixels, output_desktop_rect, LayerShellConn, OutputGeom};
use crate::host_common::{HostQueues, OverlayButtonSpec};
use crate::host_core::{HostCore, RelocateDrag};
use crate::host_handle::{ack_omit_hook, HostBackend, HostCmd, HostHandle, HostStartError};
use crate::raster::{self, ButtonPaint};
use sqyre_ports::{CaptureSession, HeldSpan, MonitorLayout};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use wayland_client::protocol::{wl_pointer, wl_surface};
use wayland_client::Proxy;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

mod host_loop;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OverlayError {
    #[error("wayland overlay: {0}")]
    Wayland(String),
}

/// Start the layer-shell host thread.
pub fn start(
    queues: HostQueues,
    session: Arc<dyn CaptureSession>,
    monitors: Arc<dyn MonitorLayout>,
) -> Result<HostHandle, HostStartError> {
    HostHandle::spawn(
        HostBackend::LayerShell,
        "sqyre-wl-overlay",
        queues,
        ack_omit_hook,
        move |cmd_rx, queues, stop| host_loop::host_loop(cmd_rx, queues, stop, session, monitors),
    )
}

/// Layer-shell surface for one hosted button.
struct WlButton {
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    /// The surface's size, in logical pixels, as it was last placed.
    logical: (u32, u32),
}

struct TipSurface {
    for_id: String,
    /// Shown text and UI scale, so a spec change can refresh the tooltip.
    text: String,
    ui_scale: f32,
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
}

struct HostState {
    conn: LayerShellConn,
    pointer: Option<wl_pointer::WlPointer>,
    /// Buttons, shared queues, fan, and relocate / capture-omit flags.
    core: HostCore<WlButton>,
    /// Capture session a drag's pointer samples go through.
    session: Arc<dyn CaptureSession>,
    /// Keeps those samples coming while buttons are relocated.
    held_screen: Option<HeldSpan>,
    /// Monitor layout tooltip placement picks from.
    monitors: Arc<dyn MonitorLayout>,
    /// wl_surface id → button id
    surface_to_button: HashMap<u32, String>,
    tip: Option<TipSurface>,
    relocate_keep_above: bool,
    drag: Option<RelocateDrag>,
    last_ptr: (i32, i32),
    outputs: Vec<OutputGeom>,
    /// The clock the busy spinner's sweep is read from.
    started: Instant,
}

/// Where on the desktop a point of the surface at `face` is. Surfaces measure
/// in logical pixels; the desktop does too, except on COSMIC.
fn surface_to_desktop(face: (i32, i32), local: (f64, f64), scale: i32, cosmic: bool) -> (i32, i32) {
    let per_logical = if cosmic { f64::from(scale.max(1)) } else { 1.0 };
    let along = |origin: i32, local: f64| origin.saturating_add((local * per_logical) as i32);
    (along(face.0, local.0), along(face.1, local.1))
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

/// `sweep` is the busy spinner's phase, `None` for a button that is not busy.
fn paint_button_pixels(
    spec: &OverlayButtonSpec,
    hovered: bool,
    sweep: Option<f32>,
) -> (u32, u32, Vec<u8>) {
    let phase = sweep.unwrap_or(0.0);
    let paint = ButtonPaint::from_face(&spec.face, hovered, sweep.is_some(), phase);
    let w = paint.face.w;
    let h = paint.face.h;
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
        .globals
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

    #[test]
    fn a_point_on_a_button_is_that_far_from_its_corner_on_the_desktop() {
        let at = |scale, cosmic| surface_to_desktop((1894, 527), (10.5, 4.0), scale, cosmic);
        assert_eq!(at(1, false), (1904, 531));
        assert_eq!(at(2, false), (1904, 531), "a logical desktop");
        assert_eq!(at(2, true), (1915, 535), "a physical desktop at 200%");
    }

    #[test]
    fn a_busy_buttons_spinner_moves() {
        let spec = crate::host_common::tests::spec();
        let frame = |sweep| paint_button_pixels(&spec, false, sweep).2;
        assert_ne!(frame(Some(0.0)), frame(Some(0.5)));
        assert_ne!(frame(Some(0.0)), frame(None), "idle shows its icon");
    }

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
