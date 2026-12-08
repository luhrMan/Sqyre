//! Hotkey chooser and right-click context menu window for the X11 overlay host.

use super::*;

pub(super) struct ChooserWindow {
    /// Painted panel that also takes input. Unlike overlay buttons there is no
    /// `InputOnly` hit cover: XWayland gives InputOnly windows no Wayland surface,
    /// so the compositor would only route clicks to it over another X window.
    pub(super) win: Window,
    /// Root-space top-left after [`crate::os_popup::place_cursor_popup`].
    pub(super) root_x: i32,
    pub(super) root_y: i32,
    pub(super) w: u32,
    pub(super) h: u32,
    pub(super) title: String,
    /// Macro names only (Cancel is synthesized by the rasterizer as the last hit).
    pub(super) names: Vec<String>,
    /// `(name, x, y, w, h)` relative to the chooser window. Empty name = Cancel.
    pub(super) rows: Vec<(String, i32, i32, u32, u32)>,
    /// Row index under the pointer (`None` = none).
    pub(super) hover_row: Option<usize>,
    /// Row index while LMB is down (`None` = not pressing).
    pub(super) pressed_row: Option<usize>,
    pub(super) mapped: bool,
    pub(super) grab_active: bool,
    /// When set, picks enqueue [`crate::OverlayButtonContextAction`] instead of
    /// [`HotkeyChooserResult`].
    pub(super) context_button_id: Option<String>,
}

pub(super) fn chooser_row_at(ch: &ChooserWindow, x: i32, y: i32) -> Option<usize> {
    crate::chooser_hit::chooser_row_at(&ch.rows, x, y)
}

pub(super) fn repaint_chooser(state: &mut HostState) {
    let Some(ch) = state.chooser.as_ref() else {
        return;
    };
    if !ch.mapped {
        return;
    }
    let (tw, th, rgba, rows) =
        raster::rasterize_chooser(&ch.title, &ch.names, ch.hover_row, ch.pressed_row);
    if tw == 0 || th == 0 || rgba.is_empty() {
        return;
    }
    let win = ch.win;
    paint::blit_rgba(state, win, tw, th, &rgba, false);
    if let Some(ch) = state.chooser.as_mut() {
        ch.rows = rows;
        ch.w = tw;
        ch.h = th;
    }
    // SAFETY: HostState display invariant: `state.display` is open on this thread.
    unsafe {
        x_flush(state.display);
    }
}

pub(super) fn set_chooser_hover(state: &mut HostState, hover: Option<usize>) {
    let Some(ch) = state.chooser.as_mut() else {
        return;
    };
    if ch.hover_row == hover {
        return;
    }
    ch.hover_row = hover;
    repaint_chooser(state);
}

/// Arrow cursor over the chooser (fullscreen games often blank theirs).
///
/// No XFixesShowCursor: it only undoes this client's own HideCursor, so it cannot
/// reveal a game's hidden cursor, and the paired HideCursor on dismiss would hide
/// the pointer over every X window (including Sqyre) until exit.
pub(super) fn define_chooser_cursor(state: &HostState, win: Window) {
    if state.arrow_cursor == 0 {
        return;
    }
    // SAFETY: HostState display invariant; win created on this display.
    unsafe {
        XDefineCursor(state.display, win, state.arrow_cursor);
        x_flush(state.display);
    }
}

pub(super) fn open_overlay_context_menu(state: &mut HostState, id: &str, root_x: i32, root_y: i32) {
    let title = state
        .core
        .buttons
        .get(id)
        .map(|b| {
            if b.spec.tip.trim().is_empty() {
                id.to_string()
            } else {
                b.spec.tip.clone()
            }
        })
        .unwrap_or_else(|| id.to_string());
    note(&format!(
        "overlay-x11: context menu id={id} at {root_x},{root_y}"
    ));
    show_chooser(
        state,
        HotkeyChooserSpec {
            title,
            names: crate::context_menu_row_names(),
            x: root_x,
            y: root_y,
        },
        Some(id.to_string()),
    );
}

pub(super) fn show_chooser(
    state: &mut HostState,
    spec: HotkeyChooserSpec,
    context_button_id: Option<String>,
) {
    hide_chooser(state, None);
    hide_tip(state);
    let names = spec.names.clone();
    let (tw, th, rgba, rows) = raster::rasterize_chooser(&spec.title, &names, None, None);
    if tw == 0 || th == 0 || rgba.is_empty() || rows.is_empty() {
        note("overlay-x11: chooser raster empty");
        return;
    }
    let (place_x, place_y) =
        crate::os_popup::place_cursor_popup(spec.x, spec.y, tw as i32, th as i32);
    let Ok(win) = create_chooser_window(state, place_x, place_y, tw, th) else {
        note("overlay-x11: chooser create failed");
        return;
    };
    paint::blit_rgba(state, win, tw, th, &rgba, false);
    // SAFETY: HostState display invariant.
    unsafe {
        XMapRaised(state.display, win);
        XSync(state.display, False);
    }
    define_chooser_cursor(state, win);
    let grab_mask = (ButtonPressMask
        | ButtonReleaseMask
        | PointerMotionMask
        | EnterWindowMask
        | LeaveWindowMask) as c_uint;
    let grab_cursor = if state.arrow_cursor != 0 {
        state.arrow_cursor
    } else {
        0
    };
    // Grab so outside clicks dismiss under fullscreen games. On Wayland the grab
    // often fails — [`poll_chooser_outside_dismiss`] covers that path.
    // SAFETY: HostState display invariant; `win` was just created and mapped on it.
    let grab_status = unsafe {
        XGrabPointer(
            state.display,
            win,
            False,
            grab_mask,
            GrabModeAsync,
            GrabModeAsync,
            0,
            grab_cursor,
            CurrentTime,
        )
    };
    let grab_ok = grab_status == Success as c_int;
    let row_n = rows.len();
    // Arm so the press that opened the menu (or a still-held button) is not
    // treated as an outside dismiss on the next poll.
    state.last_chooser_dismiss_btn1 = true;
    state.chooser = Some(ChooserWindow {
        win,
        root_x: place_x,
        root_y: place_y,
        w: tw,
        h: th,
        title: spec.title,
        names,
        rows,
        hover_row: None,
        pressed_row: None,
        mapped: true,
        grab_active: grab_ok,
        context_button_id,
    });
    // SAFETY: re-assert stacking after grab.
    unsafe {
        XMapRaised(state.display, win);
        x_flush(state.display);
    }
    note(&format!(
        "overlay-x11: chooser shown names={} at {},{} (wanted {},{}) grab_status={} grab_ok={}",
        row_n.saturating_sub(1),
        place_x,
        place_y,
        spec.x,
        spec.y,
        grab_status,
        grab_ok,
    ));
    mark_site(&format!(
        "overlay:chooser:shown:grab={grab_status}:ok={grab_ok}:n={}",
        row_n.saturating_sub(1)
    ));
    if let Some(ctx) = &state.core.wake {
        ctx.request_repaint();
    }
}

