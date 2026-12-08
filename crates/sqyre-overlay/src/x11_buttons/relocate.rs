//! Relocate-mode drag and the Wayland click-absorb shield for the X11 overlay host.

use super::*;

pub(super) struct DragState {
    pub(super) id: String,
    /// Pointer offset from button top-left in root coordinates.
    pub(super) grab_dx: i32,
    pub(super) grab_dy: i32,
    pub(super) start_x: i32,
    pub(super) start_y: i32,
    /// Motion events handled while relocating (diag / coalesce).
    pub(super) motion_n: u32,
    /// Last face Configure position (coalesced visual follow).
    pub(super) face_x: i32,
    pub(super) face_y: i32,
    /// Face ConfigureWindow calls this drag (should stay ≪ motion_n).
    pub(super) face_cfg_n: u32,
    /// After press we XUngrabPointer and poll — MotionNotify may stop once the
    /// pointer leaves the parked hit (required to avoid in-game grab freeze).
    pub(super) poll_track: bool,
}

/// Full-desktop transparent InputOutput cover whose ShapeInput is only the button
/// rects. InputOnly was rejected by runtime: presses stayed on poll-hit (Mutter
/// never delivered pointer to InputOnly over Wayland). Matches selection cover.
pub(super) struct RelocateShield {
    pub(super) win: Window,
    pub(super) colormap: c_ulong,
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) mapped: bool,
    /// Last input rects (root coords) applied to ShapeInput.
    pub(super) shape_sig: Vec<(i32, i32, u32, u32)>,
}

/// Advance hub fan travel on the host clock (independent of egui focus).
pub(super) fn set_relocate_mode(state: &mut HostState, enabled: bool) {
    if state.core.relocate == enabled {
        return;
    }
    if !enabled {
        cancel_drag(state);
    }
    state.core.relocate = enabled;
    let wins: Vec<(Window, Window, bool)> = state
        .core
        .buttons
        .values()
        .map(|b| (b.hit, b.win, b.hovered))
        .collect();
    for (hit, face, hovered) in wins {
        // SAFETY: HostState display invariant; `hit`/`face` are live for this button.
        unsafe {
            x_select_button_input(state.display, hit, enabled);
            x_select_face_input(state.display, face, enabled);
        }
        apply_button_cursor(state, hit, hovered);
    }
    if enabled {
        // Editor relocate: show every hosted button (including image-gated ones that
        // were unmapped). Only the selected program's buttons are hosted in this
        // mode. MapRaised when keep_above so buttons sit above the Sqyre editor;
        // plain Map when a game has focus (avoid XWayland drag freeze).
        let n = state.core.buttons.len();
        let mut newly = 0usize;
        let raise = state.relocate_keep_above;
        for btn in state.core.buttons.values_mut() {
            if btn.mapped || state.core.capture_omit {
                continue;
            }
            // SAFETY: HostState display invariant; face+hit created on this display.
            unsafe {
                if raise {
                    XMapRaised(state.display, btn.win);
                    XMapRaised(state.display, btn.hit);
                } else {
                    XMapWindow(state.display, btn.win);
                    XMapWindow(state.display, btn.hit);
                }
            }
            btn.mapped = true;
            newly += 1;
        }
        if raise && n > 0 {
            visibility::raise_all_hits(state);
        }
        note(&format!(
            "overlay-x11: relocate_mode=true shown={n} newly_mapped={newly} keep_above={raise}"
        ));
        sync_relocate_shield(state);
    } else {
        state.relocate_keep_above = false;
        // Leaving the Overlay editor — restore image/focus gate map state.
        visibility::apply_gate_visibility(state);
        sync_relocate_shield(state);
        note("overlay-x11: relocate_mode=false gate-restored");
    }
    // SAFETY: HostState display invariant.
    unsafe {
        x_flush(state.display);
    }
}

pub(super) fn cancel_drag(state: &mut HostState) {
    let Some(drag) = state.drag.take() else {
        return;
    };
    note(&format!(
        "overlay-x11: relocate-cancel id={} motions={} face_cfg={}",
        drag.id, drag.motion_n, drag.face_cfg_n
    ));
    mark_site(&format!("overlay-x11:relocate-cancel:{}", drag.id));
    if let Some(btn) = state.core.buttons.get_mut(&drag.id) {
        btn.spec.face.x = drag.start_x;
        btn.spec.face.y = drag.start_y;
        let (hit, face, w, h, radius, input_enabled) = (
            btn.hit,
            btn.win,
            btn.spec.face.w,
            btn.spec.face.h,
            btn.spec.face.corner_radius,
            btn.spec.input_enabled,
        );
        // SAFETY: HostState display invariant; face+hit are this button's.
        unsafe {
            x_move_resize(state.display, face, drag.start_x, drag.start_y, w, h);
            x_move_resize(state.display, hit, drag.start_x, drag.start_y, w, h);
        }
        sync_hit_input(state, hit, w, h, radius, input_enabled);
        // SAFETY: HostState display invariant: `state.display` is open on this thread.
        unsafe {
            x_flush(state.display);
        }
    }
}

