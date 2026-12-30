//! Right-click context menu window for the X11 overlay host.
//!
//! Rows, hover, press → release → pick, and outside dismiss live in
//! [`PopupMenu`]; this module creates, paints, grabs, and destroys the window.

use super::*;
use crate::context_menu::OverlayButtonContextAction;
use crate::popup_menu::{MenuEvent, PopupMenu};
use sqyre_domain::LogType;

pub(super) struct MenuWindow {
    /// Painted panel that also takes input. Unlike overlay buttons there is no
    /// `InputOnly` hit cover: XWayland gives InputOnly windows no Wayland surface,
    /// so the compositor would only route clicks to it over another X window.
    pub(super) win: Window,
    pub(super) menu: PopupMenu,
    pub(super) mapped: bool,
    pub(super) grab_active: bool,
}

pub(super) fn repaint_menu(state: &mut HostState) {
    let Some(open) = state.menu.as_mut().filter(|c| c.mapped) else {
        return;
    };
    let Some(rgba) = open.menu.paint() else {
        return;
    };
    let (win, w, h) = (open.win, open.menu.w, open.menu.h);
    paint::blit_rgba(state, win, w, h, &rgba, false);
    // SAFETY: HostState display invariant: `state.display.as_ptr()` is open on this thread.
    unsafe {
        x_flush(state.display.as_ptr());
    }
}

/// Feed a menu event back to the window: repaint or close.
pub(super) fn apply_menu_event(state: &mut HostState, event: MenuEvent) {
    match event {
        MenuEvent::None => {}
        MenuEvent::Repaint => repaint_menu(state),
        MenuEvent::Close(action) => {
            note(
                LogType::OverlayButtons,
                &format!("overlay-x11: menu closed {action:?}"),
            );
            mark_site("overlay:menu:close");
            close_menu(state, action);
        }
    }
}

/// Pointer moved to panel-local `(x, y)`, or left the panel (`None`).
pub(super) fn menu_hover(state: &mut HostState, local: Option<(i32, i32)>) {
    let Some(open) = state.menu.as_mut() else {
        return;
    };
    let event = open.menu.hover_local(local);
    apply_menu_event(state, event);
}

