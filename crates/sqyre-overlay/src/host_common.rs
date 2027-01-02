//! OS-neutral overlay host DTOs and helpers shared by X11, Windows, and Wayland hosts.

use crate::hub_fan::{hub_origin, is_hub_satellite_id, satellite_pos, HubFanState};
use crate::{ButtonFace, OverlayButtonContextAction};
use parking_lot::Mutex;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_bridges::PointerButtons;
use sqyre_domain::{kind, EntityName};
use sqyre_ports::{DesktopRect, MonitorLayout};
use sqyre_theme::Color;
use std::collections::HashMap;
use std::sync::{atomic::AtomicBool, Arc};

/// Asks the app to run another frame (a click queued, a menu closed, a
/// relocate drag moved). A plain closure value: no egui type crosses this
/// crate's host API (Decision 7).
pub type WakeFn = Arc<dyn Fn() + Send + Sync>;

/// The macro that runs now, for what shows or asks it without a frame.
pub type RunningMark = Arc<Mutex<Option<EntityName<kind::Macro>>>>;

/// Asks the app to stop the running macro (a press-to-stop release).
/// A plain closure value over the app's stop flag (Decision 7).
pub type StopFn = Arc<dyn Fn() + Send + Sync>;

/// Capture-omit callback: `hook(true)` hides every button from
/// detection captures, `hook(false)` shows them again. The façade
/// hands it to its one `SpanCounter` as the hide/show pair.
pub type OmitHook = Arc<dyn Fn(bool) + Send + Sync>;

/// Desired on-screen button (physical pixels, host desktop coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct OverlayButtonSpec {
    pub id: String,
    pub macro_name: String,
    pub face: ButtonFace,
    /// Hover tip text (label / display name). Empty = no tip.
    pub tip: String,
    /// egui `pixels_per_point` — tip font/padding track Settings → UI scale.
    pub ui_scale: f32,
    /// What the borders of its tip and its menu are drawn in.
    pub accent: Color,
    pub busy: bool,
    /// When true, the host maps this button only while visibility says found.
    pub visibility_gated: bool,
    /// When false, hit-tests pass through and presses are ignored (hub fan travel).
    pub input_enabled: bool,
}

/// How far the corner of a `size` window can go right and down with the
/// whole window on `screen`, in pixels.
pub(crate) fn free_way(screen: (i32, i32), size: (u32, u32)) -> (i32, i32) {
    let free = |length: i32, size: u32| length.saturating_sub(size as i32).max(0);
    (free(screen.0, size.0), free(screen.1, size.1))
}

/// Desktop position committed after a relocate-mode drag (root / virtual-desktop coords).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverlayButtonMove {
    pub id: String,
    pub x: i32,
    pub y: i32,
}

/// Queues and flags shared between the app and a native button host thread.
///
/// Every field is an `Arc`, so a clone hands the host the same slots the app drains.
#[derive(Clone)]
pub struct HostQueues {
    /// Macro names queued by clicks; the app drains them on an egui frame.
    /// `MacroOverlay` swaps in the app's queue before it starts a host.
    pub pending: Arc<Mutex<Vec<String>>>,
    /// Positions committed by relocate drags.
    pub pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
    /// Name of the macro the worker is running (busy and press-to-stop):
    /// the run session's own mark, updated by the app on launch/finish.
    /// Never a list selection (overlay-buttons.md).
    pub running_macro: crate::RunningMark,
    /// Mouse buttons down as the app's OS hook sees them, over any window.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub pointer: PointerButtons,
    /// Context-menu picks (Open settings / Disable).
    pub pending_context: Arc<Mutex<Vec<OverlayButtonContextAction>>>,
    /// Image-gate found map (id → show). The app may swap in a new Arc.
    pub visibility: Arc<Mutex<HashMap<String, bool>>>,
    /// Raises the app's stop on a press-to-stop release, on the host
    /// thread, without waiting for a frame.
    pub stop_raiser: StopFn,
    /// When true, a press while a macro is running requests stop.
    pub press_stops: Arc<AtomicBool>,
}

