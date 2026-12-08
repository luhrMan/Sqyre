//! Native X11 overlay buttons on a dedicated event thread.
//!
//! egui deferred/immediate viewports starve under fullscreen XWayland games on
//! GNOME (ROOT re-registration ~1 Hz). This path owns an override-redirect
//! window per button and reads ButtonPress/Release on its own `Display`, so
//! clicks do not wait for the egui ROOT frame.
//!
//! On a Wayland session the hit window keeps a rounded ShapeInput, so the
//! compositor delivers enter, hover, and clicks over the desktop and native
//! Wayland surfaces. `XQueryPointer` freezes once the pointer leaves XWayland,
//! so an always-empty input region gets no events there. ShapeInput is emptied
//! for the whole time `_NET_ACTIVE_WINDOW` is a foreign X11 client — a confined
//! game cursor would otherwise stop at the button edge — and those clicks /
//! hover are polled in X root coordinates. Enter/Leave are ignored during
//! click-through so emptying the shape cannot flash hover off. When focus
//! returns to native Wayland / Sqyre / unset, rounded ShapeInput is restored.
//! `XMapRaised` is also skipped for that whole period: restacking OR windows
//! over a focused XWayland client on Mutter drops held mouse buttons / freezes
//! the next drag (same reason relocate uses plain `XMapWindow` over games).
//!
//! # X11 safety (`HostState`)
//!
//! All Xlib/`xfixes` use on the host thread assumes:
//! - `display` is non-null, opened with `XOpenDisplay` on this thread only
//! - it is registered via [`register_secondary_x_display`] for its lifetime
//! - `gc` / `root` / `xfd` come from that display and stay valid until close
//! - every `Window` in `buttons` / `tip` was created on that display and is
//!   destroyed before `unregister_secondary_x_display` + `XCloseDisplay`
//!
//! Thin `x_*` helpers carry a single `SAFETY` contract; larger blocks document
//! the same invariant at the call boundary (see `x11_focus` for the same style).

use crate::host_common::{
    spec_contains, spec_contains_rounded, spec_delta, tip_refresh_decision, HostQueues,
    HotkeyChooserResult, HotkeyChooserSpec, OverlayButtonMove, OverlayButtonSpec, TipButtonView,
    TipRefreshInput,
};
use crate::host_handle::{ack_omit_hook, HostBackend, HostCmd, HostHandle, HostStartError};
use crate::raster::{self, tip_corner_px, ButtonPaint, TIP_BG_RGB, TIP_CORNER_PX};
use egui::Context as EguiContext;
use parking_lot::Mutex;
use sqyre_capture::{
    register_secondary_x_display, unregister_secondary_x_display, OVERLAY_TIP_WM_TITLE,
    OVERLAY_WM_TITLE,
};
use sqyre_ports::{event_log, mark_site, note};
use std::cell::Cell;
use std::collections::HashMap;
use std::os::fd::RawFd;
use std::os::raw::{c_char, c_int, c_long, c_uint, c_ulong};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};
use thiserror::Error;
use x11::xfixes::{
    XFixesCreateRegion, XFixesDestroyRegion, XFixesQueryExtension, XFixesQueryVersion,
    XFixesSetWindowShapeRegion,
};
use x11::xlib::{
    AllocNone, Below, Button1Mask, Button3Mask, ButtonPress, ButtonPressMask, ButtonRelease,
    ButtonReleaseMask, CWBackPixel, CWBackingStore, CWBorderPixel, CWColormap, CWEventMask,
    CWOverrideRedirect, CWSibling, CWStackMode, CurrentTime, Display, EnterNotify, EnterWindowMask,
    Expose, ExposureMask, False, GrabModeAsync, InputOnly, InputOutput, LSBFirst, LeaveNotify,
    LeaveWindowMask, MotionNotify, PointerMotionMask, StructureNotifyMask, Success, True,
    TrueColor, WhenMapped, Window, XAllocColor, XCloseDisplay, XColor, XConfigureWindow,
    XConnectionNumber, XCreateColormap, XCreateFontCursor, XCreateGC, XCreateImage, XCreateWindow,
    XDefaultColormap, XDefaultDepth, XDefaultRootWindow, XDefaultScreen, XDefaultVisual,
    XDefineCursor, XDestroyImage, XDestroyWindow, XDisplayHeight, XDisplayWidth, XEvent, XFlush,
    XFree, XFreeColormap, XFreeCursor, XFreeGC, XGetSelectionOwner, XGetWindowProperty,
    XGrabPointer, XInternAtom, XMapRaised, XMapWindow, XMatchVisualInfo, XMoveResizeWindow,
    XNextEvent, XOpenDisplay, XPending, XPutImage, XQueryPointer, XRectangle, XSelectInput,
    XSetWindowAttributes, XSetWindowBackground, XStoreName, XSync, XUndefineCursor, XUngrabPointer,
    XUnmapWindow, XVisualInfo, XWindowChanges, ZPixmap, XA_WINDOW,
};

mod chooser;
mod events;
mod geometry;
mod host_loop;
mod paint;
mod passthrough;
mod relocate;
mod visibility;

use chooser::*;
use events::*;
use passthrough::*;
use relocate::*;

/// `ShapeBounding` / `ShapeInput` from `X11/extensions/shapeconst.h`.
const SHAPE_BOUNDING: c_int = 0;
const SHAPE_INPUT: c_int = 2;

const POLL_IDLE_MS: u64 = 16;
const BUSY_TICK_MS: u64 = 50;
/// Hover this long before a polled (click-through) tip appears, so a game cursor
/// crossing the button does not flash one.
const PASSTHROUGH_TIP_DWELL: Duration = Duration::from_millis(300);
/// X11 cursorfont fleur (four-way move arrow).
const XC_FLEUR: c_uint = 52;
/// X11 cursorfont left pointer (normal arrow).
const XC_LEFT_PTR: c_uint = 68;
const BUTTON_LEFT: c_uint = 1;
const BUTTON_RIGHT: c_uint = 3;

/// Failure drawing the native X11 overlay.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum OverlayError {
    /// `XCreateWindow` returned no window for the named overlay surface.
    #[error("XCreateWindow failed for overlay {0}")]
    CreateWindow(&'static str),
}

/// Start the X11 host thread. Clicks enqueue into `pending` immediately (do not wait for ROOT).
pub(crate) fn start(queues: HostQueues) -> Result<HostHandle, HostStartError> {
    HostHandle::spawn(
        HostBackend::X11,
        "sqyre-x11-overlay",
        queues,
        ack_omit_hook,
        host_loop::host_loop,
    )
}