pub(super) fn commit_drag(state: &mut HostState) {
    let Some(drag) = state.drag.take() else {
        return;
    };
    let Some(btn) = state.core.buttons.get(&drag.id) else {
        return;
    };
    let (nx, ny, hit, face, w, h, radius, input_enabled) = (
        btn.spec.face.x,
        btn.spec.face.y,
        btn.hit,
        btn.win,
        btn.spec.face.w,
        btn.spec.face.h,
        btn.spec.face.corner_radius,
        btn.spec.input_enabled,
    );
    if nx == drag.start_x && ny == drag.start_y {
        // Click without move — park hit (may still be at start) and restore shape.
        // SAFETY: HostState display invariant; hit is this button's.
        unsafe {
            x_move_resize(state.display, hit, nx, ny, w, h);
        }
        sync_hit_input(state, hit, w, h, radius, input_enabled);
        // SAFETY: HostState display invariant: `state.display` is open on this thread.
        unsafe {
            x_flush(state.display);
        }
        note(&format!(
            "overlay-x11: relocate-noop id={} motions={} face_cfg={}",
            drag.id, drag.motion_n, drag.face_cfg_n
        ));
        return;
    }
    // Face already tracks the pointer (coalesced); park hit and restore ShapeInput.
    // SAFETY: HostState display invariant; face+hit are this button's.
    unsafe {
        x_move_resize(state.display, face, nx, ny, w, h);
        x_move_resize(state.display, hit, nx, ny, w, h);
        x_flush(state.display);
    }
    sync_hit_input(state, hit, w, h, radius, input_enabled);
    let mv = OverlayButtonMove {
        id: drag.id.clone(),
        x: nx,
        y: ny,
    };
    mark_site(&format!("overlay-x11:move:{}", mv.id));
    note(&format!(
        "overlay-x11: relocate id={} -> {},{} motions={} face_cfg={} (coalesced-face)",
        mv.id, mv.x, mv.y, drag.motion_n, drag.face_cfg_n
    ));
    state.core.queues.pending_moves.lock().push(mv);
    if let Some(ctx) = &state.core.wake {
        ctx.request_repaint();
    }
}

/// Memory-track pointer; visual face follows once per host loop via
/// [`flush_relocate_visual`] (not per MotionNotify).
///
/// Motion/release still arrive on the parked hit via X11's implicit ButtonPress grab.
pub(super) fn relocate_drag_to(state: &mut HostState, root_x: i32, root_y: i32) {
    let Some(drag) = state.drag.as_ref() else {
        return;
    };
    let nx = root_x - drag.grab_dx;
    let ny = root_y - drag.grab_dy;
    let id = drag.id.clone();
    let Some(btn) = state.core.buttons.get_mut(&id) else {
        return;
    };
    if btn.spec.face.x == nx && btn.spec.face.y == ny {
        return;
    }
    btn.spec.face.x = nx;
    btn.spec.face.y = ny;
    let motion_n = state
        .drag
        .as_mut()
        .map(|d| {
            d.motion_n = d.motion_n.saturating_add(1);
            d.motion_n
        })
        .unwrap_or(0);
    if motion_n == 1 || motion_n == 10 || motion_n == 50 {
        note(&format!(
            "overlay-x11: relocate-motion id={id} n={motion_n} -> {nx},{ny} (coalesce)"
        ));
    }
    if motion_n == 1 || motion_n.is_multiple_of(15) {
        if let Some(ctx) = &state.core.wake {
            ctx.request_repaint();
        }
    }
}

