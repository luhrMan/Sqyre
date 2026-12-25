//! The Wayland [`MarkSurface`]: click-through wlr-layer-shell overlay surfaces
//! filled with the stroke color, one per rectangle.

use super::layer_surface::{attach_argb_pixels, output_desktop_rect, LayerShellConn, OutputGeom};
use crate::marks::MarkSurface;
use crate::outline_geometry::{STROKE_B, STROKE_G, STROKE_R};
use crate::CaptureError;
use sqyre_ports::diag::cap_log;
use sqyre_ports::diag::event_log;
use sqyre_ports::DesktopRect;
use wayland_client::protocol::wl_surface;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

struct LayerMark {
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    output_name: u32,
    /// Where it is, `None` while parked.
    placed: Option<DesktopRect>,
}

pub struct LayerMarkSurface {
    conn: LayerShellConn,
    marks: Vec<LayerMark>,
    shown: usize,
    monitor_rects: Vec<DesktopRect>,
}

// SAFETY: `conn` and the surface proxies are owned exclusively by this value;
// only `&mut self` methods and `Drop` touch them.
unsafe impl Send for LayerMarkSurface {}

impl LayerMarkSurface {
    /// Connect and create `count` parked surfaces up front.
    pub fn open(count: usize) -> Result<Self, CaptureError> {
        let conn = LayerShellConn::connect()?;
        let outputs = conn.outputs();
        if outputs.is_empty() {
            return Err(CaptureError::Message("no wl_output for marks".into()));
        }
        let cosmic = crate::cosmic_desktop_session();
        let monitor_rects: Vec<DesktopRect> = outputs
            .iter()
            .map(|o| output_desktop_rect(o.x, o.y, o.width, o.height, o.scale, cosmic))
            .collect();
        let mut surface = Self {
            conn,
            marks: Vec::new(),
            shown: 0,
            monitor_rects,
        };
        surface.grow(count)?;
        surface.conn.flush();
        event_log(
            "SQYRE_OUTLINE",
            &[
                ("input", "passthrough"),
                ("backend", "wayland-layer-shell"),
                ("outputs", &surface.monitor_rects.len().to_string()),
            ],
        );
        Ok(surface)
    }

    /// The first output, where parked surfaces wait.
    fn primary(&self) -> Result<OutputGeom, CaptureError> {
        self.conn
            .outputs()
            .into_iter()
            .next()
            .ok_or_else(|| CaptureError::Message("no wl_output for marks".into()))
    }

    /// Create parked surfaces until there are `count`.
    fn grow(&mut self, count: usize) -> Result<(), CaptureError> {
        while self.marks.len() < count {
            let primary = self.primary()?;
            let (surface, layer) = new_layer(&mut self.conn, &primary)?;
            let mut mark = LayerMark {
                surface,
                layer,
                output_name: primary.name,
                placed: Some(DesktopRect::default()),
            };
            place(&mut self.conn, &mut mark, None)?;
            self.marks.push(mark);
        }
        Ok(())
    }

    pub fn input_passthrough(&self) -> bool {
        true
    }

    pub fn has_separate_pointer_conn(&self) -> bool {
        false
    }

    /// The portal's cursor: X11 cannot see the pointer over native windows.
    pub fn query_pointer(&self) -> Option<(i32, i32, bool)> {
        crate::portal_cursor_position().map(|(x, y)| (x, y, true))
    }

    /// The outputs' bounding size (for diag).
    pub fn root_size(&self) -> Option<(i32, i32)> {
        let right = self.monitor_rects.iter().map(|r| r.right()).max()?;
        let bottom = self.monitor_rects.iter().map(|r| r.bottom()).max()?;
        (right > 0 && bottom > 0).then_some((right, bottom))
    }

    /// The outputs, cached at open.
    pub fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.monitor_rects.clone()
    }
}

impl MarkSurface for LayerMarkSurface {
    fn set_rects(&mut self, rects: &[DesktopRect]) {
        if rects.is_empty() && self.shown == 0 {
            return;
        }
        if let Err(e) = self.grow(rects.len()) {
            cap_log("OUTLINE", "layer", &format!("grow: {e}"));
        }
        let count = rects.len().min(self.marks.len());
        for (mark, rect) in self.marks.iter_mut().zip(rects) {
            if mark.placed != Some(*rect) {
                if let Err(e) = place(&mut self.conn, mark, Some(*rect)) {
                    cap_log("OUTLINE", "layer", &format!("place: {e}"));
                }
            }
        }
        for mark in left_over(&mut self.marks, count, self.shown) {
            if let Err(e) = place(&mut self.conn, mark, None) {
                cap_log("OUTLINE", "layer", &format!("park: {e}"));
            }
        }
        let _ = self.conn.roundtrip();
        self.conn.flush();
        self.shown = count;
    }

    fn backend(&self) -> &'static str {
        "wayland-layer-shell"
    }
}

