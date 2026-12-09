//! Hotkey chooser and right-click context menu window for the X11 overlay host.
//!
//! Rows, hover, press → release → pick, and outside dismiss live in
//! [`PopupMenu`]; this module creates, paints, grabs, and destroys the window.

use super::*;
use crate::popup_menu::{MenuEvent, MenuPurpose, MenuResult, PopupMenu};

pub(super) struct ChooserWindow {
    /// Painted panel that also takes input. Unlike overlay buttons there is no
    /// `InputOnly` hit cover: XWayland gives InputOnly windows no Wayland surface,
    /// so the compositor would only route clicks to it over another X window.
    pub(super) win: Window,
    pub(super) menu: PopupMenu,
    pub(super) mapped: bool,
    pub(super) grab_active: bool,
}

pub(super) fn repaint_chooser(state: &mut HostState) {
    let Some(ch) = state.chooser.as_mut().filter(|c| c.mapped) else {
        return;
    };
    let Some(rgba) = ch.menu.paint() else {
        return;
    };
    let (win, w, h) = (ch.win, ch.menu.w, ch.menu.h);
    paint::blit_rgba(state, win, w, h, &rgba, false);
    // SAFETY: HostState display invariant: `state.display` is open on this thread.
    unsafe {
        x_flush(state.display);
    }
}

/// Feed a menu event back to the window: repaint or close.
pub(super) fn apply_menu_event(state: &mut HostState, event: MenuEvent) {
    match event {
        MenuEvent::None => {}
        MenuEvent::Repaint => repaint_chooser(state),
        MenuEvent::Close(result) => {
            note(&format!("overlay-x11: menu closed {result:?}"));
            mark_site("overlay:chooser:close");
            close_menu(state, Some(result));
        }
    }
}

/// Pointer moved to panel-local `(x, y)`, or left the panel (`None`).
pub(super) fn chooser_hover(state: &mut HostState, local: Option<(i32, i32)>) {
    let Some(ch) = state.chooser.as_mut() else {
        return;
    };
    let event = ch.menu.hover_local(local);
    apply_menu_event(state, event);
}

/// Close the open menu as cancelled.
pub(super) fn dismiss_menu(state: &mut HostState) {
    let result = state.chooser.as_ref().map(|c| c.menu.dismissed());
    close_menu(state, result);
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
        .map(|b| b.spec.tip.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or(id)
        .to_string();
    note(&format!(
        "overlay-x11: context menu id={id} at {root_x},{root_y}"
    ));
    show_menu(
        state,
        MenuPurpose::Context {
            button_id: id.to_string(),
        },
        title,
        crate::context_menu_row_names(),
        root_x,
        root_y,
    );
}

pub(super) fn show_chooser(state: &mut HostState, spec: HotkeyChooserSpec) {
    show_menu(
        state,
        MenuPurpose::Chooser,
        spec.title,
        spec.names,
        spec.x,
        spec.y,
    );
}

fn show_menu(
    state: &mut HostState,
    purpose: MenuPurpose,
    title: String,
    names: Vec<String>,
    anchor_x: i32,
    anchor_y: i32,
) {
    close_menu(state, None);
    hide_tip(state);
    let Some((menu, rgba)) = PopupMenu::open(purpose, title, names, anchor_x, anchor_y) else {
        note("overlay-x11: chooser raster empty");
        return;
    };
    let (x, y, w, h) = (menu.x, menu.y, menu.w, menu.h);
    let Ok(win) = create_chooser_window(state, x, y, w, h) else {
        note("overlay-x11: chooser create failed");
        return;
    };
    paint::blit_rgba(state, win, w, h, &rgba, false);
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
            state.arrow_cursor,
            CurrentTime,
        )
    };
    let grab_ok = grab_status == Success as c_int;
    let row_n = menu.rows.len();
    state.chooser = Some(ChooserWindow {
        win,
        menu,
        mapped: true,
        grab_active: grab_ok,
    });
    // SAFETY: re-assert stacking after grab.
    unsafe {
        XMapRaised(state.display, win);
        x_flush(state.display);
    }
    note(&format!(
        "overlay-x11: chooser shown rows={} at {x},{y} (wanted {anchor_x},{anchor_y}) grab_status={grab_status} grab_ok={grab_ok}",
        row_n.saturating_sub(1),
    ));
    mark_site(&format!(
        "overlay:chooser:shown:grab={grab_status}:ok={grab_ok}:n={}",
        row_n.saturating_sub(1)
    ));
    if let Some(ctx) = &state.core.wake {
        ctx.request_repaint();
    }
}

/// Destroy the menu window and hand `result` to the app.
pub(super) fn close_menu(state: &mut HostState, result: Option<MenuResult>) {
    if let Some(ch) = state.chooser.take() {
        // SAFETY: matching XGrabPointer from show_menu; window live on this display.
        unsafe {
            if ch.grab_active {
                XUngrabPointer(state.display, CurrentTime);
            }
            if ch.mapped {
                x_unmap(state.display, ch.win);
            }
            x_destroy_window(state.display, ch.win);
            x_flush(state.display);
        }
    }
    if let Some(result) = result {
        crate::host_core::deliver_menu_result(&state.core, result);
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
/// Same cancel path as the Cancel row. Needed when `XGrabPointer` fails
/// (common under Wayland) so click-away still works over games.
pub(super) fn poll_chooser_outside_dismiss(state: &mut HostState, ptr: Option<(i32, i32, bool)>) {
    if !state.chooser.as_ref().is_some_and(|c| c.mapped) {
        return;
    }
    let (btn1, pos) = outside_press_sample(state, ptr);
    let Some(result) = state
        .chooser
        .as_mut()
        .and_then(|c| c.menu.outside_press(btn1, pos))
    else {
        return;
    };
    note("overlay-x11: chooser dismiss (poll outside)");
    mark_site("overlay:chooser:dismiss=poll_outside");
    close_menu(state, Some(result));
}
