//! The Wayland [`Marks`]: click-through wlr-layer-shell overlay surfaces
//! filled with the stroke color, solid or see-through, one per rectangle.

use super::layer_surface::{attach_argb_pixels, output_desktop_rect, LayerShellConn, OutputGeom};
use crate::marks::{alpha, premultiplied_stroke, Marks};
use crate::CaptureError;
use sqyre_domain::LogType;
use sqyre_ports::diag::event_log;
use sqyre_ports::outline_geometry::MarkFill;
use sqyre_ports::DesktopRect;
use wayland_client::protocol::wl_surface;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1;

struct LayerMark {
    surface: wl_surface::WlSurface,
    layer: zwlr_layer_surface_v1::ZwlrLayerSurfaceV1,
    output_name: u32,
}

pub struct LayerMarks {
    conn: LayerShellConn,
    fill: MarkFill,
    marks: Vec<LayerMark>,
    monitor_rects: Vec<DesktopRect>,
}

// SAFETY: `conn` and the surface proxies are owned exclusively by this value;
// only `&mut self` methods and `Drop` touch them.
unsafe impl Send for LayerMarks {}

impl LayerMarks {
    /// Connect, with no surfaces yet.
    pub fn open(fill: MarkFill) -> Result<Self, CaptureError> {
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
        Ok(Self {
            conn,
            fill,
            marks: Vec::new(),
            monitor_rects,
        })
    }

    /// The first output, where parked surfaces wait.
    fn primary(&self) -> Result<OutputGeom, CaptureError> {
        self.conn
            .outputs()
            .into_iter()
            .next()
            .ok_or_else(|| CaptureError::Message("no wl_output for marks".into()))
    }
}

impl Marks for LayerMarks {
    fn add(&mut self) -> Result<(), CaptureError> {
        let primary = self.primary()?;
        let (surface, layer) = new_layer(&mut self.conn, &primary)?;
        let mut mark = LayerMark {
            surface,
            layer,
            output_name: primary.name,
        };
        place(&mut self.conn, &mut mark, None, self.fill)?;
        self.marks.push(mark);
        Ok(())
    }

    fn place(&mut self, index: usize, rect: DesktopRect) -> Result<(), CaptureError> {
        let mark = &mut self.marks[index];
        place(&mut self.conn, mark, Some(rect), self.fill)
    }

    fn park(&mut self, index: usize) -> Result<(), CaptureError> {
        place(&mut self.conn, &mut self.marks[index], None, self.fill)
    }

    fn send(&mut self, _raise: usize) {
        let _ = self.conn.roundtrip();
        self.conn.flush();
    }

    fn log_open(&self) {
        event_log(
            LogType::DesktopMarks,
            "SQYRE_OUTLINE",
            &[
                ("input", "passthrough"),
                ("backend", "wayland-layer-shell"),
                ("outputs", &self.monitor_rects.len().to_string()),
            ],
        );
    }

    fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.monitor_rects.clone()
    }

    fn backend(&self) -> &'static str {
        "wayland-layer-shell"
    }
}

impl Drop for LayerMarks {
    fn drop(&mut self) {
        for mark in &self.marks {
            mark.layer.destroy();
            mark.surface.destroy();
        }
        self.conn.flush();
    }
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
    fill: MarkFill,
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
    conn.state.layer_closed = false;
    if !conn.configure(&mark.surface, &mark.layer, 8) {
        return Err(CaptureError::Message("mark configure timed out".into()));
    }
    paint(conn, &mark.surface, &geom, (lw, lh), fill)?;
    Ok(())
}

fn paint(
    conn: &mut LayerShellConn,
    surface: &wl_surface::WlSurface,
    geom: &OutputGeom,
    (logical_w, logical_h): (u32, u32),
    fill: MarkFill,
) -> Result<(), CaptureError> {
    let scale = geom.scale.max(1);
    let buf_w = (logical_w as i32).saturating_mul(scale).max(1);
    let buf_h = (logical_h as i32).saturating_mul(scale).max(1);
    let pixels = filled_argb(buf_w as usize, buf_h as usize, alpha(fill));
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

/// `w`×`h` pixels of the stroke color at `alpha`, premultiplied as
/// `wl_shm` wants them.
fn filled_argb(w: usize, h: usize, alpha: u8) -> Vec<u8> {
    let [r, g, b] = premultiplied_stroke(alpha);
    let mut out = vec![0u8; w.saturating_mul(h).saturating_mul(4)];
    for px in out.as_chunks_mut::<4>().0 {
        // wl_shm Argb8888 LE: B, G, R, A
        *px = [b, g, r, alpha];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A see-through color must not be brighter than its opacity.
    #[test]
    fn a_wash_is_premultiplied() {
        assert_eq!(
            filled_argb(1, 1, alpha(MarkFill::Solid)),
            [0, 200, 255, 255]
        );
        assert_eq!(filled_argb(1, 1, alpha(MarkFill::Wash)), [0, 70, 90, 90]);
    }
}
