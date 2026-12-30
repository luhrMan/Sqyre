//! Focus-scoped click-through: hover and clicks polled while hit ShapeInput is empty.

use super::*;
use sqyre_domain::LogType;

pub(super) struct PassthroughHover {
    pub(super) id: String,
    pub(super) since: Instant,
    pub(super) tip_done: bool,
}

/// Apply or clear click-through on every hit and log the transition once.
pub(super) fn set_click_through(state: &mut HostState, click_through: bool) {
    if state.click_through == click_through {
        return;
    }
    state.click_through = click_through;
    state.follow_pointer();
    let mode = if click_through { "on" } else { "off" };
    note(
        LogType::OverlayButtons,
        &format!("overlay-x11: click-through={mode}"),
    );
    mark_site(if click_through {
        "overlay-x11:click-through:on"
    } else {
        "overlay-x11:click-through:off"
    });
    event_log(
        LogType::OverlayButtons,
        "SQYRE_OVERLAY",
        &[("click_through", mode)],
    );
    // Pointer still on a disk when leaving click-through — ShapeInput restore
    // does not synthesize Enter, so remember which id to resume as X-event hover.
    let resume_hover = if !click_through {
        state.last_x11_pos.and_then(|(x, y)| face_at(state, x, y))
    } else {
        None
    };
    if click_through {
        // Hand off any X-event hover to the poll owner before ShapeInput empties
        // (Leave must not wipe paint; suppress_crossing-style ignore covers that).
        seed_passthrough_hover_from_x_hover(state);
        CLICK_THROUGH_CROSSING_NOTED.store(false, Ordering::Relaxed);
        visibility::MAP_RAISED_SKIP_NOTED.store(false, Ordering::Relaxed);
        visibility::MAP_RAISED_SKIP_COUNT.store(0, Ordering::Relaxed);
    } else {
        // Polled hover was at the frozen X position, not the Wayland cursor.
        sync_passthrough_hover(state, None);
        // Drop any hit-window cursor so the game can reclaim its own.
        for btn in state.core.buttons.values() {
            apply_button_cursor(state, btn.hit, false);
        }
    }
    // Mid-relocate drag keeps an empty hit at the grab start; never re-arm it
    // here (transparent hub faces used to regain a disk and freeze the drag).
    let drag_id = state.drag.as_ref().map(|d| d.id().to_string());
    let ids: Vec<String> = state.core.buttons.keys().cloned().collect();
    for id in ids {
        if drag_id.as_deref() == Some(id.as_str()) {
            continue;
        }
        let Some(btn) = state.core.buttons.get(&id) else {
            continue;
        };
        let (hit, w, h, radius, busy, input_enabled) = (
            btn.hit,
            btn.spec.face.w,
            btn.spec.face.h,
            btn.spec.face.corner_radius,
            btn.spec.busy,
            btn.spec.input_enabled,
        );
        if busy {
            visibility::apply_busy_hit_shape(
                state.display.as_ptr(),
                state.press_stops,
                click_through,
                hit,
                w,
                h,
                radius,
            );
        } else {
            sync_hit_input(state, hit, w, h, radius, input_enabled);
        }
    }
    if let Some(id) = resume_hover {
        resume_x_hover_after_click_through(state, &id);
    }
    // Desktop / native Wayland focus again — MapRaised is safe; restack so
    // hits sit above whatever was focused during the game period.
    if !click_through {
        visibility::raise_all_hits(state);
    }
    // SAFETY: HostState display invariant.
    unsafe {
        x_flush(state.display.as_ptr());
    }
}

/// Restoring ShapeInput under a parked pointer yields no Enter — re-apply hover.
pub(super) fn resume_x_hover_after_click_through(state: &mut HostState, id: &str) {
    let hit = {
        let Some(btn) = state.core.buttons.get_mut(id) else {
            return;
        };
        if btn.hovered {
            return;
        }
        btn.hovered = true;
        btn.hit
    };
    if let Some(btn) = state.core.buttons.get(id) {
        paint::paint_button(state, btn, true);
        apply_button_cursor(state, hit, true);
    }
    if !state.core.relocate {
        show_tip_for(state, id);
    }
    note(
        LogType::OverlayButtons,
        &format!("overlay-x11: resume-hover after click-through id={id}"),
    );
}