struct LiveButton {
    spec: OverlayButtonSpec,
    /// Painted face (`InputOutput`). Empty ShapeInput — clicks go to [`Self::hit`].
    /// 32-bit ARGB when composited (real translucency); 24-bit + XFixes
    /// Bounding fallback on bare X11.
    win: Window,
    /// Face paints through a 32-bit ARGB visual ([`HostState::argb`]).
    argb: bool,
    /// ARGB colormap owned by `win` (0 on the 24-bit path).
    face_colormap: c_ulong,
    /// Invisible full hit target. Transparent ARGB `InputOutput` (a real
    /// Wayland surface so clicks route over native windows); `InputOnly`
    /// fallback on servers without a 32-bit visual.
    hit: Window,
    /// ARGB colormap owned by `hit` (0 when `hit` is `InputOnly`).
    hit_colormap: c_ulong,
    armed: bool,
    hovered: bool,
    busy_phase: f32,
    /// Which Bounding the face window currently has, for paint ordering and
    /// the busy-union cache (see [`FaceBounding`]).
    face_bounding: Cell<FaceBounding>,
    mapped: bool,
}

/// Destroy a live button's face+hit windows and free their colormaps.
/// SAFETY: windows/colormaps were created on `display`.
unsafe fn destroy_live_button(display: *mut Display, live: &LiveButton) {
    // SAFETY: `live`'s windows/colormaps were created on `display`.
    unsafe {
        x_destroy_window(display, live.win);
        x_destroy_window(display, live.hit);
        if live.face_colormap != 0 {
            XFreeColormap(display, live.face_colormap);
        }
        if live.hit_colormap != 0 {
            XFreeColormap(display, live.hit_colormap);
        }
    }
}

/// Which Bounding the face window currently has.
///
/// PutImage into a shaped window is clipped by the current Bounding, so
/// paint order depends on whether the union is still applied (blit before
/// shrinking) or smaller chrome is (apply shape before blitting, so the
/// clipped blit covers ink that grew).
#[derive(Clone, Copy, PartialEq, Eq)]
enum FaceBounding {
    /// Idle chrome (icon + border ring) or the opaque rounded rect.
    Chrome,
    /// Busy orbit-union, valid for the current style/size.
    BusyUnion,
    /// Busy orbit-union still applied but invalidated by a spec/geometry
    /// change — repaint recomputes it if the button is still busy.
    BusyUnionStale,
}

struct TipWindow {
    win: Window,
    for_id: String,
    text: String,
    ui_scale: f32,
    w: u32,
    h: u32,
    mapped: bool,
}

/// X11 resources owned exclusively by the overlay host thread.
///
/// See module-level **X11 safety** for the invariants every `unsafe` call relies on.
struct HostState {
    display: *mut Display,
    /// Quiet connection for pointer samples only (never ConfigureWindow) — same
    /// pattern as [`sqyre_capture`] outline rubber-band.
    ptr_display: *mut Display,
    screen: c_int,
    root: Window,
    gc: *mut x11::xlib::_XGC,
    buttons: HashMap<String, LiveButton>,
    tip: Option<TipWindow>,
    chooser: Option<ChooserWindow>,
    /// Wayland click-absorb + fleur cursor while Overlay relocate is on.
    shield: Option<RelocateShield>,
    xfd: RawFd,
    pending: Arc<Mutex<Vec<String>>>,
    pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
    pending_chooser: Arc<Mutex<Option<HotkeyChooserResult>>>,
    pending_context: Arc<Mutex<Vec<crate::OverlayButtonContextAction>>>,
    /// Image-gate found map (id → show). Empty / missing → hide gated buttons.
    visibility: Arc<Mutex<HashMap<String, bool>>>,
    wake: Option<EguiContext>,
    relocate_mode: bool,
    /// Raise OR buttons above the Sqyre editor while relocating (see SetRelocateKeepAbove).
    relocate_keep_above: bool,
    drag: Option<DragState>,
    move_cursor: c_ulong,
    /// Normal arrow for the hotkey chooser (visible over games that hide the cursor).
    arrow_cursor: c_ulong,
    /// Skip Enter/Leave tip logic while mapping/stacking tip (avoids leave↔show loops).
    suppress_crossing: bool,
    /// 32-bit TrueColor visual for ARGB `InputOutput` windows (hit covers,
    /// relocate shield, translucent faces). `None` on bare X11, where ARGB
    /// would paint opaque black.
    argb: Option<ArgbVisual>,
    /// GC with depth 32 for PutImage into ARGB faces (`gc` is root-depth and
    /// would BadMatch). Created on the first ARGB face — a GC's depth comes
    /// from its creation drawable, and root is 24-bit.
    argb_gc: *mut x11::xlib::_XGC,
    /// Worker stop flag. A press during a run calls this without waiting for egui.
    run_stop: Arc<Mutex<sqyre_hotkeys::StopFlag>>,
    /// Shared with the app. Mirrored into [`HostState::press_stops`] each poll.
    press_stops_flag: Arc<AtomicBool>,
    /// Last loaded value of [`HostState::press_stops_flag`].
    press_stops: bool,
    /// Name in the running-macro slot, refreshed before events are drained.
    running_label: Option<String>,
    /// Detection grab asked the buttons to leave the screen until it finishes.
    capture_omit: bool,
    /// Wayland session where a foreign X11 window can wall a confined pointer.
    /// Hits stay interactive until [`HostState::click_through`] is set.
    passthrough_hits: bool,
    /// Hit ShapeInput is empty and clicks are polled. Set for the whole time a
    /// foreign X11 client owns `_NET_ACTIVE_WINDOW`; off when focus is native
    /// Wayland / Sqyre / unset so desktop hits stay interactive.
    click_through: bool,
    /// Previous `XQueryPointer` root position. `None` until the first sample,
    /// so the first read is not treated as motion.
    last_x11_pos: Option<(i32, i32)>,
    /// Previous portal cursor. Motion here with a frozen X pointer means the
    /// cursor left XWayland — but only when not still over a foreign X11 window
    /// (relative-mouse games freeze `XQueryPointer` while the portal still moves).
    last_portal_pos: Option<(i32, i32)>,
    /// Portal desktop coords match X root (within a small slack). Cleared when
    /// they disagree; gates using portal for hover while X is frozen (Cosmic
    /// stream space must not drive hit tests).
    portal_aligned: bool,
    /// Button under the polled cursor, when the hover started, and whether the
    /// dwell tip was already shown for this visit.
    passthrough_hover: Option<PassthroughHover>,
    /// Collapse the hub fan on a left-press that misses every hub chrome button.
    hub_fan_dismiss: bool,
    /// Previous left-button sample for [`Self::hub_fan_dismiss`] edge detect.
    last_hub_dismiss_btn1: bool,
    /// Previous left-button sample for chooser outside-click dismiss (grab may fail).
    last_chooser_dismiss_btn1: bool,
    /// Satellite travel progress (host-owned; does not wait on egui frames).
    hub_fan: crate::hub_fan::HubFanState,
}

/// 32-bit visual info shared by every ARGB window on this display.
#[derive(Clone, Copy)]
struct ArgbVisual {
    visual: *mut x11::xlib::Visual,
    depth: c_int,
    red_mask: u64,
    green_mask: u64,
    blue_mask: u64,
}