/// Slide only the face to the coalesced drag position (hit stays parked + passthrough).
pub(super) fn flush_relocate_visual(state: &mut HostState) {
    let Some(drag) = state.drag.as_ref() else {
        return;
    };
    let id = drag.id.clone();
    let Some(btn) = state.core.buttons.get(&id) else {
        return;
    };
    let (nx, ny, face, w, h) = (
        btn.spec.face.x,
        btn.spec.face.y,
        btn.win,
        btn.spec.face.w,
        btn.spec.face.h,
    );
    if drag.face_x == nx && drag.face_y == ny {
        return;
    }
    // SAFETY: HostState display invariant; face is this button's (empty ShapeInput).
    unsafe {
        x_move_resize(state.display, face, nx, ny, w, h);
        x_flush(state.display);
    }
    if let Some(d) = state.drag.as_mut() {
        d.face_x = nx;
        d.face_y = ny;
        d.face_cfg_n = d.face_cfg_n.saturating_add(1);
    }
    // Keep Wayland click-absorb region under the moving face.
    sync_relocate_shield(state);
}

/// Portal / desktop / X11 cursor + physical button state for relocate.
///
/// Position follows the same Cosmic-safe seat rules as click-through: portal
/// desktop coords are used only after [`HostState::portal_aligned`] is learned.
/// Prefer live X11 while it moves; when X is frozen, aligned portal (then
/// compositor desktop cursor) tracks the visual pointer over native Wayland.
/// Button1: X11 QueryPointer **or** evdev/rdev global left-button (X11 alone
/// stays false while a native Wayland surface owns the click).
pub(super) fn poll_relocate_pointer(state: &mut HostState) -> Option<(i32, i32, bool)> {
    let dpy = if !state.ptr_display.is_null() {
        state.ptr_display
    } else {
        state.display
    };
    // SAFETY: quiet or host display still open for this thread.
    let p = unsafe { query_pointer_root(dpy)? };
    let x11_pos = (p.x, p.y);
    let btn1 = p.button1 || sqyre_hotkeys::left_button_down();
    let portal = sqyre_ports::portal_cursor_position();
    let x11_moved = pointer_moved(state.last_x11_pos, Some(x11_pos));
    let portal_moved = pointer_moved(state.last_portal_pos, portal);
    update_portal_alignment(state, Some(x11_pos), portal, x11_moved, portal_moved);
    if portal.is_some() && !state.portal_aligned {
        note_relocate_portal_skip_once();
    }
    let (x, y) = relocate_pointer_xy(
        x11_pos,
        portal,
        x11_moved,
        portal_moved,
        state.portal_aligned,
    );
    state.last_x11_pos = Some(x11_pos);
    if portal.is_some() {
        state.last_portal_pos = portal;
    }
    Some((x, y, btn1))
}

/// Choose relocate drag coordinates in **X root** placement space.
///
/// Aligned portal is used only when X is frozen while the portal seat still
/// moves (cursor over native Wayland). A stopped cursor, or an unaligned Cosmic
/// portal, must keep X — `desktop_cursor_position` prefers portal first, so
/// falling back to it reintroduces the same corner jump.
pub(super) fn relocate_pointer_xy(
    x11: (i32, i32),
    portal: Option<(i32, i32)>,
    x11_moved: bool,
    portal_moved: bool,
    portal_aligned: bool,
) -> (i32, i32) {
    if !x11_moved && portal_moved && portal_aligned {
        if let Some(p) = portal {
            return p;
        }
    }
    x11
}

pub(super) fn note_relocate_portal_skip_once() {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if LOGGED.swap(true, Ordering::Relaxed) {
        return;
    }
    note("overlay-x11: relocate-portal-skip (unaligned; prefer X11/desktop)");
}

/// Mapped button whose viewport contains root `(x, y)` (for poll-hit relocate).
pub(super) fn button_id_at_root(state: &HostState, root_x: i32, root_y: i32) -> Option<String> {
    state
        .core
        .buttons
        .values()
        .filter(|b| b.mapped)
        .find(|b| spec_contains(&b.spec, root_x, root_y))
        .map(|b| b.spec.id.clone())
}

/// Start an ungrabbed poll-track relocate drag (X11 press, shield, or Wayland poll-hit).
pub(super) fn begin_relocate_drag(
    state: &mut HostState,
    id: &str,
    root_x: i32,
    root_y: i32,
    via: &str,
) {
    hide_tip(state);
    let Some(btn) = state.core.buttons.get(id) else {
        return;
    };
    let (bx, by, bhit) = (btn.spec.face.x, btn.spec.face.y, btn.hit);
    // Implicit ButtonPress grab over a fullscreen XWayland game freezes that
    // client until the pointer leaves. Ungrab if we had one; no-op for poll-hit.
    // SAFETY: release any automatic grab from a ButtonPress.
    unsafe {
        XUngrabPointer(state.display, CurrentTime);
    }
    paint::apply_empty_input_shape(state.display, bhit);
    // SAFETY: HostState display invariant; cursor created on this display.
    unsafe {
        if state.move_cursor != 0 {
            XDefineCursor(state.display, bhit, state.move_cursor);
            if let Some(shield) = state.shield.as_ref() {
                XDefineCursor(state.display, shield.win, state.move_cursor);
            }
        }
        x_flush(state.display);
    }
    note(&format!(
        "overlay-x11: relocate-press id={id} ({via} coalesced-face) evdev_btn={}",
        sqyre_hotkeys::left_button_down()
    ));
    mark_site(&format!("overlay-x11:relocate-press:{id}"));
    state.drag = Some(DragState {
        id: id.to_string(),
        grab_dx: root_x - bx,
        grab_dy: root_y - by,
        start_x: bx,
        start_y: by,
        motion_n: 0,
        face_x: bx,
        face_y: by,
        face_cfg_n: 0,
        poll_track: true,
    });
}