/// One diag line per click-through session when Enter/Leave is ignored.
pub(super) static CLICK_THROUGH_CROSSING_NOTED: AtomicBool = AtomicBool::new(false);

pub(super) fn note_click_through_crossing_ignored() {
    if CLICK_THROUGH_CROSSING_NOTED.swap(true, Ordering::Relaxed) {
        return;
    }
    note(
        LogType::OverlayButtons,
        "overlay-x11: ignore crossing while click-through",
    );
    event_log(
        LogType::OverlayButtons,
        "SQYRE_OVERLAY",
        &[("crossing", "ignored_click_through")],
    );
}

/// Keep X-event hover as polled hover when click-through engages mid-hover.
pub(super) fn seed_passthrough_hover_from_x_hover(state: &mut HostState) {
    let id = state
        .core
        .buttons
        .values()
        .find(|b| b.hovered)
        .map(|b| b.spec.id.clone());
    let Some(id) = id else {
        return;
    };
    if state
        .passthrough_hover
        .as_ref()
        .is_some_and(|hover| hover.id == id)
    {
        return;
    }
    state.passthrough_hover = Some(PassthroughHover {
        id,
        since: Instant::now(),
        tip_done: false,
    });
}

/// Focus-scoped click-through: empty ShapeInput while a foreign X11 client is
/// focused; poll hover/clicks from the seat sample while empty.
///
/// Portal desktop coords match X root on GNOME, but not always on Cosmic — we
/// only use portal for hit tests after seeing them agree. Returns `(btn1, btn3)`.
pub(super) fn poll_click_through(
    state: &mut HostState,
    last_btn1: bool,
    last_btn3: bool,
) -> (bool, bool) {
    let (x11, portal) = sample_pointer_seat(state);
    note_passthrough_sample_once(x11, portal);
    let x11_pos = x11.map(|p| (p.x, p.y));
    let x11_moved = pointer_moved(state.last_x11_pos, x11_pos);
    let portal_moved = pointer_moved(state.last_portal_pos, portal);
    update_portal_alignment(state, x11_pos, portal, x11_moved, portal_moved);
    if x11_pos.is_some() {
        state.last_x11_pos = x11_pos;
    }
    if portal.is_some() {
        state.last_portal_pos = portal;
    }
    let next = next_click_through(state.passthrough_hits, foreign_x11_client_focused(state));
    set_click_through(state, next);
    if let Some(p) = x11 {
        // Relative-mouse XWayland games freeze X while the visual cursor still
        // moves — prefer aligned portal coords for hover in that case.
        let (hx, hy) = seat_pointer_xy(
            (p.x, p.y),
            portal,
            x11_moved,
            portal_moved,
            state.portal_aligned,
        );
        let btn1 = p.button1 || state.core.left_down();
        let btn3 = p.button3 || state.core.queues.pointer.is_down(MouseButton::Right);
        if state.click_through {
            poll_passthrough_pointer(state, hx, hy, btn1, last_btn1, btn3, last_btn3);
        }
        return (btn1, btn3);
    }
    (last_btn1, last_btn3)
}

/// Whether portal desktop space matches X root, as far as these samples tell:
/// `None` unless both seats moved.
pub(super) fn seats_aligned(
    x11: (i32, i32),
    portal: (i32, i32),
    x11_moved: bool,
    portal_moved: bool,
) -> Option<bool> {
    const SLACK: i32 = 64;
    if !(x11_moved && portal_moved) {
        return None;
    }
    let near_x = (x11.0 - portal.0).abs() <= SLACK;
    let near_y = (x11.1 - portal.1).abs() <= SLACK;
    Some(near_x && near_y)
}

/// When both seats move, learn whether portal desktop space matches X root.
pub(super) fn update_portal_alignment(
    state: &mut HostState,
    x11_pos: Option<(i32, i32)>,
    portal: Option<(i32, i32)>,
    x11_moved: bool,
    portal_moved: bool,
) {
    let (Some((x, y)), Some((px, py))) = (x11_pos, portal) else {
        return;
    };
    let Some(aligned) = seats_aligned((x, y), (px, py), x11_moved, portal_moved) else {
        return;
    };
    if aligned != state.portal_aligned {
        state.portal_aligned = aligned;
        note(
            LogType::OverlayButtons,
            &format!("overlay-x11: portal-aligned={aligned} x11={x},{y} portal={px},{py}"),
        );
        event_log(
            LogType::OverlayButtons,
            "SQYRE_OVERLAY",
            &[("portal_aligned", if aligned { "yes" } else { "no" })],
        );
    }
}