fn apply_specs(state: &mut HostState, specs: Vec<OverlayButtonSpec>) {
    let mut keep = std::collections::HashSet::new();
    for mut spec in specs {
        // App always sends rested satellite slots; host owns travel placement so
        // egui frames (throttled when unfocused) are not on the critical path.
        let hub_geom = geometry::hub_face_geom(state);
        crate::host_common::prepare_hub_satellite_spec(&mut state.hub_fan, hub_geom, &mut spec);
        let id = spec.id.clone();
        keep.insert(id.clone());
        let dragging = state.drag.as_ref().is_some_and(|d| d.id == id);
        let updated = if let Some(live) = state.buttons.get_mut(&id) {
            let delta = spec_delta(&live.spec, &spec);
            let geom_changed = delta.geom();
            let size_changed = delta.size;
            let radius_changed = delta.radius;
            let style_changed = delta.style;
            let input_changed = delta.input;
            let win = live.win;
            let hit = live.hit;
            // While relocating, keep the live drag position — app specs may still be stale.
            if geom_changed && !dragging {
                // SAFETY: HostState display invariant; face+hit created on this display.
                unsafe {
                    x_move_resize(
                        state.display,
                        hit,
                        spec.face.x,
                        spec.face.y,
                        spec.face.w,
                        spec.face.h,
                    );
                    x_move_resize(
                        state.display,
                        win,
                        spec.face.x,
                        spec.face.y,
                        spec.face.w,
                        spec.face.h,
                    );
                }
            } else if geom_changed && dragging {
                // Size/radius edits during drag: resize the face in place. Hit
                // stays empty + parked at the grab start until commit_drag.
                let (keep_x, keep_y) = (live.spec.face.x, live.spec.face.y);
                // SAFETY: HostState display invariant; face created on this display.
                unsafe {
                    x_move_resize(state.display, win, keep_x, keep_y, spec.face.w, spec.face.h);
                }
            }
            let (keep_x, keep_y) = (live.spec.face.x, live.spec.face.y);
            live.spec = spec;
            if dragging {
                live.spec.face.x = keep_x;
                live.spec.face.y = keep_y;
            }
            // Position-only moves (hub fan travel) keep the same pixel buffer —
            // only size/style invalidate the busy-union bounding.
            if size_changed || style_changed {
                // The applied union no longer matches the new style/size —
                // keep the flag so the idle repaint still orders blit-then-
                // shrink correctly, just marked stale for recompute.
                if live.face_bounding.get() == FaceBounding::BusyUnion {
                    live.face_bounding.set(FaceBounding::BusyUnionStale);
                }
            }
            // Hub fan animation MoveResizes four satellites every frame. Paint +
            // Shape* on position-only updates stalled XWayland (Bazzite etc.).
            let size_applied = size_changed && !dragging;
            Some((
                // Hit input tracks size + arming — not desktop position. Paint
                // re-derives the face Bounding from painted alpha, so style/fill
                // flips need no separate shape pass. Never re-arm hit while this
                // id is mid drag — begin_relocate_drag emptied it; transparent
                // faces (hub) used to restore a disk at the grab-start and freeze
                // the drag (face mid-screen, clicks hitting the old spot).
                !dragging && (size_applied || radius_changed || input_changed),
                style_changed || size_applied || (dragging && size_changed),
                live.spec.face.w,
                live.spec.face.h,
                live.spec.face.corner_radius,
            ))
        } else {
            // Create here so `spec` is not used after the update arm moves it.
            let create_t0 = std::time::Instant::now();
            let create_id = spec.id.clone();
            if let Ok(live) = create_button(state, spec) {
                let create_ms = create_t0.elapsed().as_secs_f32() * 1000.0;
                // Hub satellites used to be created on first open; keep a breadcrumb
                // if any single create is still expensive on this compositor.
                if create_ms >= 50.0 || create_id.starts_with("__sqyre_hub") {
                    note(&format!(
                        "overlay-x11: create_button id={create_id} took_ms={create_ms:.1}"
                    ));
                    mark_site(&format!("overlay-x11:create:{create_id}:{create_ms:.0}ms"));
                }
                sync_hit_input(
                    state,
                    live.hit,
                    live.spec.face.w,
                    live.spec.face.h,
                    live.spec.face.corner_radius,
                    live.spec.input_enabled,
                );
                paint::paint_button(state, &live, true);
                apply_button_cursor(state, live.hit, live.hovered);
                state.buttons.insert(live.spec.id.clone(), live);
            }
            None
        };
        if let Some((need_hit_input, need_paint, w, h, radius)) = updated {
            if need_hit_input {
                if let Some(live) = state.buttons.get(&id) {
                    sync_hit_input(state, live.hit, w, h, radius, live.spec.input_enabled);
                }
            }
            if need_paint {
                if let Some(live) = state.buttons.get(&id) {
                    paint::paint_button(state, live, true);
                    // Transparent faces re-derive hit after paint — but not while
                    // this id is mid-relocate drag (hit must stay empty until commit).
                    let dragging = state.drag.as_ref().is_some_and(|d| d.id == id);
                    if live.spec.face.bg[3] == 0 && !dragging {
                        sync_hit_input(
                            state,
                            live.hit,
                            live.spec.face.w,
                            live.spec.face.h,
                            live.spec.face.corner_radius,
                            live.spec.input_enabled,
                        );
                    }
                    // Do not XMapRaised here — restacking after busy/style updates
                    // broke hit-testing until windows were remapped (focus cycle).
                }
                // Tips disabled (see EnterNotify); never re-show from apply_specs
                // except when tip text / UI scale changed on the hovered button.
            }
        }
    }
    let tip_refresh = state.tip.as_ref().and_then(|tip| {
        tip_refresh_decision(
            TipRefreshInput {
                for_id: tip.for_id.as_str(),
                text: tip.text.as_str(),
                ui_scale: tip.ui_scale,
                mapped: tip.mapped,
            },
            state
                .buttons
                .get(tip.for_id.as_str())
                .map(|btn| TipButtonView {
                    text: btn.spec.tip.as_str(),
                    ui_scale: btn.spec.ui_scale,
                }),
        )
    });
    let drop_ids: Vec<String> = state
        .buttons
        .keys()
        .filter(|id| !keep.contains(*id))
        .cloned()
        .collect();
    for id in drop_ids {
        if state.drag.as_ref().is_some_and(|d| d.id == id) {
            cancel_drag(state);
        }
        if let Some(live) = state.buttons.remove(&id) {
            if state.tip.as_ref().is_some_and(|t| t.for_id == id) {
                hide_tip(state);
            }
            // SAFETY: HostState display invariant; face+hit created on this display.
            unsafe {
                destroy_live_button(state.display, &live);
            }
        }
    }
    if let Some((id, show)) = tip_refresh {
        if show && state.buttons.contains_key(&id) {
            show_tip_for(state, &id);
        } else {
            hide_tip(state);
        }
    }
    state.hub_fan.forget_missing(&keep);
    visibility::apply_gate_visibility(state);
    sync_relocate_shield(state);
    // SAFETY: HostState display invariant.
    unsafe {
        x_flush(state.display);
    }
}