impl HostQueues {
    /// Fresh empty slots; press-to-stop starts on.
    pub fn new() -> Self {
        Self {
            pending: Arc::default(),
            pending_moves: Arc::default(),
            running_macro: Arc::default(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            pointer: PointerButtons::new(),
            pending_context: Arc::default(),
            visibility: Arc::default(),
            stop_raiser: Arc::new(|| {}),
            press_stops: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl Default for HostQueues {
    fn default() -> Self {
        Self::new()
    }
}

/// Every monitor rectangle the layout knows, in slot order (the rects
/// popup placement picks from).
pub fn monitor_rects(layout: &dyn MonitorLayout) -> Vec<DesktopRect> {
    layout.monitors().into_iter().map(|m| m.rect).collect()
}

/// What a spec update changed, for the minimal repaint/reshape path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecDelta {
    /// Desktop position changed (`x`/`y`).
    pub pos: bool,
    /// Face pixel size changed (`w`/`h`).
    pub size: bool,
    /// Corner radius changed (input shape needs rebuild even without geometry).
    pub radius: bool,
    /// Any paint-affecting field changed (radius counts — it shapes ink).
    pub style: bool,
    /// Hit-target arming changed (`input_enabled`).
    pub input: bool,
}

impl SpecDelta {
    /// Position and/or size changed — needs a MoveResize.
    pub fn geom(self) -> bool {
        self.pos || self.size
    }
}

/// Classify how `new` differs from `old` for host apply paths.
pub fn spec_delta(old: &OverlayButtonSpec, new: &OverlayButtonSpec) -> SpecDelta {
    let radius = sqyre_domain::f32_changed(old.face.corner_radius, new.face.corner_radius);
    SpecDelta {
        pos: old.face.x != new.face.x || old.face.y != new.face.y,
        size: old.face.w != new.face.w || old.face.h != new.face.h,
        radius,
        style: old.face.bg != new.face.bg
            || old.face.border != new.face.border
            || sqyre_domain::f32_changed(old.face.border_width, new.face.border_width)
            || radius
            || old.face.icon_glyph != new.face.icon_glyph
            || old.face.icon != new.face.icon
            || old.face.icon_hover != new.face.icon_hover
            || old.face.brand != new.face.brand
            || old.tip != new.tip
            || old.busy != new.busy,
        input: old.input_enabled != new.input_enabled,
    }
}

/// What a Win32 layered button redraws after a spec update.
#[cfg(any(target_os = "windows", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LayeredUpdate {
    /// Rebuild the rounded window region (size or radius changed).
    pub region: bool,
    /// Re-rasterize the face.
    pub repaint: bool,
    /// Move by re-blitting the cached pixels (position-only change).
    pub reblit: bool,
}

/// Decide a layered-window update from `delta`. A dragged button keeps its
/// live position, so its position change is ignored; with no cached pixels a
/// move repaints instead of re-blitting.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn layered_update(delta: SpecDelta, dragging: bool, has_cached: bool) -> LayeredUpdate {
    let region = delta.size || delta.radius;
    let moved = delta.pos && !dragging;
    let repaint = region || delta.style || (moved && !has_cached);
    LayeredUpdate {
        region,
        repaint,
        reblit: moved && has_cached && !repaint,
    }
}

/// True when `(x, y)` is inside the spec's rect (saturating right/bottom edge).
/// A zero-dimension spec hits a 1×1 box on purpose: window creation clamps to
/// `max(1)` too, so the test covers the window that actually exists.
pub fn spec_contains(spec: &OverlayButtonSpec, x: i32, y: i32) -> bool {
    let w = spec.face.w.max(1) as i32;
    let h = spec.face.h.max(1) as i32;
    x >= spec.face.x
        && y >= spec.face.y
        && x < spec.face.x.saturating_add(w)
        && y < spec.face.y.saturating_add(h)
}

/// Local-space hit test against a rounded rectangle of size `w`×`h`.
///
/// `(lx, ly)` are coordinates relative to the face top-left. Corners outside
/// the radius miss. Zero-size faces are never hit.
pub fn point_in_rounded_rect(lx: i32, ly: i32, w: u32, h: u32, radius: f32) -> bool {
    let w = w.max(1) as i32;
    let h = h.max(1) as i32;
    if lx < 0 || ly < 0 || lx >= w || ly >= h {
        return false;
    }
    let r = (radius.round().max(0.0) as i32).min(w / 2).min(h / 2);
    if r <= 0 {
        return true;
    }
    let (cx, cy) = if lx < r && ly < r {
        (r, r)
    } else if lx >= w - r && ly < r {
        (w - r, r)
    } else if lx < r && ly >= h - r {
        (r, h - r)
    } else if lx >= w - r && ly >= h - r {
        (w - r, h - r)
    } else {
        return true;
    };
    let dx = lx - cx;
    let dy = ly - cy;
    dx * dx + dy * dy <= r * r
}

/// Point inside the button's rounded rect (corners outside the radius miss).
pub fn spec_contains_rounded(spec: &OverlayButtonSpec, x: i32, y: i32) -> bool {
    if !spec_contains(spec, x, y) {
        return false;
    }
    point_in_rounded_rect(
        x - spec.face.x,
        y - spec.face.y,
        spec.face.w,
        spec.face.h,
        spec.face.corner_radius,
    )
}

/// Mapped tip fields used to decide whether `apply_specs` must re-show/hide.
pub struct TipRefreshInput<'a> {
    pub for_id: &'a str,
    pub text: &'a str,
    pub ui_scale: f32,
    pub mapped: bool,
}