/// X pointer (root space, includes the child under it) and portal cursor.
///
/// Portal metadata is not in X root space on Cosmic, so it is not a hit-test
/// position. A portal move while X is frozen means the cursor left XWayland.
pub(super) fn sample_pointer_seat(state: &HostState) -> (Option<RootPointer>, Option<(i32, i32)>) {
    let x11 = state.query_pointer();
    let portal = state.session.cursor(CursorSource::Session);
    (x11, portal)
}

pub(super) fn note_passthrough_sample_once(x11: Option<RootPointer>, portal: Option<(i32, i32)>) {
    static LOGGED: AtomicBool = AtomicBool::new(false);
    if LOGGED.swap(true, Ordering::Relaxed) {
        return;
    }
    let msg = match (x11, portal) {
        (Some(p), Some((px, py))) => format!(
            "overlay-x11: passthrough sample x11={},{} down={} child={} portal={px},{py}",
            p.x, p.y, p.button1, p.child
        ),
        (Some(p), None) => format!(
            "overlay-x11: passthrough sample x11={},{} down={} child={} portal=none",
            p.x, p.y, p.button1, p.child
        ),
        (None, Some((px, py))) => {
            format!("overlay-x11: passthrough sample x11=none portal={px},{py}")
        }
        (None, None) => "overlay-x11: passthrough sample unavailable".to_string(),
    };
    note(LogType::OverlayButtons, &msg);
}

/// True when `next` differs from a previous sample. The first sample is not motion.
pub(super) fn pointer_moved(prev: Option<(i32, i32)>, next: Option<(i32, i32)>) -> bool {
    match (prev, next) {
        (Some(prev), Some(next)) => prev != next,
        _ => false,
    }
}

/// True when `_NET_ACTIVE_WINDOW` is another client's X11/XWayland window.
///
/// Drives focus-scoped click-through: empty hit ShapeInput for the whole focus
/// period so a confined game cursor never meets a rounded disk. Native Wayland
/// focus usually leaves this unset — hits stay interactive for desktop use.
pub(super) fn foreign_x11_client_focused(state: &HostState) -> bool {
    let Some(active) = net_active_window(state.display.as_ptr(), state.root) else {
        return false;
    };
    active != 0 && active != state.root && !overlay_owns_window(state, active)
}

/// `_NET_ACTIVE_WINDOW` on `root`, if the property is present and non-zero.
pub(super) fn net_active_window(display: *mut Display, root: Window) -> Option<Window> {
    if display.is_null() || root == 0 {
        return None;
    }
    // SAFETY: host-thread display; root from that display; prop freed on every path.
    unsafe {
        let Ok(name) = std::ffi::CString::new("_NET_ACTIVE_WINDOW") else {
            return None;
        };
        let atom = XInternAtom(display, name.as_ptr(), False);
        if atom == 0 {
            return None;
        }
        let mut actual_type = 0;
        let mut actual_format: c_int = 0;
        let mut nitems: c_ulong = 0;
        let mut bytes_after: c_ulong = 0;
        let mut prop: *mut u8 = std::ptr::null_mut();
        let status = XGetWindowProperty(
            display,
            root,
            atom,
            0,
            1,
            False,
            XA_WINDOW,
            &mut actual_type,
            &mut actual_format,
            &mut nitems,
            &mut bytes_after,
            &mut prop,
        );
        if status != Success as c_int || prop.is_null() || nitems == 0 || actual_format != 32 {
            if !prop.is_null() {
                XFree(prop.cast());
            }
            return None;
        }
        let win = *(prop as *const Window);
        XFree(prop.cast());
        if win == 0 {
            None
        } else {
            Some(win)
        }
    }
}

pub(super) fn overlay_owns_window(state: &HostState, win: Window) -> bool {
    if win == 0 {
        return false;
    }
    if state
        .core
        .buttons
        .values()
        .any(|b| b.hit == win || b.win == win)
    {
        return true;
    }
    state.tip.as_ref().is_some_and(|t| t.win == win)
        || state.menu.as_ref().is_some_and(|c| c.win == win)
        || state.shield.as_ref().is_some_and(|s| s.win == win)
}