fn button_event_mask(relocate: bool) -> c_long {
    let mut mask = ButtonPressMask | ButtonReleaseMask | EnterWindowMask | LeaveWindowMask;
    if relocate {
        mask |= PointerMotionMask;
    }
    mask
}

fn button_id_for_event_win(state: &HostState, win: Window) -> Option<String> {
    state
        .buttons
        .values()
        .find(|b| b.hit == win || b.win == win)
        .map(|b| b.spec.id.clone())
}

fn apply_button_cursor(state: &HostState, win: Window, hovered: bool) {
    // SAFETY: HostState display invariant; cursor created on this display.
    unsafe {
        if state.relocate_mode && hovered && state.move_cursor != 0 {
            XDefineCursor(state.display, win, state.move_cursor);
        } else {
            XUndefineCursor(state.display, win);
        }
    }
}

/// `XQueryPointer` on the root: position, Button1/3, and the child under the pointer.
#[derive(Clone, Copy)]
struct RootPointer {
    x: i32,
    y: i32,
    button1: bool,
    button3: bool,
    /// Direct child of the root that contains the pointer, or 0 when none does.
    child: Window,
}

/// Root pointer + Button1/3 on `display`. Round-trip — prefer quiet connection.
///
/// # Safety
/// `display` is null or an open Display used only on the calling thread.
unsafe fn query_pointer_root(display: *mut Display) -> Option<RootPointer> {
    // SAFETY: caller passes null or an open Display used only on this thread; null is
    // rejected below and all out-params point to live locals.
    unsafe {
        if display.is_null() {
            return None;
        }
        let root = XDefaultRootWindow(display);
        let mut root_ret: Window = 0;
        let mut child: Window = 0;
        let mut root_x = 0;
        let mut root_y = 0;
        let mut win_x = 0;
        let mut win_y = 0;
        let mut mask = 0u32;
        if XQueryPointer(
            display,
            root,
            &mut root_ret,
            &mut child,
            &mut root_x,
            &mut root_y,
            &mut win_x,
            &mut win_y,
            &mut mask,
        ) == 0
        {
            return None;
        }
        Some(RootPointer {
            x: root_x,
            y: root_y,
            button1: mask & Button1Mask != 0,
            button3: mask & Button3Mask != 0,
            child,
        })
    }
}

/// Invisible hit cover for one button: `(window, colormap)`.
///
/// Transparent ARGB `InputOutput` matching the relocate shield's pattern.
/// `InputOnly` gets no Wayland surface under XWayland, so the compositor
/// routes clicks to it only over other X windows — over native Wayland
/// windows (COSMIC, GNOME shell surfaces) presses were silently swallowed.
/// The colormap owns the ARGB visual and is freed when the window dies.
/// Without a compositing manager (`_NET_WM_CM_S<n>` unclaimed — bare X11)
/// an ARGB cover would paint black over the face, so keep `InputOnly` there.
///
/// # Safety
/// `state.display` must be the host-thread open Display.
unsafe fn create_hit_window(state: &HostState, spec: &OverlayButtonSpec) -> (Window, c_ulong) {
    let (w, h) = (spec.face.w.max(1), spec.face.h.max(1));
    // ARGB only pays off under a compositor (`state.argb` — XWayland or
    // X11 + picom); bare X11 would show the cover as an opaque black box.
    let Some(av) = state.argb else {
        // SAFETY: zeroed attrs, all fields set below before use.
        let mut attrs: XSetWindowAttributes = unsafe { std::mem::zeroed() };
        attrs.override_redirect = True;
        attrs.event_mask = button_event_mask(state.relocate_mode);
        // SAFETY: HostState display invariant.
        let hit = unsafe {
            XCreateWindow(
                state.display,
                state.root,
                spec.face.x,
                spec.face.y,
                w,
                h,
                0,
                0,
                InputOnly as c_uint,
                std::ptr::null_mut(),
                CWOverrideRedirect | CWEventMask,
                &mut attrs,
            )
        };
        return (hit, 0);
    };
    // SAFETY: HostState display invariant.
    unsafe {
        let colormap = XCreateColormap(state.display, state.root, av.visual, AllocNone);
        // SAFETY: zeroed attrs, all fields set below before use.
        let mut attrs: XSetWindowAttributes = std::mem::zeroed();
        attrs.override_redirect = True;
        attrs.colormap = colormap;
        attrs.border_pixel = 0;
        attrs.background_pixel = 0;
        attrs.backing_store = WhenMapped;
        attrs.event_mask = button_event_mask(state.relocate_mode);
        let hit = XCreateWindow(
            state.display,
            state.root,
            spec.face.x,
            spec.face.y,
            w,
            h,
            0,
            av.depth,
            InputOutput as c_uint,
            av.visual,
            CWOverrideRedirect
                | CWColormap
                | CWBorderPixel
                | CWBackPixel
                | CWBackingStore
                | CWEventMask,
            &mut attrs,
        );
        if hit == 0 {
            if colormap != 0 {
                XFreeColormap(state.display, colormap);
            }
            return (0, 0);
        }
        // Never painted: ARGB bg 0 keeps the cover invisible with full Bounding.
        register_overlay_window(state.display, state.root, hit, OVERLAY_WM_TITLE);
        (hit, colormap)
    }
}