/// Live tip text / scale for the tip's button after a specs update.
pub struct TipButtonView<'a> {
    pub text: &'a str,
    pub ui_scale: f32,
}

/// Returns `Some((id, show))` when a currently mapped tip must be refreshed.
///
/// `btn` is `None` when the tip's button was removed (caller handles hide via drop).
pub fn tip_refresh_decision(
    tip: TipRefreshInput<'_>,
    btn: Option<TipButtonView<'_>>,
) -> Option<(String, bool)> {
    if !tip.mapped {
        return None;
    }
    let btn = btn?;
    let text = btn.text.trim();
    if text.is_empty() {
        return Some((tip.for_id.to_string(), false));
    }
    if tip.text != text || (tip.ui_scale - btn.ui_scale).abs() > f32::EPSILON {
        return Some((tip.for_id.to_string(), true));
    }
    None
}

/// Place a hub satellite face at the current fan `t` (rested slot → hub origin).
///
/// `spec.face` must hold the **rested** (fully open) top-left when called.
pub fn place_hub_satellite_face(
    fan: &HubFanState,
    hub_geom: (i32, i32, u32, u32),
    spec: &mut OverlayButtonSpec,
) {
    let rest = (spec.face.x, spec.face.y);
    let (hx, hy, hw, hh) = hub_geom;
    let origin = hub_origin(hx, hy, hw, hh, spec.face.w, spec.face.h);
    let (x, y) = satellite_pos(fan.t, rest, origin);
    spec.face.x = x;
    spec.face.y = y;
    spec.input_enabled = fan.fully_open();
}

/// App sends rested satellite slots; remember them and place at the host fan `t`.
pub fn prepare_hub_satellite_spec(
    fan: &mut HubFanState,
    hub_geom: (i32, i32, u32, u32),
    spec: &mut OverlayButtonSpec,
) {
    if !is_hub_satellite_id(&spec.id) {
        return;
    }
    fan.remember_rest(&spec.id, spec.face.x, spec.face.y);
    place_hub_satellite_face(fan, hub_geom, spec);
}

/// Capture-omit / relocate / fan / found-map inputs for [`button_should_show`].
#[derive(Debug, Clone)]
pub struct GateVisibilityCtx {
    pub capture_omit: bool,
    pub relocate: bool,
    pub fan_open_or_traveling: bool,
    pub found: HashMap<String, bool>,
}

/// Whether a hosted button should be mapped right now.
pub fn button_should_show(id: &str, visibility_gated: bool, ctx: &GateVisibilityCtx) -> bool {
    let fan_show = !is_hub_satellite_id(id) || ctx.fan_open_or_traveling;
    !ctx.capture_omit
        && fan_show
        && (ctx.relocate || !visibility_gated || ctx.found.get(id).copied().unwrap_or(false))
}

