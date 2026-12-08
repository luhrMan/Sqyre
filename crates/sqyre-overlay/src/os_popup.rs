//! Shared placement for OS-composited overlay popups (tips, chooser, context menus).
//!
//! Hosts draw these outside egui; keep every popup fully inside the monitor that
//! contains the anchor so edge-docked buttons never clip. Future OS menus should
//! call [`place_cursor_popup`] (or [`clamp_popup_origin`] with an explicit monitor)
//! instead of inventing per-host math.

use sqyre_persist::{DEFAULT_OVERLAY_FALLBACK_SCREEN_H, DEFAULT_OVERLAY_FALLBACK_SCREEN_W};

/// Gap between an overlay button and its tip.
///
/// Shared spacing tokens removed; this overlay-local gap is explicit.
pub const TIP_GAP_PX: i32 = 6;

/// Desktop monitor rectangle in physical pixels (`w`/`h` are extents).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl MonitorRect {
    fn fallback() -> Self {
        Self {
            x: 0,
            y: 0,
            w: DEFAULT_OVERLAY_FALLBACK_SCREEN_W as i32,
            h: DEFAULT_OVERLAY_FALLBACK_SCREEN_H as i32,
        }
    }

    fn contains_point(self, px: i32, py: i32) -> bool {
        px >= self.x
            && py >= self.y
            && px < self.x.saturating_add(self.w)
            && py < self.y.saturating_add(self.h)
    }
}

/// Desktop monitors in physical pixels, primary first.
fn monitor_rects() -> Vec<MonitorRect> {
    sqyre_ports::preferred_monitor_rects()
        .iter()
        .map(|r| MonitorRect {
            x: r.x,
            y: r.y,
            w: r.w,
            h: r.h,
        })
        .collect()
}

/// Monitor in `rects` containing `(x, y)`, else the first, else a fallback.
fn monitor_in(rects: &[MonitorRect], x: i32, y: i32) -> MonitorRect {
    rects
        .iter()
        .find(|m| m.contains_point(x, y))
        .or_else(|| rects.first())
        .copied()
        .unwrap_or_else(MonitorRect::fallback)
}

/// Monitor containing `(x, y)`, else primary / virtual-desktop fallback.
pub fn monitor_for_point(x: i32, y: i32) -> MonitorRect {
    monitor_in(&monitor_rects(), x, y)
}

/// A rasterized tooltip and where it goes on the desktop.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) struct TipLayout {
    /// Trimmed tip text.
    pub text: String,
    pub ui_scale: f32,
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
    pub x: i32,
    pub y: i32,
}

/// Rasterize and place `spec`'s tooltip on the monitor under the button's
/// centre. `None` when the tip is blank.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn layout_tip(spec: &crate::host_common::OverlayButtonSpec) -> Option<TipLayout> {
    layout_tip_on(spec, &monitor_rects())
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn layout_tip_on(
    spec: &crate::host_common::OverlayButtonSpec,
    monitors: &[MonitorRect],
) -> Option<TipLayout> {
    let text = spec.tip.trim();
    if text.is_empty() {
        return None;
    }
    let ui_scale = spec.ui_scale.max(0.01);
    let (w, h, rgba) = crate::raster::rasterize_tip(text, ui_scale);
    if w == 0 || h == 0 || rgba.is_empty() {
        return None;
    }
    let face = spec.face;
    let (bw, bh) = (face.w as i32, face.h as i32);
    // Centre, not corner: an edge-docked button straddling two monitors keeps
    // its tip on the monitor most of it is on.
    let mon = monitor_in(monitors, face.x + bw / 2, face.y + bh / 2);
    let (x, y) = place_tip_near_button(face.x, face.y, bw, bh, w as i32, h as i32, mon);
    Some(TipLayout {
        text: text.to_string(),
        ui_scale,
        w,
        h,
        rgba,
        x,
        y,
    })
}

/// Keep a `w`×`h` popup fully inside `mon`, preferring the given top-left.
///
/// If the popup is larger than the monitor, it pins to the monitor origin.
pub fn clamp_popup_origin(x: i32, y: i32, w: i32, h: i32, mon: MonitorRect) -> (i32, i32) {
    let mon_right = mon.x.saturating_add(mon.w);
    let mon_bottom = mon.y.saturating_add(mon.h);
    let max_x = (mon_right - w).max(mon.x);
    let max_y = (mon_bottom - h).max(mon.y);
    (x.clamp(mon.x, max_x), y.clamp(mon.y, max_y))
}