/// Painted face window: `(win, argb, colormap)`.
///
/// Prefers the 32-bit ARGB visual ([`HostState::argb`]) so `bg` translucency
/// composites — the painted alpha *is* the shape, no XFixes Bounding needed.
/// Falls back to the default 24-bit visual (rounded Bounding clips the fill;
/// the raster treats any `bg[3] > 0` as opaque there).
///
/// # Safety
/// `state.display` must be the host-thread open Display.
unsafe fn create_face_window(
    state: &HostState,
    spec: &OverlayButtonSpec,
) -> Option<(Window, bool, c_ulong)> {
    let (w, h) = (spec.face.w.max(1), spec.face.h.max(1));
    if let Some(av) = state.argb {
        // SAFETY: HostState display invariant; `attrs` fields all set below.
        unsafe {
            let colormap = XCreateColormap(state.display, state.root, av.visual, AllocNone);
            let mut attrs: XSetWindowAttributes = std::mem::zeroed();
            attrs.colormap = colormap;
            // Transparent backing: a solid bg pixel would square-flash on Expose.
            attrs.background_pixel = 0;
            attrs.border_pixel = 0;
            attrs.override_redirect = True;
            attrs.backing_store = WhenMapped;
            attrs.event_mask =
                ExposureMask | StructureNotifyMask | button_event_mask(state.relocate_mode);
            let win = XCreateWindow(
                state.display,
                state.root,
                spec.face.x,
                spec.face.y,
                w,
                h,
                0,
                av.depth,
                InputOutput as c_uint,
                av.visual,
                CWColormap
                    | CWBackPixel
                    | CWBorderPixel
                    | CWOverrideRedirect
                    | CWBackingStore
                    | CWEventMask,
                &mut attrs,
            );
            if win != 0 {
                return Some((win, true, colormap));
            }
            if colormap != 0 {
                XFreeColormap(state.display, colormap);
            }
        }
    }
    // 24-bit fallback. Transparent fill still needs a backing pixel for any
    // unshaped flecks / Expose.
    let bg_rgb = if spec.face.bg[3] > 0 {
        [spec.face.bg[0], spec.face.bg[1], spec.face.bg[2]]
    } else {
        [0, 0, 0]
    };
    let bg_pixel = alloc_color(state, bg_rgb);
    // SAFETY: HostState display invariant; `attrs` fields all set below.
    unsafe {
        let mut attrs: XSetWindowAttributes = std::mem::zeroed();
        attrs.background_pixel = bg_pixel;
        attrs.border_pixel = bg_pixel;
        attrs.override_redirect = True;
        attrs.backing_store = WhenMapped;
        // Button events as fallback if stacking ever puts face above hit.
        attrs.event_mask =
            ExposureMask | StructureNotifyMask | button_event_mask(state.relocate_mode);
        let win = XCreateWindow(
            state.display,
            state.root,
            spec.face.x,
            spec.face.y,
            w,
            h,
            0,
            XDefaultDepth(state.display, state.screen),
            InputOutput as c_uint,
            XDefaultVisual(state.display, state.screen),
            CWBackPixel | CWBorderPixel | CWOverrideRedirect | CWBackingStore | CWEventMask,
            &mut attrs,
        );
        if win == 0 {
            None
        } else {
            Some((win, false, 0))
        }
    }
}

fn create_button(
    state: &mut HostState,
    spec: OverlayButtonSpec,
) -> Result<LiveButton, OverlayError> {
    // SAFETY: HostState display invariant — create/configure/map on this thread's Display.
    // Face paints chrome; the transparent hit cover sits above it (invisible, owns
    // pointer). Putting face on top + empty ShapeInput used to work until
    // busy-spinner shape churn made the face eat clicks on XWayland/Mutter with
    // no ButtonPress selected.
    let (hit, hit_colormap, win, face_argb, face_colormap) = unsafe {
        let (hit, hit_colormap) = create_hit_window(state, &spec);
        if hit == 0 {
            return Err(OverlayError::CreateWindow("button"));
        }
        let Some((win, argb, face_colormap)) = create_face_window(state, &spec) else {
            x_destroy_window(state.display, hit);
            if hit_colormap != 0 {
                XFreeColormap(state.display, hit_colormap);
            }
            return Err(OverlayError::CreateWindow("button face"));
        };
        register_overlay_window(state.display, state.root, win, OVERLAY_WM_TITLE);
        paint::apply_empty_input_shape(state.display, win);
        // Shape the hit before map. A full-window region on the first commit
        // is the cursor wall; click-through stays empty, everything else is
        // the rounded target the compositor can deliver events to.
        if state.passthrough_hits && state.click_through {
            paint::apply_empty_input_shape(state.display, hit);
        } else {
            paint::apply_hit_rounded_input(
                state.display,
                hit,
                spec.face.w,
                spec.face.h,
                spec.face.corner_radius,
            );
        }
        x_select_button_input(state.display, hit, state.relocate_mode);
        (hit, hit_colormap, win, argb, face_colormap)
    };
    // PutImage into a 32-bit face needs a depth-32 GC (the root `gc` is 24-bit
    // and would BadMatch). One GC serves every ARGB face on this screen.
    if face_argb && state.argb_gc.is_null() {
        // SAFETY: `win` is a live depth-32 window on the host-thread display.
        state.argb_gc = unsafe { XCreateGC(state.display, win, 0, std::ptr::null_mut()) };
    }
    // Do not MapRaised gated buttons until the found-map says so — mapping here
    // then relying on apply_gate_visibility left a visible flash (and ghosts if
    // the mapped flag ever drifted).
    // Mapping during capture-omit, then unmapping in apply_gate_visibility,
    // flashes the button while a macro is hiding it.
    // Closed hub satellites stay created-but-unmapped (warm for the next open).
    let map_now = crate::host_common::button_should_show(
        &spec.id,
        spec.visibility_gated,
        &crate::host_common::GateVisibilityCtx {
            capture_omit: state.capture_omit,
            relocate: state.relocate_mode,
            fan_open_or_traveling: state.hub_fan.open_or_traveling(),
            found: state.visibility.lock().clone(),
        },
    );
    if map_now {
        // MapRaised when relocate keep-above: buttons must sit above the Sqyre
        // editor (same XWayland stack). Plain Map otherwise — raising over a
        // fullscreen XWayland game latches a freeze on the next drag.
        // SAFETY: HostState display invariant; face+hit just created on this display.
        unsafe {
            if state.relocate_mode && state.relocate_keep_above {
                XMapRaised(state.display, win);
                XMapRaised(state.display, hit);
            } else {
                XMapWindow(state.display, win);
                XMapWindow(state.display, hit);
            }
        }
        mark_site(&format!("overlay-x11:map:{}", spec.id));
        note(&format!(
            "overlay-x11: mapped id={} {}x{}+{}+{} (face+hit)",
            spec.id, spec.face.w, spec.face.h, spec.face.x, spec.face.y
        ));
    } else {
        mark_site(&format!("overlay-x11:create-hidden:{}", spec.id));
        note(&format!(
            "overlay-x11: created-hidden id={} {}x{}+{}+{} (gated)",
            spec.id, spec.face.w, spec.face.h, spec.face.x, spec.face.y
        ));
    }
    Ok(LiveButton {
        spec,
        win,
        argb: face_argb,
        face_colormap,
        hit,
        hit_colormap,
        armed: false,
        hovered: false,
        busy_phase: 0.0,
        face_bounding: Cell::new(FaceBounding::Chrome),
        mapped: map_now,
    })
}

fn raise_hit_above_face(display: *mut Display, hit: Window, face: Window) {
    // SAFETY: caller passes host-thread display and live face+hit for one button.
    unsafe {
        XMapRaised(display, face);
        XMapRaised(display, hit);
    }
}

