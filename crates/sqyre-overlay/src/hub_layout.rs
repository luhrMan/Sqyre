//! Quick-access hub layout: the hub face and its radial satellites as overlay
//! buttons, placed on the hub's monitor and fanned inward from its edge.
//!
//! The host animates travel ([`crate::hub_fan`]); the app owns open/closed
//! state and what each satellite does when fired.
//!
//! Copied from `sqyre-overlay`'s `hub_layout.rs` at `f40e66e1`, with the
//! persist hub-snap helpers it used copied in (`HubEdge`,
//! `snap_hub_xy_to_monitor`): the stored button is now the domain's
//! [`OverlayButton`] and the monitor arrives as a ports value the caller
//! resolved, instead of a global monitor lookup. Each emitted button
//! carries its internal spec id and click token ([`HubButton`]) beside
//! the stored values adjusted for display; neither token is persisted.

use crate::hub_fan::hub_fan_ease;
use sqyre_domain::{Bounded, CoordRef, OverlayButton, Rgb};
use sqyre_ports::DesktopRect;

use sqyre_theme::{BRAND_CREAM, BRAND_GOLD};

/// Seeded satellite border colour (the theme's brand gold).
const GOLD_RGB: Rgb = Rgb::new(BRAND_GOLD.r(), BRAND_GOLD.g(), BRAND_GOLD.b());
/// Seeded satellite icon colour (the theme's brand cream).
const CREAM_RGB: Rgb = Rgb::new(BRAND_CREAM.r(), BRAND_CREAM.g(), BRAND_CREAM.b());
/// Seeded satellite border width in points.
const SATELLITE_BORDER_WIDTH: f64 = 1.5;
/// Button size assumed when a snap size is unusable.
const FALLBACK_BUTTON_SIZE: f32 = 26.0;
/// Max fraction of the hub face that may sit outside the monitor when docked.
const HUB_MAX_EDGE_OVERHANG: f32 = 0.50;

/// Fire tokens for radial satellites (also used as overlay button ids).
const HUB_NEW_POINT: &str = "__sqyre_hub_new_point";
const HUB_NEW_AREA: &str = "__sqyre_hub_new_area";
const HUB_SCREEN_CAP: &str = "__sqyre_hub_screen_cap";
const HUB_TOGGLE_WINDOW: &str = "__sqyre_hub_toggle";

/// Actions offered by the hub fan, one satellite each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HubAction {
    NewPoint,
    NewSearchArea,
    ScreenCap,
    ToggleWindow,
}

impl HubAction {
    /// Phosphor icon id painted on the satellite face.
    pub fn icon_id(self) -> &'static str {
        match self {
            Self::NewPoint => "map-pin",
            Self::NewSearchArea => "selection",
            Self::ScreenCap => "camera",
            Self::ToggleWindow => "eye",
        }
    }

    /// Overlay button id / fire token for this satellite.
    pub fn token(self) -> &'static str {
        match self {
            Self::NewPoint => HUB_NEW_POINT,
            Self::NewSearchArea => HUB_NEW_AREA,
            Self::ScreenCap => HUB_SCREEN_CAP,
            Self::ToggleWindow => HUB_TOGGLE_WINDOW,
        }
    }

    /// The satellite a fire token names; `None` for the hub face, dismiss, and macros.
    pub fn from_token(name: &str) -> Option<Self> {
        match name.trim() {
            HUB_NEW_POINT => Some(Self::NewPoint),
            HUB_NEW_AREA => Some(Self::NewSearchArea),
            HUB_SCREEN_CAP => Some(Self::ScreenCap),
            HUB_TOGGLE_WINDOW => Some(Self::ToggleWindow),
            _ => None,
        }
    }
}

/// Satellites in fan order.
const HUB_ACTIONS: [HubAction; 4] = [
    HubAction::NewPoint,
    HubAction::NewSearchArea,
    HubAction::ScreenCap,
    HubAction::ToggleWindow,
];

/// One hub face or satellite as the host consumes it: the internal spec
/// `id`, the click token drained by the app (`macro_name`), and the
/// stored button with display adjustments applied (snapped position,
/// disk corner radius, chrome cleared or seeded).
#[derive(Debug, Clone, PartialEq)]
pub struct HubButton {
    pub id: String,
    pub macro_name: String,
    pub button: OverlayButton,
}