pub(super) fn shield_desktop_bounds(state: &HostState) -> (i32, i32, u32, u32) {
    let rects = sqyre_ports::preferred_monitor_rects();
    if !rects.is_empty() {
        let mut min_x = i32::MAX;
        let mut min_y = i32::MAX;
        let mut max_x = i32::MIN;
        let mut max_y = i32::MIN;
        for r in &rects {
            min_x = min_x.min(r.x);
            min_y = min_y.min(r.y);
            max_x = max_x.max(r.x.saturating_add(r.w));
            max_y = max_y.max(r.y.saturating_add(r.h));
        }
        if min_x < max_x && min_y < max_y {
            return (min_x, min_y, (max_x - min_x) as u32, (max_y - min_y) as u32);
        }
    }
    // SAFETY: HostState display invariant.
    unsafe {
        let w = XDisplayWidth(state.display, state.screen).max(1) as u32;
        let h = XDisplayHeight(state.display, state.screen).max(1) as u32;
        (0, 0, w, h)
    }
}

pub(super) fn button_root_rects(state: &HostState) -> Vec<(i32, i32, u32, u32)> {
    const PAD: i32 = 2;
    state
        .core
        .buttons
        .values()
        .filter(|b| b.mapped)
        .map(|b| {
            let w = b.spec.face.w.max(1) as i32;
            let h = b.spec.face.h.max(1) as i32;
            (
                b.spec.face.x.saturating_sub(PAD),
                b.spec.face.y.saturating_sub(PAD),
                (w + PAD * 2).max(1) as u32,
                (h + PAD * 2).max(1) as u32,
            )
        })
        .collect()
}

pub(super) fn destroy_relocate_shield(state: &mut HostState) {
    let Some(shield) = state.shield.take() else {
        return;
    };
    // SAFETY: HostState display invariant; shield win created on this display.
    unsafe {
        x_unmap(state.display, shield.win);
        x_destroy_window(state.display, shield.win);
        if shield.colormap != 0 {
            XFreeColormap(state.display, shield.colormap);
        }
        x_flush(state.display);
    }
    note("overlay-x11: relocate-shield destroyed");
}