fn fire_overlay_click(state: &mut HostState, id: &str, macro_name: String) {
    mark_site(&format!("overlay-x11:click:{id}"));
    note(&format!("overlay-x11: click id={id} macro={macro_name}"));
    event_log(
        "SQYRE_OVERLAY",
        &[
            ("click", "press"),
            ("id", id),
            ("name", macro_name.as_str()),
        ],
    );
    {
        let mut q = state.pending.lock();
        // Hub expand/collapse is a toggle. Under a slow UI wake, stacked presses
        // invert the fan before the first drain lands — keep at most one.
        // Outside-click dismiss is likewise coalesced (closing twice is a no-op).
        if crate::host_press::should_coalesce_hub_click(&q, &macro_name) {
            note("overlay-x11: coalesce hub toggle (already queued)");
            event_log("SQYRE_OVERLAY", &[("click", "coalesce"), ("id", id)]);
        } else {
            q.push(macro_name);
        }
    }
    // Macro mouse/focus often restacks the game above us — re-raise now.
    visibility::raise_all_hits(state);
    if let Some(ctx) = &state.wake {
        crate::pending_wake::OVERLAY_WAKER.wake_until_drained(ctx, &state.pending);
    }
}

fn show_tip_for(state: &mut HostState, button_id: &str) {
    let Some(btn) = state.buttons.get(button_id) else {
        return;
    };
    let tip_text = btn.spec.tip.trim().to_string();
    if tip_text.is_empty() {
        hide_tip(state);
        return;
    }
    let ui_scale = btn.spec.ui_scale.max(0.01);
    let btn_x = btn.spec.face.x;
    let btn_y = btn.spec.face.y;
    let btn_w = btn.spec.face.w as i32;
    let btn_h = btn.spec.face.h as i32;
    let (tw, th, rgba) = raster::rasterize_tip(&tip_text, ui_scale);
    if tw == 0 || th == 0 || rgba.is_empty() {
        hide_tip(state);
        return;
    }
    // Prefer centered under the button; flip above and clamp so the tip stays
    // on the button's monitor (edge-docked hub satellites especially).
    let mon = crate::os_popup::monitor_for_point(btn_x + btn_w / 2, btn_y + btn_h / 2);
    let (tip_x, tip_y) = crate::os_popup::place_tip_near_button(
        btn_x, btn_y, btn_w, btn_h, tw as i32, th as i32, mon,
    );

    let need_new = state
        .tip
        .as_ref()
        .map(|t| t.w != tw || t.h != th)
        .unwrap_or(true);
    if need_new {
        if let Some(old) = state.tip.take() {
            // SAFETY: HostState display invariant; tip win created on this display.
            unsafe {
                x_destroy_window(state.display, old.win);
            }
        }
        match create_tip_window(state, tip_x, tip_y, tw, th, ui_scale) {
            Ok(win) => {
                state.tip = Some(TipWindow {
                    win,
                    for_id: button_id.to_string(),
                    text: tip_text.clone(),
                    ui_scale,
                    w: tw,
                    h: th,
                    mapped: true,
                });
            }
            Err(e) => {
                note(&format!("overlay-x11: tip create failed: {e}"));
                return;
            }
        }
    } else if let Some(tip) = state.tip.as_mut() {
        tip.for_id = button_id.to_string();
        tip.text = tip_text.clone();
        tip.ui_scale = ui_scale;
        // SAFETY: HostState display invariant; tip.win is live on this display.
        unsafe {
            x_move_resize(state.display, tip.win, tip_x, tip_y, tw, th);
            XMapWindow(state.display, tip.win);
        }
        tip.mapped = true;
    }
    if let Some(tip) = state.tip.as_ref() {
        paint::apply_tip_shape(state.display, tip.win, tip.w, tip.h, tip.ui_scale);
        paint::blit_rgba(state, tip.win, tip.w, tip.h, &rgba, false);
        // Keep tip under button hits. ConfigureWindow can synthesize Leave/Enter —
        // suppress crossing and discard those events before re-enabling tip logic.
        state.suppress_crossing = true;
        stack_tip_below_buttons(state);
        // SAFETY: HostState display invariant.
        unsafe {
            x_flush(state.display);
        }
        discard_pending_crossing(state);
        state.suppress_crossing = false;
    }
}

fn stack_tip_below_buttons(state: &HostState) {
    let Some(tip) = state.tip.as_ref() else {
        return;
    };
    let Some(sibling) = state.buttons.values().next().map(|b| b.hit) else {
        return;
    };
    // SAFETY: tip + sibling are live windows on this display.
    unsafe {
        let mut changes: XWindowChanges = std::mem::zeroed();
        changes.sibling = sibling;
        changes.stack_mode = Below as c_int;
        XConfigureWindow(
            state.display,
            tip.win,
            (CWSibling | CWStackMode) as c_uint,
            &mut changes,
        );
    }
}

/// Drop Enter/Leave already queued after tip map/stack (prevents tip show↔hide loops).
fn discard_pending_crossing(state: &mut HostState) {
    loop {
        // SAFETY: HostState display invariant.
        let pending = unsafe { XPending(state.display) };
        if pending <= 0 {
            break;
        }
        // SAFETY: `XEvent` is a C union of POD structs; all-zero is a valid value.
        let mut event: XEvent = unsafe { std::mem::zeroed() };
        // SAFETY: event written by XNextEvent before type check.
        unsafe {
            XNextEvent(state.display, &mut event);
        }
        let ty = event.get_type();
        if ty == EnterNotify || ty == LeaveNotify {
            continue;
        }
        // Put non-crossing events back by handling them inline is hard; re-queue via
        // XPutBackEvent so ButtonPress/etc. are not lost.
        // SAFETY: event was just received on this display.
        unsafe {
            x11::xlib::XPutBackEvent(state.display, &mut event);
        }
        break;
    }
}

fn hide_tip(state: &mut HostState) {
    let Some(tip) = state.tip.as_mut() else {
        return;
    };
    if !tip.mapped {
        tip.for_id.clear();
        tip.text.clear();
        return;
    }
    let tip_win = tip.win;
    tip.mapped = false;
    tip.for_id.clear();
    tip.text.clear();
    state.suppress_crossing = true;
    // SAFETY: HostState display invariant; tip.win is mapped on this display.
    unsafe {
        x_unmap(state.display, tip_win);
        x_flush(state.display);
    }
    discard_pending_crossing(state);
    state.suppress_crossing = false;
}

fn create_tip_window(
    state: &HostState,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    ui_scale: f32,
) -> Result<Window, OverlayError> {
    let bg_pixel = alloc_color(state, TIP_BG_RGB);
    // SAFETY: HostState display invariant — tip window lifecycle matches buttons.
    unsafe {
        let mut attrs: XSetWindowAttributes = std::mem::zeroed();
        attrs.background_pixel = bg_pixel;
        attrs.border_pixel = bg_pixel;
        attrs.override_redirect = True;
        attrs.backing_store = WhenMapped;
        // No pointer events — tip is visual-only (empty ShapeInput below).
        attrs.event_mask = ExposureMask;
        let win = XCreateWindow(
            state.display,
            state.root,
            x,
            y,
            w.max(1),
            h.max(1),
            0,
            XDefaultDepth(state.display, state.screen),
            InputOutput as c_uint,
            XDefaultVisual(state.display, state.screen),
            CWBackPixel | CWBorderPixel | CWOverrideRedirect | CWBackingStore | CWEventMask,
            &mut attrs,
        );
        if win == 0 {
            return Err(OverlayError::CreateWindow("tip"));
        }
        register_overlay_window(state.display, state.root, win, OVERLAY_TIP_WM_TITLE);
        paint::apply_tip_shape(state.display, win, w, h, ui_scale);
        // Map without raising — show_tip stacks tip below button hits.
        XMapWindow(state.display, win);
        XFlush(state.display);
        Ok(win)
    }
}