/// Physical pixels to a point, for where a button is and for how large.
/// They part on a phone: a place there is stored without its density.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HubScale {
    pub place: f32,
    pub size: f32,
}

/// Build hub (+ radial satellites) for the overlay host from the seeded
/// General overlay button, on `monitor` (the monitor holding the hub).
///
/// `fan_t` is the open amount (`0` closed … `1` fully open). Satellites travel
/// between the hub center and their rested fan slots (and stay in the list when
/// closed so native overlay windows stay warm). `scale` converts the button's size
/// and place (points) into physical desktop pixels so high-DPI faces do not overlap when
/// layout uses the same space as overlay window positions.
///
/// When `relocate` is true (Data Editor Overlay tab), only the hub face is
/// emitted at the stored `x`/`y` — no per-frame edge snap and no satellites.
/// Snapping runs on drag-drop / Save so the native drag is not fighting a
/// re-docked geom sync every egui frame (which left the face mid-desktop with
/// a dead hit target).
pub fn hub_overlay_buttons(
    hub: &OverlayButton,
    monitor: DesktopRect,
    fan_t: f32,
    scale: HubScale,
    relocate: bool,
) -> Vec<HubButton> {
    if !hub.enabled {
        return Vec::new();
    }
    let (place, ppp) = (scale.place.max(0.01), scale.size.max(0.01));
    let size_pt = Bounded::BUTTON_SIZE.clamp(hub.size) as f32;
    let size_px = (size_pt * ppp).round().max(1.0);
    let opacity = hub.icon_alpha;
    // Stored in points, as every button's place is.
    let (stored_x, stored_y) = (hub.x as f32 * place, hub.y as f32 * place);
    if relocate {
        // Raw desktop coords — host drag owns the face until drop snaps.
        return vec![hub_face(hub, stored_x, stored_y, size_pt)];
    }
    let (mon_x, mon_y, mon_w, mon_h) = (
        monitor.x as f32,
        monitor.y as f32,
        monitor.w.max(0) as f32,
        monitor.h.max(0) as f32,
    );
    // Preserve up to 50% edge overhang from the stored desktop position.
    let (edge, hx, hy) =
        snap_hub_xy_to_monitor(stored_x, stored_y, size_px, mon_x, mon_y, mon_w, mon_h);
    let mut out = vec![hub_face(hub, hx, hy, size_pt)];
    // Always emit satellites while the hub is enabled so the overlay host keeps
    // their windows warm. Creating four face+hit windows on first open stalled
    // XWayland (~1s cursor/screen freeze). Closed satellites park off-desktop
    // (no hit stealing); open only MoveResizes them along the fan.
    let sat_size_pt = Bounded::BUTTON_SIZE.clamp(f64::from(size_pt) * 0.92) as f32;
    let sat_size_px = (sat_size_pt * ppp).round().max(1.0);
    let layout = SatelliteLayout {
        hub_x: hx,
        hub_y: hy,
        hub_size: size_px,
        sat_size: sat_size_px,
        edge,
        radius: size_px * 2.15,
        mon_x,
        mon_y,
        mon_w,
        mon_h,
        count: HUB_ACTIONS.len(),
    };
    // Collapsed origin: satellite centered on the hub face. Hosts unmap when
    // closed — do not park at extreme coords (compositors clamp them on-screen).
    let origin_x = hx + (size_px - sat_size_px) * 0.5;
    let origin_y = hy + (size_px - sat_size_px) * 0.5;
    let eased = hub_fan_ease(fan_t);
    for (i, action) in HUB_ACTIONS.iter().enumerate() {
        let (sx, sy) = satellite_top_left(layout, i);
        let (ax, ay) = if eased <= 0.001 {
            (origin_x, origin_y)
        } else {
            (
                origin_x + (sx - origin_x) * eased,
                origin_y + (sy - origin_y) * eased,
            )
        };
        // Full opacity for the whole travel — fading forced a style repaint
        // (and X shape refresh) on every animation frame.
        out.push(satellite_face(action, ax, ay, sat_size_pt, opacity));
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HubEdge {
    Left,
    Right,
    Top,
    Bottom,
}

/// On-screen hub edge length in the monitor's coordinate space.
fn hub_layout_size_px(size_px: f32, mon_w: f32, mon_h: f32) -> f32 {
    let size = if size_px.is_finite() && size_px > 0.0 {
        size_px
    } else {
        FALLBACK_BUTTON_SIZE
    };
    size.min(mon_w.max(1.0)).min(mon_h.max(1.0)).max(1.0)
}

/// Snap a dragged hub top-left to the nearest edge of the monitor; returns
/// the edge it docked to. `size` is the on-screen button edge in the same
/// units as the monitor rect.
fn snap_hub_to_monitor(
    x: f32,
    y: f32,
    size: f32,
    mon_x: f32,
    mon_y: f32,
    mon_w: f32,
    mon_h: f32,
) -> (HubEdge, f32) {
    let size = hub_layout_size_px(size, mon_w, mon_h);
    let cx = x + size * 0.5;
    let cy = y + size * 0.5;
    let dist_left = (cx - mon_x).abs();
    let dist_right = (cx - (mon_x + mon_w)).abs();
    let dist_top = (cy - mon_y).abs();
    let dist_bottom = (cy - (mon_y + mon_h)).abs();
    let max_x = (mon_w - size).max(0.0);
    let max_y = (mon_h - size).max(0.0);

    let edge = if dist_left <= dist_right && dist_left <= dist_top && dist_left <= dist_bottom {
        HubEdge::Left
    } else if dist_right <= dist_top && dist_right <= dist_bottom {
        HubEdge::Right
    } else if dist_top <= dist_bottom {
        HubEdge::Top
    } else {
        HubEdge::Bottom
    };

    let offset = match edge {
        HubEdge::Left | HubEdge::Right => {
            if max_y <= f32::EPSILON {
                0.5
            } else {
                ((y - mon_y) / max_y).clamp(0.0, 1.0)
            }
        }
        HubEdge::Top | HubEdge::Bottom => {
            if max_x <= f32::EPSILON {
                0.5
            } else {
                ((x - mon_x) / max_x).clamp(0.0, 1.0)
            }
        }
    };
    (edge, offset)
}

/// Snap hub top-left to the nearest monitor edge, keeping up to
/// [`HUB_MAX_EDGE_OVERHANG`] of the face outside the monitor.
///
/// Along the docked edge the face may hang outward from flush to 50% off-screen
/// (50% remains visible). Along the edge, the same overhang is allowed at the
/// corners so the icon can sit partially past the monitor bounds.
fn snap_hub_xy_to_monitor(
    x: f32,
    y: f32,
    size: f32,
    mon_x: f32,
    mon_y: f32,
    mon_w: f32,
    mon_h: f32,
) -> (HubEdge, f32, f32) {
    let size = hub_layout_size_px(size, mon_w, mon_h);
    let (edge, _) = snap_hub_to_monitor(x, y, size, mon_x, mon_y, mon_w, mon_h);
    let max_out = size * HUB_MAX_EDGE_OVERHANG;
    let min_in = size * (1.0 - HUB_MAX_EDGE_OVERHANG);
    // Along-edge span: flush on-screen through 50% past either end.
    let y_lo = mon_y - max_out;
    let y_hi = mon_y + mon_h - min_in;
    let x_lo = mon_x - max_out;
    let x_hi = mon_x + mon_w - min_in;
    let (nx, ny) = match edge {
        HubEdge::Left => {
            // Flush at mon_x; hang left down to mon_x - max_out.
            (x.clamp(mon_x - max_out, mon_x), y.clamp(y_lo, y_hi))
        }
        HubEdge::Right => {
            let flush = mon_x + mon_w - size;
            // Flush at right; hang right up to flush + max_out.
            (x.clamp(flush, flush + max_out), y.clamp(y_lo, y_hi))
        }
        HubEdge::Top => (x.clamp(x_lo, x_hi), y.clamp(mon_y - max_out, mon_y)),
        HubEdge::Bottom => {
            let flush = mon_y + mon_h - size;
            (x.clamp(x_lo, x_hi), y.clamp(flush, flush + max_out))
        }
    };
    (edge, nx, ny)
}

#[derive(Clone, Copy)]
struct SatelliteLayout {
    hub_x: f32,
    hub_y: f32,
    hub_size: f32,
    sat_size: f32,
    edge: HubEdge,
    radius: f32,
    mon_x: f32,
    mon_y: f32,
    mon_w: f32,
    mon_h: f32,
    count: usize,
}

fn hub_disk_radius(size_pt: f32) -> f32 {
    Bounded::CORNER_RADIUS.clamp(f64::from(size_pt) * 0.5) as f32
}

fn hub_face(hub: &OverlayButton, x: f32, y: f32, size_pt: f32) -> HubButton {
    let mut button = hub.clone();
    button.icon = crate::HUB_ICON_ID.into();
    button.point = CoordRef::Unset;
    button.x = f64::from(x);
    button.y = f64::from(y);
    button.size = f64::from(size_pt);
    // Hit disk only — the face paints the full Sqyre logo with no chrome.
    button.corner_radius = f64::from(hub_disk_radius(size_pt));
    button.border_width = 0.0;
    button.border_alpha = 0;
    button.bg_alpha = 0;
    if button.icon_color.is_none() {
        button.icon_color = Some(CREAM_RGB);
    }
    if button.icon_hover_color.is_none() {
        button.icon_hover_color = Some(GOLD_RGB);
    }
    HubButton {
        id: crate::HUB_FACE_ID.into(),
        // The hub spec's click token is its internal id, as today's
        // `click_token` drains it; the stored name it was built from is
        // the domain's hub name.
        macro_name: crate::HUB_FACE_ID.into(),
        button,
    }
}

fn satellite_face(action: &HubAction, x: f32, y: f32, size: f32, opacity: u8) -> HubButton {
    HubButton {
        id: action.token().into(),
        // Fire token drained by the app (tip is mapped from id in the overlay host).
        macro_name: action.token().into(),
        button: OverlayButton {
            enabled: true,
            icon: action.icon_id().into(),
            point: CoordRef::Unset,
            x: f64::from(x),
            y: f64::from(y),
            size: f64::from(size),
            corner_radius: f64::from(hub_disk_radius(size)),
            border_width: SATELLITE_BORDER_WIDTH,
            border_color: Some(GOLD_RGB),
            border_alpha: opacity,
            bg_color: Some(Rgb::new(0, 0, 0)),
            bg_alpha: opacity.saturating_mul(200) / 255,
            icon_color: Some(CREAM_RGB),
            icon_alpha: opacity,
            icon_hover_color: Some(GOLD_RGB),
            show_when_found: None,
        },
    }
}

/// Top-left of satellite `i` on an inward fan that stays inside the monitor.
fn satellite_top_left(layout: SatelliteLayout, index: usize) -> (f32, f32) {
    let cx = layout.hub_x + layout.hub_size * 0.5;
    let cy = layout.hub_y + layout.hub_size * 0.5;
    let half = layout.sat_size * 0.5;
    let room_left = (cx - layout.mon_x - half).max(0.0);
    let room_right = (layout.mon_x + layout.mon_w - cx - half).max(0.0);
    let room_up = (cy - layout.mon_y - half).max(0.0);
    let room_down = (layout.mon_y + layout.mon_h - cy - half).max(0.0);
    let room_in = match layout.edge {
        HubEdge::Right => room_left,
        HubEdge::Left => room_right,
        HubEdge::Top => room_down,
        HubEdge::Bottom => room_up,
    };
    // Keep the fan radius inside the inward room; tangent room trims the sweep.
    let radius = layout
        .radius
        .min(room_in)
        .max((layout.hub_size * 0.75).min(room_in.max(1.0)));
    let (start, sweep) = inward_fan_range(
        layout.edge,
        radius,
        room_left,
        room_right,
        room_up,
        room_down,
    );
    let t = if layout.count <= 1 {
        0.5
    } else {
        index as f32 / (layout.count as f32 - 1.0)
    };
    let angle = start + sweep * t;
    let sx = cx + radius * angle.cos() - half;
    let sy = cy + radius * angle.sin() - half;
    clamp_rect_to_monitor(
        sx,
        sy,
        layout.sat_size,
        layout.mon_x,
        layout.mon_y,
        layout.mon_w,
        layout.mon_h,
    )
}

/// Inward half-circle, trimmed when the hub sits near a corner.
fn inward_fan_range(
    edge: HubEdge,
    radius: f32,
    room_left: f32,
    room_right: f32,
    room_up: f32,
    room_down: f32,
) -> (f32, f32) {
    let r = radius.max(1.0);
    let max_left = (room_left / r).clamp(0.0, 1.0).asin();
    let max_right = (room_right / r).clamp(0.0, 1.0).asin();
    let max_up = (room_up / r).clamp(0.0, 1.0).asin();
    let max_down = (room_down / r).clamp(0.0, 1.0).asin();
    match edge {
        // Inward π: start = π - max_down → end = π + max_up (full: π/2 → 3π/2).
        HubEdge::Right => (
            std::f32::consts::PI - max_down,
            (max_down + max_up).max(0.01),
        ),
        // Inward 0: start = -max_up → end = max_down (full: -π/2 → π/2).
        HubEdge::Left => (-max_up, (max_up + max_down).max(0.01)),
        // Inward π/2: start = π/2 - max_right → end = π/2 + max_left (full: 0 → π).
        HubEdge::Top => (
            std::f32::consts::FRAC_PI_2 - max_right,
            (max_right + max_left).max(0.01),
        ),
        // Inward 3π/2: start = 3π/2 - max_left → end = 3π/2 + max_right (full: π → 2π).
        HubEdge::Bottom => (
            3.0 * std::f32::consts::FRAC_PI_2 - max_left,
            (max_left + max_right).max(0.01),
        ),
    }
}

fn clamp_rect_to_monitor(
    x: f32,
    y: f32,
    size: f32,
    mon_x: f32,
    mon_y: f32,
    mon_w: f32,
    mon_h: f32,
) -> (f32, f32) {
    let max_x = (mon_x + mon_w - size).max(mon_x);
    let max_y = (mon_y + mon_h - size).max(mon_y);
    (x.clamp(mon_x, max_x), y.clamp(mon_y, max_y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hub_fan::hub_fan_ease;

    fn monitor() -> DesktopRect {
        DesktopRect::new(0, 0, 1920, 1080)
    }

    /// The same for a place and a size, as on a desktop.
    fn even(scale: f32) -> HubScale {
        HubScale {
            place: scale,
            size: scale,
        }
    }

    #[test]
    fn satellites_fan_inward_from_right_edge() {
        let layout = SatelliteLayout {
            hub_x: 1894.0,
            hub_y: 500.0,
            hub_size: 26.0,
            sat_size: 24.0,
            edge: HubEdge::Right,
            radius: 56.0,
            mon_x: 0.0,
            mon_y: 0.0,
            mon_w: 1920.0,
            mon_h: 1080.0,
            count: 4,
        };
        let (_x0, y0) = satellite_top_left(layout, 0);
        let (x1, _y1) = satellite_top_left(layout, 1);
        let (_x2, y2) = satellite_top_left(layout, 3);
        // Screen Y grows downward: start is below, end is above.
        assert!(y0 > layout.hub_y + layout.hub_size * 0.5);
        assert!(y2 < layout.hub_y + layout.hub_size * 0.5);
        assert!(x1 < layout.hub_x);
    }

    #[test]
    fn satellites_stay_on_monitor_near_corner() {
        let layout = SatelliteLayout {
            hub_x: 1894.0,
            hub_y: 0.0,
            hub_size: 26.0,
            sat_size: 24.0,
            edge: HubEdge::Right,
            radius: 56.0,
            mon_x: 0.0,
            mon_y: 0.0,
            mon_w: 1920.0,
            mon_h: 1080.0,
            count: 4,
        };
        for i in 0..4 {
            let (x, y) = satellite_top_left(layout, i);
            assert!(x >= layout.mon_x, "sat {i} x={x}");
            assert!(y >= layout.mon_y, "sat {i} y={y}");
            assert!(x + layout.sat_size <= layout.mon_x + layout.mon_w + 0.5);
            assert!(y + layout.sat_size <= layout.mon_y + layout.mon_h + 0.5);
        }
    }

    fn test_hub_button() -> OverlayButton {
        // Docked flush to the right edge, vertically centred, on `monitor()`.
        OverlayButton {
            x: 1920.0 - 26.0,
            y: (1080.0 - 26.0) * 0.5,
            size: 26.0,
            icon_alpha: 220,
            ..Default::default()
        }
    }

    #[test]
    fn hub_buttons_are_disks() {
        let hub = test_hub_button();
        let btns = hub_overlay_buttons(&hub, monitor(), 1.0, even(1.0), false);
        assert_eq!(btns.len(), 5);
        for btn in &btns {
            assert!(
                (btn.button.corner_radius - btn.button.size * 0.5).abs() < f64::EPSILON,
                "id={} r={} size={}",
                btn.id,
                btn.button.corner_radius,
                btn.button.size
            );
        }
        let face = &btns[0];
        assert_eq!(face.id, crate::HUB_FACE_ID);
        assert_eq!(face.macro_name, crate::HUB_FACE_ID);
        assert_eq!(face.button.border_width, 0.0);
        assert_eq!(face.button.bg_alpha, 0);
        assert_eq!(face.button.border_alpha, 0);
        assert_eq!(face.button.icon, crate::HUB_ICON_ID);
    }

    #[test]
    fn disabled_hub_emits_nothing() {
        let mut hub = test_hub_button();
        hub.enabled = false;
        assert!(hub_overlay_buttons(&hub, monitor(), 1.0, even(1.0), false).is_empty());
    }

    #[test]
    fn relocate_emits_raw_face_only() {
        let mut hub = test_hub_button();
        hub.x = 400.0;
        hub.y = 300.0;
        let btns = hub_overlay_buttons(&hub, monitor(), 1.0, even(1.0), true);
        assert_eq!(btns.len(), 1, "no satellites while relocating");
        assert_eq!(btns[0].id, crate::HUB_FACE_ID);
        assert!((btns[0].button.x - 400.0).abs() < f64::EPSILON);
        assert!((btns[0].button.y - 300.0).abs() < f64::EPSILON);
    }

    #[test]
    fn a_dense_screen_makes_the_fan_larger_where_the_hub_is() {
        let hub = OverlayButton {
            x: 0.0,
            y: 300.0,
            size: 40.0,
            enabled: true,
            ..OverlayButton::default()
        };
        let phone = HubScale {
            place: 1.0,
            size: 2.5,
        };
        let placing = hub_overlay_buttons(&hub, monitor(), 1.0, phone, true);
        assert_eq!((placing[0].button.x, placing[0].button.y), (0.0, 300.0));
        let open = hub_overlay_buttons(&hub, monitor(), 1.0, phone, false);
        assert_eq!((open[0].button.x, open[0].button.y), (0.0, 300.0));
        let sat = 40.0 * 0.92 * f64::from(phone.size);
        for (at, a) in open.iter().enumerate().skip(1) {
            for b in &open[at + 1..] {
                let apart = (a.button.x - b.button.x).hypot(a.button.y - b.button.y);
                assert!(apart >= sat - 1.0, "{} over {}", a.id, b.id);
            }
        }
    }

    #[test]
    fn hub_place_scales_with_the_display() {
        let mut hub = test_hub_button();
        hub.x = 400.0;
        hub.y = 300.0;
        let placing = hub_overlay_buttons(&hub, monitor(), 1.0, even(2.0), true);
        assert_eq!((placing[0].button.x, placing[0].button.y), (800.0, 600.0));
        hub.x = 0.0;
        let docked = hub_overlay_buttons(&hub, monitor(), 1.0, even(2.0), false);
        assert_eq!((docked[0].button.x, docked[0].button.y), (0.0, 600.0));
    }

    #[test]
    fn hub_size_and_opacity_follow_config() {
        let mut hub = test_hub_button();
        hub.size = 48.0;
        hub.icon_alpha = 100;
        let btns = hub_overlay_buttons(&hub, monitor(), 1.0, even(1.0), false);
        assert_eq!(btns[0].button.size, 48.0);
        assert_eq!(btns[0].button.icon_alpha, 100);
        assert_eq!(btns[1].button.icon_alpha, 100);
        assert!((btns[1].button.size - 48.0 * 0.92).abs() < 0.01);
    }

    #[test]
    fn high_dpi_satellites_do_not_overlap() {
        // Layout-only over a fixed monitor rect passed by the caller.
        let ppp = 2.0_f32;
        let hub_pt = 26.0_f32;
        let hub_size = (hub_pt * ppp).round();
        let sat_size = ((hub_pt * 0.92) * ppp).round();
        let mon_w = 1920.0_f32;
        let mon_h = 1080.0_f32;
        let layout = SatelliteLayout {
            hub_x: mon_w - hub_size,
            hub_y: (mon_h - hub_size) * 0.5,
            hub_size,
            sat_size,
            edge: HubEdge::Right,
            radius: hub_size * 2.15,
            mon_x: 0.0,
            mon_y: 0.0,
            mon_w,
            mon_h,
            count: 4,
        };
        let sats: Vec<_> = (0..layout.count)
            .map(|i| satellite_top_left(layout, i))
            .collect();
        for (i, (ax, ay)) in sats.iter().enumerate() {
            for (bx, by) in sats.iter().skip(i + 1) {
                let acx = ax + sat_size * 0.5;
                let acy = ay + sat_size * 0.5;
                let bcx = bx + sat_size * 0.5;
                let bcy = by + sat_size * 0.5;
                let dist = (acx - bcx).hypot(acy - bcy);
                let min_sep = sat_size;
                assert!(
                    dist + 0.5 >= min_sep,
                    "satellites overlap at {ppp}×: dist={dist} min={min_sep}"
                );
            }
        }
    }

    #[test]
    fn fan_animation_travels_out_from_hub() {
        let hub = test_hub_button();
        let closed = hub_overlay_buttons(&hub, monitor(), 0.0, even(1.0), false);
        assert_eq!(closed.len(), 5, "closed fan keeps warm satellites");
        let hub_btn = &closed[0].button;
        let origin_x = hub_btn.x + (hub_btn.size - closed[1].button.size) * 0.5;
        let origin_y = hub_btn.y + (hub_btn.size - closed[1].button.size) * 0.5;
        for sat in closed.iter().skip(1) {
            assert!(
                (sat.button.x - origin_x).abs() < 1.0 && (sat.button.y - origin_y).abs() < 1.0,
                "closed satellite sits on hub origin: {} @ {},{} origin={},{}",
                sat.id,
                sat.button.x,
                sat.button.y,
                origin_x,
                origin_y
            );
            assert_eq!(
                sat.button.border_alpha, hub.icon_alpha,
                "no opacity fade while traveling"
            );
        }
        let mid = hub_overlay_buttons(&hub, monitor(), 0.5, even(1.0), false);
        let open = hub_overlay_buttons(&hub, monitor(), 1.0, even(1.0), false);
        assert_eq!(mid.len(), 5);
        assert_eq!(open.len(), 5);
        let hub_btn = &open[0].button;
        let hub_cx = hub_btn.x + hub_btn.size * 0.5;
        let hub_cy = hub_btn.y + hub_btn.size * 0.5;
        for i in 1..5 {
            let m = &mid[i].button;
            let o = &open[i].button;
            let m_cx = m.x + m.size * 0.5;
            let m_cy = m.y + m.size * 0.5;
            let open_cx = o.x + o.size * 0.5;
            let open_cy = o.y + o.size * 0.5;
            let mid_dist = (m_cx - hub_cx).hypot(m_cy - hub_cy);
            let open_dist = (open_cx - hub_cx).hypot(open_cy - hub_cy);
            assert!(
                mid_dist + 0.5 < open_dist,
                "sat {i} should travel outward: mid={mid_dist} open={open_dist}"
            );
        }
        assert!(hub_fan_ease(0.0) == 0.0);
        assert!((hub_fan_ease(1.0) - 1.0).abs() < f32::EPSILON);
        assert!(hub_fan_ease(0.5) > 0.4 && hub_fan_ease(0.5) < 0.6);
    }

    #[test]
    fn hub_dismiss_token_is_reserved() {
        assert_eq!(crate::HUB_DISMISS_TOKEN, "__sqyre_hub_dismiss");
        assert!(HubAction::from_token(crate::HUB_DISMISS_TOKEN).is_none());
    }
}