/// Hold the screen while `wanted`: the session's pointer is known only then.
#[cfg(target_os = "linux")]
pub(crate) fn hold_screen(
    held: &mut Option<sqyre_ports::HeldSpan>,
    session: &dyn sqyre_ports::CaptureSession,
    wanted: bool,
) {
    if wanted {
        held.get_or_insert_with(|| session.hold());
    } else {
        *held = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::hub_fan::is_hub_satellite_id;

    pub(crate) fn spec() -> OverlayButtonSpec {
        OverlayButtonSpec {
            id: "b1".into(),
            macro_name: "m".into(),
            face: ButtonFace {
                x: 100,
                y: 200,
                w: 48,
                h: 48,
                bg: [10, 20, 30, 200],
                border: [255, 255, 255, 255],
                border_width: 2.0,
                corner_radius: 8.0,
                icon_glyph: '+',
                icon: [255, 255, 255, 255],
                icon_hover: [200, 200, 200, 255],
                brand: false,
            },
            tip: "hello".into(),
            ui_scale: 1.0,
            accent: sqyre_theme::BRAND_GOLD,
            busy: false,
            visibility_gated: false,
            input_enabled: true,
        }
    }

    #[test]
    fn spec_delta_classifies_changes() {
        let base = spec();
        assert_eq!(
            spec_delta(&base, &base),
            SpecDelta {
                pos: false,
                size: false,
                radius: false,
                style: false,
                input: false,
            }
        );

        let moved = OverlayButtonSpec {
            face: ButtonFace {
                x: base.face.x + 10,
                ..base.face
            },
            ..base.clone()
        };
        let d = spec_delta(&base, &moved);
        assert!(d.pos && !d.size && d.geom() && !d.radius && !d.style);

        let resized = OverlayButtonSpec {
            face: ButtonFace {
                w: base.face.w + 8,
                h: base.face.h + 8,
                ..base.face
            },
            ..base.clone()
        };
        let d = spec_delta(&base, &resized);
        assert!(d.size && !d.pos && d.geom() && !d.radius && !d.style);

        let rounded = OverlayButtonSpec {
            face: ButtonFace {
                corner_radius: base.face.corner_radius + 4.0,
                ..base.face
            },
            ..base.clone()
        };
        let d = spec_delta(&base, &rounded);
        assert!(d.radius && d.style && !d.geom());

        let near = OverlayButtonSpec {
            face: ButtonFace {
                corner_radius: base.face.corner_radius + f32::EPSILON / 2.0,
                ..base.face
            },
            ..base.clone()
        };
        assert_eq!(spec_delta(&base, &near), spec_delta(&base, &base));

        let thin = OverlayButtonSpec {
            face: ButtonFace {
                border_width: 0.25,
                ..base.face
            },
            ..base.clone()
        };
        let thinner = OverlayButtonSpec {
            face: ButtonFace {
                border_width: 0.25 + f32::EPSILON / 2.0,
                ..base.face
            },
            ..base.clone()
        };
        assert!(spec_delta(&thin, &thinner).style);

        let painted = OverlayButtonSpec {
            busy: true,
            ..base.clone()
        };
        let d = spec_delta(&base, &painted);
        assert!(d.style && !d.geom() && !d.radius && !d.input);

        let tinted = OverlayButtonSpec {
            face: ButtonFace {
                icon_hover: [1, 2, 3, 4],
                ..base.face
            },
            ..base.clone()
        };
        assert!(spec_delta(&base, &tinted).style);

        let rebordered = OverlayButtonSpec {
            face: ButtonFace {
                border_width: base.face.border_width + 2.0,
                ..base.face
            },
            ..base.clone()
        };
        let d = spec_delta(&base, &rebordered);
        assert!(
            d.style && !d.geom() && !d.radius && !d.input,
            "a border-width-only change repaints (overlay-buttons.md)"
        );

        let muted = OverlayButtonSpec {
            input_enabled: false,
            ..base.clone()
        };
        let d = spec_delta(&base, &muted);
        assert!(d.input && !d.geom() && !d.radius && !d.style);
    }

    #[test]
    fn layered_update_repaints_every_paint_change() {
        let base = spec();
        let mut thicker = base.clone();
        thicker.face.border_width = 4.0;
        let mut tinted = base.clone();
        tinted.face.icon_hover = [1, 2, 3, 4];
        for changed in [thicker, tinted] {
            let up = layered_update(spec_delta(&base, &changed), false, true);
            assert!(up.repaint && !up.region && !up.reblit);
        }
        let mut moved = base.clone();
        moved.face.x += 5;
        let d = spec_delta(&base, &moved);
        assert_eq!(
            layered_update(d, false, true),
            LayeredUpdate {
                region: false,
                repaint: false,
                reblit: true
            }
        );
        assert!(layered_update(d, false, false).repaint);
        assert_eq!(
            layered_update(d, true, true),
            LayeredUpdate {
                region: false,
                repaint: false,
                reblit: false
            },
            "a dragged button keeps its live position"
        );
        let mut rounder = base.clone();
        rounder.face.corner_radius = 20.0;
        let up = layered_update(spec_delta(&base, &rounder), false, true);
        assert!(up.region && up.repaint);
    }

    #[test]
    fn spec_contains_rect_edges() {
        let s = spec();
        assert!(spec_contains(&s, 100, 200));
        assert!(spec_contains(&s, 147, 247));
        assert!(!spec_contains(&s, 148, 200));
        assert!(!spec_contains(&s, 100, 248));
        assert!(!spec_contains(&s, 99, 200));
        assert!(!spec_contains(&s, 100, 199));
        let zero = OverlayButtonSpec {
            face: ButtonFace {
                w: 0,
                h: 0,
                ..s.face
            },
            ..s
        };
        assert!(spec_contains(&zero, 100, 200));
        assert!(!spec_contains(&zero, 101, 200));
    }

    #[test]
    fn spec_contains_rounded_skips_corners() {
        let mut s = spec();
        s.face.corner_radius = 24.0; // disk: radius is half of 48
        assert!(spec_contains_rounded(&s, 124, 224), "center");
        assert!(!spec_contains_rounded(&s, 100, 200), "top-left corner");
        assert!(!spec_contains_rounded(&s, 147, 200), "top-right corner");
        assert!(
            spec_contains_rounded(&s, 124, 200),
            "top middle of the disk"
        );
        s.face.corner_radius = 0.0;
        assert!(spec_contains_rounded(&s, 100, 200));
        assert!(!spec_contains_rounded(&s, 99, 200));
    }

    #[test]
    fn tip_refresh_tracks_text_and_scale() {
        let tip = TipRefreshInput {
            for_id: "b1",
            text: "hello",
            ui_scale: 1.0,
            mapped: true,
        };
        assert!(tip_refresh_decision(
            tip,
            Some(TipButtonView {
                text: "hello",
                ui_scale: 1.0,
            })
        )
        .is_none());
        assert_eq!(
            tip_refresh_decision(
                TipRefreshInput {
                    for_id: "b1",
                    text: "hello",
                    ui_scale: 1.0,
                    mapped: true,
                },
                Some(TipButtonView {
                    text: "world",
                    ui_scale: 1.0,
                })
            ),
            Some(("b1".into(), true))
        );
        assert_eq!(
            tip_refresh_decision(
                TipRefreshInput {
                    for_id: "b1",
                    text: "hello",
                    ui_scale: 1.0,
                    mapped: true,
                },
                Some(TipButtonView {
                    text: "  ",
                    ui_scale: 1.0,
                })
            ),
            Some(("b1".into(), false))
        );
        assert!(tip_refresh_decision(
            TipRefreshInput {
                for_id: "b1",
                text: "hello",
                ui_scale: 1.0,
                mapped: false,
            },
            Some(TipButtonView {
                text: "world",
                ui_scale: 1.0,
            })
        )
        .is_none());
    }

    #[test]
    fn button_should_show_respects_fan_omit_and_gate() {
        let mut ctx = GateVisibilityCtx {
            capture_omit: false,
            relocate: false,
            fan_open_or_traveling: false,
            found: HashMap::new(),
        };
        assert!(button_should_show("macro_a", false, &ctx));
        assert!(!button_should_show("__sqyre_hub_new_point", false, &ctx));
        ctx.fan_open_or_traveling = true;
        assert!(button_should_show("__sqyre_hub_new_point", false, &ctx));
        assert!(!button_should_show("gated", true, &ctx));
        ctx.found.insert("gated".into(), true);
        assert!(button_should_show("gated", true, &ctx));
        ctx.capture_omit = true;
        assert!(!button_should_show("gated", true, &ctx));
        ctx.capture_omit = false;
        ctx.found.insert("gated".into(), false);
        ctx.relocate = true;
        assert!(button_should_show("gated", true, &ctx));
    }

    #[test]
    fn monitor_rects_read_the_layout_in_slot_order() {
        let rects = [
            sqyre_ports::DesktopRect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            },
            sqyre_ports::DesktopRect {
                x: 1920,
                y: 0,
                w: 2560,
                h: 1440,
            },
        ];
        let layout = sqyre_ports::test_support::FixedMonitors::new(rects.to_vec());
        assert_eq!(monitor_rects(&layout), rects);
        let empty = sqyre_ports::test_support::FixedMonitors::new(vec![]);
        assert!(monitor_rects(&empty).is_empty());
    }

    #[test]
    fn prepare_hub_satellite_remembers_rest_and_places_closed() {
        let mut fan = HubFanState::default();
        let mut sat = OverlayButtonSpec {
            id: "__sqyre_hub_new_point".into(),
            face: ButtonFace {
                x: 200,
                y: 300,
                w: 40,
                h: 40,
                ..spec().face
            },
            ..spec()
        };
        assert!(is_hub_satellite_id(&sat.id));
        prepare_hub_satellite_spec(&mut fan, (100, 100, 48, 48), &mut sat);
        assert_eq!(fan.rest_of("__sqyre_hub_new_point"), Some((200, 300)));
        // Closed fan parks on hub origin.
        assert_eq!(sat.face.x, 100 + (48 - 40) / 2);
        assert_eq!(sat.face.y, 100 + (48 - 40) / 2);
        assert!(!sat.input_enabled);
    }
}