fn destroy_all(state: &mut HostState) {
    cancel_drag(state);
    hide_chooser(state, None);
    hide_tip(state);
    destroy_relocate_shield(state);
    if let Some(tip) = state.tip.take() {
        // SAFETY: HostState display invariant; tip win created on this display.
        unsafe {
            x_destroy_window(state.display, tip.win);
        }
    }
    for (_, live) in state.buttons.drain() {
        // SAFETY: HostState display invariant; face+hit created on this display.
        unsafe {
            destroy_live_button(state.display, &live);
        }
    }
    if !state.argb_gc.is_null() {
        // SAFETY: created on an ARGB face of this display; freed once here.
        unsafe {
            x_free_gc(state.display, state.argb_gc);
        }
        state.argb_gc = std::ptr::null_mut();
    }
    if state.move_cursor != 0 {
        // SAFETY: cursor from XCreateFontCursor on this display; not used after.
        unsafe {
            XFreeCursor(state.display, state.move_cursor);
        }
        state.move_cursor = 0;
    }
    if state.arrow_cursor != 0 {
        // SAFETY: cursor from XCreateFontCursor on this display; not used after.
        unsafe {
            XFreeCursor(state.display, state.arrow_cursor);
        }
        state.arrow_cursor = 0;
    }
    // SAFETY: HostState display invariant; flushes outstanding requests before close.
    unsafe {
        x_sync(state.display);
    }
}

fn alloc_color(state: &HostState, rgb: [u8; 3]) -> c_ulong {
    // SAFETY: HostState display invariant.
    unsafe {
        let cmap = XDefaultColormap(state.display, state.screen);
        let mut color = XColor {
            pixel: 0,
            red: (rgb[0] as u16) << 8,
            green: (rgb[1] as u16) << 8,
            blue: (rgb[2] as u16) << 8,
            flags: 0,
            pad: 0,
        };
        if XAllocColor(state.display, cmap, &mut color) != 0 {
            color.pixel
        } else {
            // Fallback: pack assuming 24-bit TrueColor common on XWayland.
            ((rgb[0] as c_ulong) << 16) | ((rgb[1] as c_ulong) << 8) | (rgb[2] as c_ulong)
        }
    }
}

// --- Thin Xlib wrappers (HostState display / window invariants) ---------------

/// # Safety
/// `display` is a live host-thread connection; `win` was created on it and not yet destroyed.
unsafe fn x_select_button_input(display: *mut Display, win: Window, relocate: bool) {
    // SAFETY: caller guarantees a live `display` and an undestroyed `win` on it.
    unsafe {
        XSelectInput(display, win, button_event_mask(relocate));
    }
}

/// Face is InputOutput — keep Expose/StructureNotify with button masks.
///
/// # Safety
/// `display` is a live host-thread connection; `win` was created on it and not yet destroyed.
unsafe fn x_select_face_input(display: *mut Display, win: Window, relocate: bool) {
    // SAFETY: caller guarantees a live `display` and an undestroyed `win` on it.
    unsafe {
        XSelectInput(
            display,
            win,
            ExposureMask | StructureNotifyMask | button_event_mask(relocate),
        );
    }
}

/// # Safety
/// `display` is a live host-thread connection (see module docs).
unsafe fn x_flush(display: *mut Display) {
    // SAFETY: caller guarantees `display` is open and used only on this thread.
    unsafe {
        XFlush(display);
    }
}

/// # Safety
/// `display` is live; `win` was created on it and not yet destroyed.
unsafe fn x_destroy_window(display: *mut Display, win: Window) {
    // SAFETY: caller guarantees a live `display` and an undestroyed `win` on it.
    unsafe {
        XDestroyWindow(display, win);
    }
}

/// # Safety
/// `display` is live; `win` was created on it and not yet destroyed.
unsafe fn x_move_resize(display: *mut Display, win: Window, x: i32, y: i32, w: u32, h: u32) {
    // SAFETY: caller guarantees a live `display` and an undestroyed `win` on it.
    unsafe {
        XMoveResizeWindow(display, win, x, y, w, h);
    }
}

/// # Safety
/// `display` is live; `win` was created on it and not yet destroyed.
unsafe fn x_unmap(display: *mut Display, win: Window) {
    // SAFETY: caller guarantees a live `display` and an undestroyed `win` on it.
    unsafe {
        XUnmapWindow(display, win);
    }
}

/// # Safety
/// `display` is a live connection used only on this thread.
unsafe fn x_sync(display: *mut Display) {
    // SAFETY: caller guarantees `display` is open and used only on this thread.
    unsafe {
        XSync(display, False);
    }
}

/// # Safety
/// `display` is live; `gc` was created with XCreateGC on it and is not used after this call.
unsafe fn x_free_gc(display: *mut Display, gc: *mut x11::xlib::_XGC) {
    // SAFETY: caller guarantees a live `display` and an unfreed `gc` created on it.
    unsafe {
        XFreeGC(display, gc);
    }
}

/// # Safety
/// `display` came from XOpenDisplay on this thread and is not used after return.
unsafe fn x_close_display(display: *mut Display) {
    // SAFETY: caller guarantees an open, non-null `display` with no further use.
    unsafe {
        XCloseDisplay(display);
    }
}

/// # Safety
/// `display` is a live host-thread connection and `win` was created on it.
/// Overlay window `title` plus the EWMH notification-type and skip-taskbar props.
// SAFETY: caller guarantees a live `display` and a created `win` on `root`.
unsafe fn register_overlay_window(display: *mut Display, root: Window, win: Window, title: &str) {
    let c_title = std::ffi::CString::new(title).unwrap_or_default();
    // SAFETY: `display`/`win`/`root` invariants come from the caller; `c_title` is NUL-terminated.
    unsafe {
        XStoreName(display, win, c_title.as_ptr());
        set_net_wm_type_notification(display, win);
        set_skip_taskbar_state(display, root, win);
    }
}