/// Place a cursor / context menu with preferred top-left `(x, y)` on the
/// monitor that contains that point.
pub fn place_cursor_popup(x: i32, y: i32, w: i32, h: i32) -> (i32, i32) {
    let mon = monitor_for_point(x, y);
    clamp_popup_origin(x, y, w, h, mon)
}

/// Center under the button; flip above when needed; clamp into `mon`.
pub fn place_tip_near_button(
    btn_x: i32,
    btn_y: i32,
    btn_w: i32,
    btn_h: i32,
    tip_w: i32,
    tip_h: i32,
    mon: MonitorRect,
) -> (i32, i32) {
    let tip_x = btn_x + (btn_w - tip_w) / 2;
    let mut tip_y = btn_y + btn_h + TIP_GAP_PX;
    let mon_bottom = mon.y.saturating_add(mon.h);
    if tip_y.saturating_add(tip_h) > mon_bottom {
        tip_y = btn_y - TIP_GAP_PX - tip_h;
    }
    clamp_popup_origin(tip_x, tip_y, tip_w, tip_h, mon)
}

/// True when `(px, py)` lies inside the axis-aligned popup rect.
pub fn point_in_popup(px: i32, py: i32, x: i32, y: i32, w: i32, h: i32) -> bool {
    px >= x && py >= y && px < x.saturating_add(w) && py < y.saturating_add(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_keeps_menu_on_screen_near_edges() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            w: 1000,
            h: 800,
        };
        assert_eq!(clamp_popup_origin(950, 750, 120, 80, mon), (880, 720));
        assert_eq!(clamp_popup_origin(-20, -10, 120, 80, mon), (0, 0));
        assert_eq!(clamp_popup_origin(100, 100, 120, 80, mon), (100, 100));
    }

    #[test]
    fn clamp_on_offset_monitor() {
        let mon = MonitorRect {
            x: 1920,
            y: 0,
            w: 1920,
            h: 1080,
        };
        assert_eq!(clamp_popup_origin(3800, 1000, 200, 150, mon), (3640, 930));
    }

    #[test]
    fn tip_gap_matches_dense_gap_role() {
        assert_eq!(TIP_GAP_PX, 6);
    }

    #[test]
    fn tip_flips_above_when_below_would_clip() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            w: 400,
            h: 300,
        };
        let (x, y) = place_tip_near_button(100, 260, 40, 40, 80, 30, mon);
        assert_eq!((x, y), (80, 260 - TIP_GAP_PX - 30));
        assert!(x >= mon.x && y >= mon.y);
        assert!(x + 80 <= mon.x + mon.w && y + 30 <= mon.y + mon.h);
    }

    #[test]
    fn tip_clamps_horizontally_at_edge() {
        let mon = MonitorRect {
            x: 0,
            y: 0,
            w: 200,
            h: 400,
        };
        let (x, y) = place_tip_near_button(180, 20, 40, 40, 100, 24, mon);
        assert_eq!(x, 100);
        assert_eq!(y, 20 + 40 + TIP_GAP_PX);
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn a_tip_goes_on_the_monitor_under_the_button_centre() {
        let left = MonitorRect {
            x: 0,
            y: 0,
            w: 1000,
            h: 800,
        };
        let right = MonitorRect { x: 1000, ..left };
        let mut spec = crate::host_core::tests::spec("b", 980, 100, 48);
        spec.tip = "  Hello  ".into();
        // Top-left corner on the left monitor, centre (1004) on the right.
        let tip = layout_tip_on(&spec, &[left, right]).expect("tip");
        assert_eq!(tip.text, "Hello");
        assert!(
            tip.x >= right.x,
            "tip x {} left of the right monitor",
            tip.x
        );
        assert!(tip.x + tip.w as i32 <= right.x + right.w);

        spec.tip = "   ".into();
        assert!(layout_tip_on(&spec, &[left, right]).is_none());
    }

    #[test]
    fn point_in_popup_edges() {
        assert!(point_in_popup(10, 10, 10, 10, 50, 40));
        assert!(!point_in_popup(60, 10, 10, 10, 50, 40));
        assert!(!point_in_popup(10, 50, 10, 10, 50, 40));
    }
}