/// Arrow cursor over the menu (fullscreen games often blank theirs).
///
/// No XFixesShowCursor: it only undoes this client's own HideCursor, so it cannot
/// reveal a game's hidden cursor, and the paired HideCursor on dismiss would hide
/// the pointer over every X window (including Sqyre) until exit.
pub(super) fn define_menu_cursor(state: &HostState, win: Window) {
    if state.arrow_cursor == 0 {
        return;
    }
    // SAFETY: HostState display invariant; win created on this display.
    unsafe {
        XDefineCursor(state.display.as_ptr(), win, state.arrow_cursor);
        x_flush(state.display.as_ptr());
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
    note(
        LogType::OverlayButtons,
        &format!("overlay-x11: context menu id={id} at {root_x},{root_y}"),
    );
    close_menu(state, None);
    hide_tip(state);
    let monitors = monitor_rects(state.monitors.as_ref());
    let Some((menu, rgba)) = PopupMenu::open(id.to_string(), title, root_x, root_y, &monitors)
    else {
        note(
            LogType::OverlayButtons.failed(),
            "overlay-x11: menu raster empty",
        );
        return;
    };
    let (x, y, w, h) = (menu.x, menu.y, menu.w, menu.h);
    let Ok(win) = create_menu_window(state, x, y, w, h) else {
        note(
            LogType::OverlayButtons.failed(),
            "overlay-x11: menu create failed",
        );
        return;
    };
    paint::blit_rgba(state, win, w, h, &rgba, false);
    // SAFETY: HostState display invariant.
    unsafe {
        XMapRaised(state.display.as_ptr(), win);
        XSync(state.display.as_ptr(), False);
    }
    define_menu_cursor(state, win);
    let grab_mask = (ButtonPressMask
        | ButtonReleaseMask
        | PointerMotionMask
        | EnterWindowMask
        | LeaveWindowMask) as c_uint;
    // Grab so outside clicks dismiss under fullscreen games. On Wayland the grab
    // often fails — [`poll_menu_outside_dismiss`] covers that path.
    // SAFETY: HostState display invariant; `win` was just created and mapped on it.
    let grab_status = unsafe {
        XGrabPointer(
            state.display.as_ptr(),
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
    state.menu = Some(MenuWindow {
        win,
        menu,
        mapped: true,
        grab_active: grab_ok,
    });
    // SAFETY: re-assert stacking after grab.
    unsafe {
        XMapRaised(state.display.as_ptr(), win);
        x_flush(state.display.as_ptr());
    }
    note(LogType::OverlayButtons, &format!(
        "overlay-x11: menu shown rows={} at {x},{y} (wanted {root_x},{root_y}) grab_status={grab_status} grab_ok={grab_ok}",
        row_n.saturating_sub(1),
    ));
    mark_site(&format!(
        "overlay:menu:shown:grab={grab_status}:ok={grab_ok}:n={}",
        row_n.saturating_sub(1)
    ));
    if let Some(wake) = &state.core.wake {
        wake();
    }
}

/// Destroy the menu window and hand a picked action to the app.
pub(super) fn close_menu(state: &mut HostState, action: Option<OverlayButtonContextAction>) {
    if let Some(open) = state.menu.take() {
        // SAFETY: matching XGrabPointer from open_overlay_context_menu; window live on this display.
        unsafe {
            if open.grab_active {
                XUngrabPointer(state.display.as_ptr(), CurrentTime);
            }
            if open.mapped {
                x_unmap(state.display.as_ptr(), open.win);
            }
            x_destroy_window(state.display.as_ptr(), open.win);
            x_flush(state.display.as_ptr());
        }
    }
    if let Some(action) = action {
        crate::host_core::deliver_context_action(&state.core, action);
    }
}

/// Painted, input-owning override-redirect panel (see [`MenuWindow::win`]).
pub(super) fn create_menu_window(
    state: &HostState,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) -> Result<Window, OverlayError> {
    let bg_pixel = alloc_color(state, tip_bg_rgb());
    // SAFETY: HostState display invariant — same lifecycle as button faces.
    unsafe {
        let face = OverlayWindow::default_visual(x, y, w, h)
            .background(bg_pixel)
            .border(bg_pixel)
            .backing_store()
            .events(
                ExposureMask
                    | ButtonPressMask
                    | ButtonReleaseMask
                    | PointerMotionMask
                    | EnterWindowMask
                    | LeaveWindowMask,
            )
            .create(state.display.as_ptr(), "menu")
            .map_err(|_| OverlayError::CreateWindow("menu"))?
            .window;
        register_overlay_window(state.display.as_ptr(), state.root, face, OVERLAY_WM_TITLE);
        for kind in [SHAPE_BOUNDING, SHAPE_INPUT] {
            let radius = tip_corner_px(1.0);
            paint::apply_rounded_region(state.display.as_ptr(), face, kind, w, h, radius);
        }
        Ok(face)
    }
}

/// Dismiss the menu on a left-press outside its rect.
///
/// Same cancel path as the Cancel row. Needed when `XGrabPointer` fails
/// (common under Wayland) so click-away still works over games.
pub(super) fn poll_menu_outside_dismiss(state: &mut HostState, ptr: Option<(i32, i32, bool)>) {
    if !state.menu.as_ref().is_some_and(|c| c.mapped) {
        return;
    }
    let (btn1, pos) = outside_press_sample(state, ptr);
    if !state
        .menu
        .as_mut()
        .is_some_and(|c| c.menu.outside_press(btn1, pos))
    {
        return;
    }
    note(
        LogType::OverlayButtons,
        "overlay-x11: menu dismiss (poll outside)",
    );
    mark_site("overlay:menu:dismiss=poll_outside");
    close_menu(state, None);
}