pub(super) fn hide_chooser(state: &mut HostState, result: Option<HotkeyChooserResult>) {
    let Some(mut ch) = state.chooser.take() else {
        if let Some(r) = result {
            *state.core.queues.pending_chooser.lock() = Some(r);
            if let Some(ctx) = &state.core.wake {
                ctx.request_repaint();
            }
        }
        return;
    };
    state.last_chooser_dismiss_btn1 = false;
    let context_id = ch.context_button_id.take();
    if ch.grab_active {
        // SAFETY: matching XGrabPointer from show_chooser.
        unsafe {
            XUngrabPointer(state.display, CurrentTime);
        }
        ch.grab_active = false;
    }
    // SAFETY: HostState display invariant.
    unsafe {
        if ch.mapped {
            x_unmap(state.display, ch.win);
        }
        x_destroy_window(state.display, ch.win);
        x_flush(state.display);
    }
    if let Some(id) = context_id {
        if let Some(HotkeyChooserResult::Picked(name)) = result {
            if let Some(action) = crate::action_from_context_pick(&id, &name) {
                state.core.queues.pending_context.lock().push(action);
            }
        }
    } else if let Some(r) = result {
        *state.core.queues.pending_chooser.lock() = Some(r);
    }
    if let Some(ctx) = &state.core.wake {
        ctx.request_repaint();
    }
}

/// Painted, input-owning override-redirect panel (see [`ChooserWindow::win`]).
pub(super) fn create_chooser_window(
    state: &HostState,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Result<Window, OverlayError> {
    let bg_pixel = alloc_color(state, TIP_BG_RGB);
    // SAFETY: HostState display invariant — same lifecycle as button faces.
    unsafe {
        let mut face_attrs: XSetWindowAttributes = std::mem::zeroed();
        face_attrs.background_pixel = bg_pixel;
        face_attrs.border_pixel = bg_pixel;
        face_attrs.override_redirect = True;
        face_attrs.backing_store = WhenMapped;
        face_attrs.event_mask = ExposureMask
            | ButtonPressMask
            | ButtonReleaseMask
            | PointerMotionMask
            | EnterWindowMask
            | LeaveWindowMask;
        let face = XCreateWindow(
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
            &mut face_attrs,
        );
        if face == 0 {
            return Err(OverlayError::CreateWindow("chooser"));
        }
        register_overlay_window(state.display, state.root, face, OVERLAY_WM_TITLE);
        let radius = TIP_CORNER_PX.round().max(0.0) as i32;
        let mut rects = paint::rounded_rect_xrectangles(w as i32, h as i32, radius);
        paint::apply_shape_region(state.display, face, SHAPE_BOUNDING, &mut rects);
        paint::apply_chooser_input_shape(state.display, face, w, h, TIP_CORNER_PX);
        Ok(face)
    }
}

/// Dismiss the chooser / context menu on a left-press outside its rect.
///
/// Same cancel path as the Cancel row / Esc. Needed when `XGrabPointer` fails
/// (common under Wayland) so click-away still works over games.
pub(super) fn poll_chooser_outside_dismiss(state: &mut HostState, ptr: Option<(i32, i32, bool)>) {
    let Some(ch) = state.chooser.as_ref() else {
        state.last_chooser_dismiss_btn1 = false;
        return;
    };
    if !ch.mapped {
        state.last_chooser_dismiss_btn1 = false;
        return;
    }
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
                state.last_chooser_dismiss_btn1 = btn1;
                return;
            };
            (p.x, p.y, btn1 || p.button1)
        }
    };
    let pressed = btn1 && !state.last_chooser_dismiss_btn1;
    state.last_chooser_dismiss_btn1 = btn1;
    if !pressed {
        return;
    }
    if crate::os_popup::point_in_popup(x, y, ch.root_x, ch.root_y, ch.w as i32, ch.h as i32) {
        return;
    }
    note(&format!(
        "overlay-x11: chooser dismiss (poll outside) at {x},{y}"
    ));
    mark_site("overlay:chooser:dismiss=poll_outside");
    hide_chooser(state, Some(HotkeyChooserResult::Dismissed));
}