/// True when button Enter/Leave must not update hover (poll or drag owns it).
pub(super) fn button_crossing_deferred(
    click_through: bool,
    drag_active: bool,
    suppress_crossing: bool,
) -> bool {
    click_through || drag_active || suppress_crossing
}

/// Whether hits should be click-through: Wayland session + foreign X11 focus.
pub(super) fn next_click_through(passthrough_hits: bool, foreign_x11_focused: bool) -> bool {
    passthrough_hits && foreign_x11_focused
}

/// The mapped button whose painted face holds `(x, y)`.
fn face_at(state: &HostState, x: i32, y: i32) -> Option<String> {
    let mut mapped = state.core.buttons.values().filter(|b| b.mapped);
    let hit = mapped.find(|b| spec_contains_rounded(&b.spec, x, y))?;
    Some(hit.spec.id.clone())
}

/// Sample hover and left/right button edges while hit windows are click-through.
///
/// Wayland empties ShapeInput in click-through mode, so OR windows get no
/// `ButtonPress` — left-click fire and right-click context menus both rise here.
pub(super) fn poll_passthrough_pointer(
    state: &mut HostState,
    x: i32,
    y: i32,
    btn1: bool,
    was_btn1: bool,
    btn3: bool,
    was_btn3: bool,
) {
    let id = face_at(state, x, y);
    let hover_changed = state
        .passthrough_hover
        .as_ref()
        .map(|hover| hover.id.as_str())
        != id.as_deref();
    if hover_changed {
        if let Some(id) = id.as_deref() {
            note(
                LogType::OverlayButtons,
                &format!("overlay-x11: passthrough-hover id={id} at {x},{y}"),
            );
        }
    }
    sync_passthrough_hover(state, id.as_deref());
    // Right-click before left so a chorded press opens the menu instead of firing.
    if btn3 && !was_btn3 {
        if let Some(id) = id.as_ref() {
            note(
                LogType::OverlayButtons,
                &format!("overlay-x11: passthrough-context id={id} at {x},{y}"),
            );
            mark_site(&format!("overlay:passthrough-context:{id}"));
            open_overlay_context_menu(state, id, x, y);
        } else {
            note(
                LogType::OverlayButtons,
                &format!("overlay-x11: passthrough-context miss at {x},{y}"),
            );
        }
        return;
    }
    if btn1 && !was_btn1 {
        if let Some(id) = id {
            on_overlay_press(state, &id);
        }
    } else if !btn1 && was_btn1 {
        on_overlay_release(state, x, y);
    }
}

pub(super) fn sync_passthrough_hover(state: &mut HostState, id: Option<&str>) {
    let same = match (&state.passthrough_hover, id) {
        (Some(hover), Some(id)) => hover.id == id,
        (None, None) => true,
        _ => false,
    };
    if same {
        let show = id.is_some_and(|id| {
            state.passthrough_hover.as_ref().is_some_and(|hover| {
                !hover.tip_done && hover.since.elapsed() >= PASSTHROUGH_TIP_DWELL
            }) && !state
                .tip
                .as_ref()
                .is_some_and(|t| t.mapped && t.for_id == id)
        });
        if show {
            if let Some(hover) = state.passthrough_hover.as_mut() {
                hover.tip_done = true;
            }
            if let Some(id) = id {
                show_tip_for(state, id);
            }
        }
        return;
    }
    let prev = state.passthrough_hover.take().map(|hover| hover.id);
    if let Some(prev) = prev {
        if let Some(btn) = state.core.buttons.get_mut(&prev) {
            btn.hovered = false;
        }
        if let Some(btn) = state.core.buttons.get(&prev) {
            paint::paint_button(state, btn, true);
        }
        if state.tip.as_ref().is_some_and(|t| t.for_id == prev) {
            hide_tip(state);
        }
    }
    if let Some(id) = id {
        state.passthrough_hover = Some(PassthroughHover {
            id: id.to_string(),
            since: Instant::now(),
            tip_done: false,
        });
        if let Some(btn) = state.core.buttons.get_mut(id) {
            btn.hovered = true;
        }
        if let Some(btn) = state.core.buttons.get(id) {
            paint::paint_button(state, btn, true);
        }
    }
}