impl Drop for LayerMarkSurface {
    fn drop(&mut self) {
        for mark in &self.marks {
            mark.layer.destroy();
            mark.surface.destroy();
        }
        self.conn.flush();
    }
}

/// The marks to park: those of the `shown` first ones that the `count`
/// rectangles do not use. None when there are more rectangles than before.
fn left_over<T>(marks: &mut [T], count: usize, shown: usize) -> impl Iterator<Item = &mut T> {
    marks.iter_mut().take(shown).skip(count)
}

/// A click-through overlay layer surface on `output`.
fn new_layer(
    conn: &mut LayerShellConn,
    output: &OutputGeom,
) -> Result<
    (
        wl_surface::WlSurface,
        zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    ),
    CaptureError,
> {
    let (surface, layer) = conn.create_overlay_surface(
        &output.output,
        "sqyre-mark",
        zwlr_layer_surface_v1::KeyboardInteractivity::None,
    )?;
    conn.set_input_empty(&surface)?;
    Ok((surface, layer))
}

/// Put `mark` at `rect` (moving it to the output under it), or park it: one
/// pixel at the first output's origin, since a layer surface cannot leave
/// its output.
fn place(
    conn: &mut LayerShellConn,
    mark: &mut LayerMark,
    rect: Option<DesktopRect>,
) -> Result<(), CaptureError> {
    let (geom, at) = match rect {
        Some(rect) => {
            let geom = conn
                .overlapping_output(rect)
                .or_else(|| conn.outputs().into_iter().next())
                .ok_or_else(|| CaptureError::Message("no output for mark".into()))?;
            (geom, rect)
        }
        None => {
            let geom = conn
                .outputs()
                .into_iter()
                .next()
                .ok_or_else(|| CaptureError::Message("no output for mark".into()))?;
            let park = DesktopRect {
                x: geom.x,
                y: geom.y,
                w: 1,
                h: 1,
            };
            (geom, park)
        }
    };
    if mark.output_name != geom.name {
        // A layer surface is bound to its output: make a new one there.
        mark.layer.destroy();
        mark.surface.destroy();
        let (surface, layer) = new_layer(conn, &geom)?;
        mark.surface = surface;
        mark.layer = layer;
        mark.output_name = geom.name;
    }
    let (lw, lh) = LayerShellConn::position_layer(&mark.layer, at, &geom);
    conn.state.configure_serial = None;
    conn.state.layer_closed = false;
    mark.surface.commit();
    if !conn.wait_configure(8) {
        return Err(CaptureError::Message("mark configure timed out".into()));
    }
    let Some(serial) = conn.state.configure_serial.take() else {
        return Err(CaptureError::Message(
            "mark missing configure serial".into(),
        ));
    };
    mark.layer.ack_configure(serial);
    paint(conn, &mark.surface, &geom, lw, lh)?;
    mark.placed = rect;
    Ok(())
}

fn paint(
    conn: &mut LayerShellConn,
    surface: &wl_surface::WlSurface,
    geom: &OutputGeom,
    logical_w: u32,
    logical_h: u32,
) -> Result<(), CaptureError> {
    let scale = geom.scale.max(1);
    let buf_w = (logical_w as i32).saturating_mul(scale).max(1);
    let buf_h = (logical_h as i32).saturating_mul(scale).max(1);
    let pixels = solid_argb(buf_w as usize, buf_h as usize);
    let shm = conn
        .state
        .globals
        .shm
        .clone()
        .ok_or_else(|| CaptureError::Message("shm gone".into()))?;
    let qh = conn.queue.handle();
    let Some(attached) = attach_argb_pixels(surface, &shm, &qh, buf_w, buf_h, scale, &pixels)
    else {
        return Err(CaptureError::Message("mark shm attach failed".into()));
    };
    // The buffer stays attached until the next attach; drop the pool after the ack.
    let _ = conn.roundtrip();
    attached.destroy();
    Ok(())
}

fn solid_argb(w: usize, h: usize) -> Vec<u8> {
    let mut out = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    for px in out.as_chunks_mut::<4>().0 {
        // wl_shm Argb8888 LE: B, G, R, A
        px[0] = STROKE_B;
        px[1] = STROKE_G;
        px[2] = STROKE_R;
        px[3] = 255;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::left_over;

    #[test]
    fn only_marks_no_longer_used_are_parked() {
        for (count, shown, parked) in [
            (1, 0, vec![]),
            (4, 1, vec![]),
            (2, 2, vec![]),
            (1, 3, vec![1, 2]),
            (0, 4, vec![0, 1, 2, 3]),
        ] {
            let mut marks = [0, 1, 2, 3];
            let left: Vec<i32> = left_over(&mut marks, count, shown).map(|m| *m).collect();
            assert_eq!(left, parked, "{count} marks after {shown}");
        }
    }
}