unsafe fn set_net_wm_type_notification(display: *mut Display, win: Window) {
    // SAFETY: caller guarantees live `display`/`win`; atom names are NUL-terminated C
    // literals and `val` outlives the XChangeProperty call (1 element, format 32).
    unsafe {
        let ty = XInternAtom(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), False);
        let notification =
            XInternAtom(display, c"_NET_WM_WINDOW_TYPE_NOTIFICATION".as_ptr(), False);
        if ty == 0 || notification == 0 {
            return;
        }
        let mut val: c_ulong = notification as c_ulong;
        x11::xlib::XChangeProperty(
            display,
            win,
            ty,
            x11::xlib::XA_ATOM,
            32,
            x11::xlib::PropModeReplace,
            (&mut val as *mut c_ulong).cast::<u8>(),
            1,
        );
    }
}

/// # Safety
/// `display` is a live host-thread connection, `root` is its root, and `win` was created on it.
unsafe fn set_skip_taskbar_state(display: *mut Display, root: Window, win: Window) {
    // SAFETY: caller guarantees live `display`/`root`/`win`; `atoms` outlives XChangeProperty
    // (3 elements, format 32) and the zeroed `XEvent` is a valid POD union value.
    unsafe {
        let state = XInternAtom(display, c"_NET_WM_STATE".as_ptr(), False);
        let skip_taskbar = XInternAtom(display, c"_NET_WM_STATE_SKIP_TASKBAR".as_ptr(), False);
        let skip_pager = XInternAtom(display, c"_NET_WM_STATE_SKIP_PAGER".as_ptr(), False);
        let above = XInternAtom(display, c"_NET_WM_STATE_ABOVE".as_ptr(), False);
        if state == 0 || skip_taskbar == 0 {
            return;
        }
        let mut atoms: [c_ulong; 3] = [
            skip_taskbar as c_ulong,
            skip_pager as c_ulong,
            above as c_ulong,
        ];
        x11::xlib::XChangeProperty(
            display,
            win,
            state,
            x11::xlib::XA_ATOM,
            32,
            x11::xlib::PropModeReplace,
            atoms.as_mut_ptr().cast::<u8>(),
            3,
        );
        // Also ClientMessage for WMs that ignore property until mapped.
        let mut ev: XEvent = std::mem::zeroed();
        {
            let c = &mut ev.client_message;
            c.type_ = x11::xlib::ClientMessage;
            c.window = win;
            c.message_type = state;
            c.format = 32;
            c.data.set_long(0, 1); // _NET_WM_STATE_ADD
            c.data.set_long(1, skip_taskbar as c_long);
            c.data.set_long(2, above as c_long);
            c.data.set_long(3, 1);
        }
        x11::xlib::XSendEvent(
            display,
            root,
            False,
            (x11::xlib::SubstructureNotifyMask | x11::xlib::SubstructureRedirectMask) as c_long,
            &mut ev,
        );
    }
}

fn wait_x_or_timeout(xfd: RawFd, timeout_ms: u64) {
    let mut fds = libc::pollfd {
        fd: xfd,
        events: libc::POLLIN,
        revents: 0,
    };
    // SAFETY: `xfd` is XConnectionNumber for the live host Display; poll only reads readiness.
    unsafe {
        libc::poll(&mut fds, 1, timeout_ms as c_int);
    }
}

use crate::host_press::{overlay_press_kind, OverlayPressKind};

/// Rounded input, or empty while [`HostState::click_through`] is on.
fn sync_hit_input(
    state: &HostState,
    hit: Window,
    w: u32,
    h: u32,
    radius: f32,
    input_enabled: bool,
) {
    if (state.passthrough_hits && state.click_through) || !input_enabled {
        paint::apply_empty_input_shape(state.display, hit);
    } else {
        paint::apply_hit_rounded_input(state.display, hit, w, h, radius);
    }
}

/// Shared press path for X events and Wayland cursor polling.
fn on_overlay_press(state: &mut HostState, id: &str) {
    hide_tip(state);
    let running = state
        .running_label
        .as_deref()
        .is_some_and(|name| !name.trim().is_empty());
    let (busy, armed, input_enabled) = state
        .buttons
        .get(id)
        .map(|btn| (btn.spec.busy, btn.armed, btn.spec.input_enabled))
        .unwrap_or((false, false, true));
    if !input_enabled {
        mark_site(&format!("overlay-x11:press-disabled:{id}"));
        note(&format!("overlay-x11: press-disabled id={id}"));
        return;
    }
    match overlay_press_kind(state.press_stops, running, busy, armed) {
        OverlayPressKind::Stop => {
            mark_site(&format!("overlay-x11:press-stop:{id}"));
            note(&format!("overlay-x11: press-stop id={id}"));
            state.run_stop.lock().request_stop();
        }
        OverlayPressKind::IgnoreBusy => {
            mark_site(&format!("overlay-x11:press-busy:{id}"));
            note(&format!("overlay-x11: press-busy-ignore id={id}"));
        }
        OverlayPressKind::IgnoreArmed => {}
        OverlayPressKind::Fire => {
            // Fire on press. Waiting for release lost clicks when the game
            // restacked or hide_tip unmapped under the pointer (no grab).
            let queued = state.buttons.get_mut(id).map(|btn| {
                btn.armed = true;
                (btn.spec.id.clone(), btn.spec.macro_name.clone())
            });
            if let Some((click_id, macro_name)) = queued {
                fire_overlay_click(state, &click_id, macro_name);
            }
        }
    }
}

/// Collapse the hub fan when a global left-press misses every hub chrome button.
///
/// Runs on the overlay host thread so dismiss still works while a game owns
/// focus (egui frames may not wake). `ptr` is the relocate/pointer poll sample.
fn poll_hub_fan_outside_dismiss(state: &mut HostState, ptr: Option<(i32, i32, bool)>) {
    let (x, y, btn1) = match ptr {
        Some(p) => p,
        None => {
            let btn1 = sqyre_hotkeys::left_button_down();
            let dpy = if !state.ptr_display.is_null() {
                state.ptr_display
            } else {
                state.display
            };
            // SAFETY: quiet or host display is open on this thread.
            let Some(p) = (unsafe { query_pointer_root(dpy) }) else {
                state.last_hub_dismiss_btn1 = btn1;
                return;
            };
            (p.x, p.y, btn1 || p.button1)
        }
    };
    if !crate::hub_dismiss::rising_edge(btn1, &mut state.last_hub_dismiss_btn1) {
        return;
    }
    // Include traveling satellites (input_enabled is false mid-fan) so an
    // outside-dismiss does not fire when the pointer is still over chrome.
    if crate::hub_dismiss::hub_chrome_contains_specs(
        state.buttons.values().map(|btn| (btn.mapped, &btn.spec)),
        x,
        y,
    ) {
        return;
    }
    note(&format!(
        "overlay-x11: hub fan dismiss (outside) at {x},{y}"
    ));
    mark_site("overlay-x11:hub-dismiss=outside");
    fire_overlay_click(
        state,
        sqyre_persist::QUICK_ACCESS_HUB_DISMISS,
        sqyre_persist::QUICK_ACCESS_HUB_DISMISS.into(),
    );
}

#[cfg(test)]
mod tests;