/// Map / reshape the Wayland click-absorb shield while relocate mode is on.
pub(super) fn sync_relocate_shield(state: &mut HostState) {
    if !state.core.relocate {
        destroy_relocate_shield(state);
        return;
    }
    let root_rects = button_root_rects(state);
    if root_rects.is_empty() {
        if let Some(shield) = state.shield.as_mut() {
            if shield.mapped {
                // SAFETY: HostState display invariant.
                unsafe {
                    x_unmap(state.display, shield.win);
                }
                shield.mapped = false;
                shield.shape_sig.clear();
            }
        }
        return;
    }

    let (bx, by, bw, bh) = shield_desktop_bounds(state);
    if state.shield.is_none() {
        // InputOutput ARGB (selection-cover pattern). InputOnly never received
        // pointer over native Wayland — poll-hit only, click-through.
        // SAFETY: HostState display invariant.
        let created = unsafe {
            let (win, colormap) = if let Some(av) = state.argb {
                let visual = av.visual;
                let depth = av.depth;
                let colormap = XCreateColormap(state.display, state.root, visual, AllocNone);
                let mut attrs: XSetWindowAttributes = std::mem::zeroed();
                attrs.override_redirect = True;
                attrs.colormap = colormap;
                attrs.border_pixel = 0;
                attrs.background_pixel = 0;
                attrs.backing_store = WhenMapped;
                attrs.event_mask = ButtonPressMask
                    | ButtonReleaseMask
                    | PointerMotionMask
                    | EnterWindowMask
                    | LeaveWindowMask
                    | ExposureMask;
                let win = XCreateWindow(
                    state.display,
                    state.root,
                    bx,
                    by,
                    bw.max(1),
                    bh.max(1),
                    0,
                    depth,
                    InputOutput as c_uint,
                    visual,
                    CWOverrideRedirect
                        | CWColormap
                        | CWBorderPixel
                        | CWBackPixel
                        | CWBackingStore
                        | CWEventMask,
                    &mut attrs,
                );
                if win == 0 {
                    if colormap != 0 {
                        XFreeColormap(state.display, colormap);
                    }
                    (0, 0)
                } else {
                    (win, colormap)
                }
            } else {
                let visual = XDefaultVisual(state.display, state.screen);
                let depth = XDefaultDepth(state.display, state.screen);
                let mut attrs: XSetWindowAttributes = std::mem::zeroed();
                attrs.override_redirect = True;
                attrs.border_pixel = 0;
                attrs.backing_store = WhenMapped;
                attrs.event_mask = ButtonPressMask
                    | ButtonReleaseMask
                    | PointerMotionMask
                    | EnterWindowMask
                    | LeaveWindowMask
                    | ExposureMask;
                let win = XCreateWindow(
                    state.display,
                    state.root,
                    bx,
                    by,
                    bw.max(1),
                    bh.max(1),
                    0,
                    depth,
                    InputOutput as c_uint,
                    visual,
                    CWOverrideRedirect | CWBorderPixel | CWBackingStore | CWEventMask,
                    &mut attrs,
                );
                if win != 0 {
                    XSetWindowBackground(state.display, win, 0);
                }
                (win, 0)
            };
            if win == 0 {
                None
            } else {
                register_overlay_window(state.display, state.root, win, OVERLAY_WM_TITLE);
                // Keep full Bounding (ARGB bg=0 is invisible). ShapeInput = buttons only.
                if state.move_cursor != 0 {
                    XDefineCursor(state.display, win, state.move_cursor);
                }
                Some((win, colormap, state.argb.is_some()))
            }
        };
        let Some((win, colormap, argb)) = created else {
            note("overlay-x11: relocate-shield create failed");
            return;
        };
        state.shield = Some(RelocateShield {
            win,
            colormap,
            x: bx,
            y: by,
            w: bw.max(1),
            h: bh.max(1),
            mapped: false,
            shape_sig: Vec::new(),
        });
        note(&format!(
            "overlay-x11: relocate-shield created {}x{}+{}+{} class=InputOutput argb={argb}",
            bw, bh, bx, by
        ));
    }

    let Some(shield) = state.shield.as_mut() else {
        return;
    };
    if shield.x != bx || shield.y != by || shield.w != bw.max(1) || shield.h != bh.max(1) {
        // SAFETY: HostState display invariant.
        unsafe {
            x_move_resize(state.display, shield.win, bx, by, bw.max(1), bh.max(1));
        }
        shield.x = bx;
        shield.y = by;
        shield.w = bw.max(1);
        shield.h = bh.max(1);
        shield.shape_sig.clear();
    }

    let shape_changed = shield.shape_sig != root_rects;
    if shape_changed {
        let mut local: Vec<XRectangle> = root_rects
            .iter()
            .filter_map(|(rx, ry, rw, rh)| {
                let lx = rx.saturating_sub(shield.x);
                let ly = ry.saturating_sub(shield.y);
                if *rw == 0 || *rh == 0 {
                    return None;
                }
                Some(XRectangle {
                    x: lx as i16,
                    y: ly as i16,
                    width: (*rw).min(u32::from(u16::MAX)) as u16,
                    height: (*rh).min(u32::from(u16::MAX)) as u16,
                })
            })
            .collect();
        if local.is_empty() {
            paint::apply_empty_input_shape(state.display, shield.win);
        } else {
            paint::apply_shape_region(state.display, shield.win, SHAPE_INPUT, &mut local);
        }
        shield.shape_sig = root_rects;
    }

    let first_map = !shield.mapped;
    // MapRaised only on first map — repeating it every host tick (~16ms) restacks
    // a fullscreen OR window over the GNOME panel and makes the toolbar flicker.
    // SAFETY: HostState display invariant.
    unsafe {
        if first_map {
            XMapRaised(state.display, shield.win);
            if state.move_cursor != 0 {
                XDefineCursor(state.display, shield.win, state.move_cursor);
            }
            x_flush(state.display);
        } else if shape_changed {
            x_flush(state.display);
        }
    }
    if first_map {
        shield.mapped = true;
        note(&format!(
            "overlay-x11: relocate-shield mapped buttons={}",
            shield.shape_sig.len()
        ));
    }
}
