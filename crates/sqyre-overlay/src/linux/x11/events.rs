//! X event drain: expose, crossing, motion, and button routing for the X11 overlay host.

use super::*;
use crate::popup_menu::MenuEvent;

pub(super) fn drain_x_events(state: &mut HostState) -> bool {
    let mut saw_pointer = false;
    loop {
        // SAFETY: HostState display invariant.
        let pending = unsafe { XPending(state.display.as_ptr()) };
        if pending <= 0 {
            break;
        }
        // SAFETY: `XEvent` is a C union of POD structs; all-zero is a valid value.
        let mut event: XEvent = unsafe { std::mem::zeroed() };
        // SAFETY: HostState display invariant; `event` is written before any field reads below.
        unsafe {
            XNextEvent(state.display.as_ptr(), &mut event);
        }
        let ty = event.get_type();
        if ty == EnterNotify
            || ty == LeaveNotify
            || ty == MotionNotify
            || ty == ButtonPress
            || ty == ButtonRelease
        {
            saw_pointer = true;
        }
        if ty == Expose {
            // SAFETY: event type is Expose; expose union member is initialized.
            let win = unsafe { event.expose.window };
            // Skip face redraw storms while the grab window is fixed and only the
            // face is sliding — Expose on every move used to pile up under the grab.
            if state.drag.as_ref().is_some_and(|d| {
                state
                    .core
                    .buttons
                    .get(d.id())
                    .is_some_and(|b| b.win == win || b.hit == win)
            }) {
                continue;
            }
            if state
                .chooser
                .as_ref()
                .is_some_and(|c| c.win == win && c.mapped)
            {
                repaint_chooser(state);
                continue;
            }
            if state.tip.as_ref().is_some_and(|t| t.win == win && t.mapped) {
                if let Some(tip) = state.tip.as_ref() {
                    let (tw, th, rgba) = raster::rasterize_tip(&tip.text, tip.ui_scale);
                    if tw > 0 && th > 0 && !rgba.is_empty() {
                        paint::blit_rgba(state, tip.win, tw, th, &rgba, false);
                    }
                }
                continue;
            }
            let id = button_id_for_event_win(state, win);
            if let Some(id) = id {
                if let Some(b) = state.core.buttons.get(&id) {
                    paint::paint_button(state, b, true);
                }
            }
            continue;
        }
        if ty == EnterNotify || ty == LeaveNotify {
            // SAFETY: event type is Enter/Leave; crossing union member is initialized.
            let win = unsafe { event.crossing.window };
            let enter = ty == EnterNotify;
            if state
                .shield
                .as_ref()
                .is_some_and(|s| s.mapped && s.win == win)
            {
                // Shield ShapeInput is only button disks — Enter means move cursor.
                if enter && state.move_cursor != 0 {
                    // SAFETY: HostState display invariant; fleur cursor on this display.
                    unsafe {
                        XDefineCursor(state.display.as_ptr(), win, state.move_cursor);
                        x_flush(state.display.as_ptr());
                    }
                }
                continue;
            }
            if state
                .chooser
                .as_ref()
                .is_some_and(|c| c.mapped && c.win == win)
            {
                if !enter {
                    chooser_hover(state, None);
                }
                continue;
            }
            // Ignore leave/enter chatter while a grab drag is active, tip restack,
            // or click-through (Leave from emptying ShapeInput must not clear
            // polled hover).
            if button_crossing_deferred(
                state.click_through,
                state.drag.is_some(),
                state.suppress_crossing,
            ) {
                if state.click_through {
                    note_click_through_crossing_ignored();
                }
                continue;
            }
            let id = button_id_for_event_win(state, win);
            if let Some(id) = id {
                let mut need_paint = false;
                let mut tip_action: Option<(bool, String)> = None;
                if let Some(b) = state.core.buttons.get_mut(&id) {
                    if b.hovered != enter {
                        b.hovered = enter;
                        need_paint = true;
                        tip_action = Some((enter, id.clone()));
                    }
                }
                if need_paint {
                    if let Some(b) = state.core.buttons.get(&id) {
                        // Do not raise/restack here — that synthesizes more Leave/Enter
                        // and used to loop tip show↔hide (~1ms) freezing the host.
                        paint::paint_button(state, b, true);
                        apply_button_cursor(state, b.hit, b.hovered);
                    }
                }
                if let Some((show, tip_id)) = tip_action {
                    if show && !state.core.relocate {
                        show_tip_for(state, &tip_id);
                    } else if state.tip.as_ref().is_some_and(|t| t.for_id == tip_id) {
                        hide_tip(state);
                    }
                }
            }
            continue;
        }
        if ty == MotionNotify {
            // SAFETY: event type is MotionNotify; XMotionEvent overlay is valid.
            let (win, x, y, root_x, root_y) = unsafe {
                let m = &*(&event as *const XEvent as *const x11::xlib::XMotionEvent);
                (m.window, m.x, m.y, m.x_root, m.y_root)
            };
            if let Some(ch) = state.chooser.as_ref().filter(|c| c.mapped) {
                let local = (ch.win == win || ch.grab_active).then_some((x, y));
                chooser_hover(state, local);
                continue;
            }
            let _ = (win, x, y);
            if state.drag.is_some() {
                relocate_drag_to(state, root_x, root_y);
            }
            continue;
        }
        if ty == ButtonPress {
            // SAFETY: event type is ButtonPress; XButtonEvent overlay is valid.
            let (win, button, x, y, root_x, root_y) = unsafe {
                let b = &*(&event as *const XEvent as *const x11::xlib::XButtonEvent);
                (b.window, b.button, b.x, b.y, b.x_root, b.y_root)
            };
            if button == BUTTON_RIGHT {
                if state.chooser.as_ref().is_some_and(|c| c.mapped) {
                    dismiss_menu(state);
                    continue;
                }
                hide_tip(state);
                let id = button_id_for_event_win(state, win)
                    .or_else(|| button_id_at_root(state, root_x, root_y));
                if let Some(id) = id {
                    note(&format!(
                        "overlay-x11: ButtonPress-context id={id} at {root_x},{root_y}"
                    ));
                    mark_site(&format!("overlay:btn3-context:{id}"));
                    open_overlay_context_menu(state, &id, root_x, root_y);
                } else {
                    note(&format!(
                        "overlay-x11: ButtonPress-context miss win={win} at {root_x},{root_y}"
                    ));
                }
                continue;
            }
            if button != BUTTON_LEFT {
                continue;
            }
            if state.chooser.as_ref().is_some_and(|c| c.mapped) {
                let chooser_hit = state.chooser.as_ref().map(|c| c.win);
                mark_site(&format!(
                    "overlay:chooser:btn={button}:win={win}:xy={x},{y}:root={root_x},{root_y}:hit={}",
                    chooser_hit == Some(win)
                ));
                let event = match state.chooser.as_mut() {
                    Some(ch) if chooser_hit == Some(win) || ch.grab_active => {
                        ch.menu.press_local(x, y)
                    }
                    Some(ch) => {
                        note("overlay-x11: chooser dismiss (other win)");
                        mark_site("overlay:chooser:dismiss=other_win");
                        MenuEvent::Close(ch.menu.dismissed())
                    }
                    None => MenuEvent::None,
                };
                apply_menu_event(state, event);
                continue;
            }
            if state
                .shield
                .as_ref()
                .is_some_and(|s| s.mapped && s.win == win)
            {
                if state.core.relocate {
                    if let Some(id) = button_id_at_root(state, root_x, root_y) {
                        begin_relocate_drag(state, &id, root_x, root_y, "shield");
                    }
                }
                continue;
            }
            let id = button_id_for_event_win(state, win);
            let Some(id) = id else {
                continue;
            };
            if state.core.relocate {
                begin_relocate_drag(state, &id, root_x, root_y, "ungrab+poll");
                continue;
            }
            on_overlay_press(state, &id);
            continue;
        }
        if ty == ButtonRelease {
            // SAFETY: event type is ButtonRelease; XButtonEvent overlay is valid.
            let (win, button, x, y, root_x, root_y) = unsafe {
                let b = &*(&event as *const XEvent as *const x11::xlib::XButtonEvent);
                (b.window, b.button, b.x, b.y, b.x_root, b.y_root)
            };
            if button != BUTTON_LEFT {
                continue;
            }
            if let Some(ch) = state.chooser.as_mut().filter(|c| c.mapped) {
                let event = ch.menu.release_local(x, y);
                apply_menu_event(state, event);
                let _ = win;
                continue;
            }
            if let Some(drag) = state.drag.as_ref() {
                if drag.poll_track {
                    // Release is detected by poll_relocate_pointer (ungrabbed).
                    continue;
                }
                note("overlay-x11: relocate-release");
                mark_site("overlay-x11:relocate-release");
                commit_drag(state);
                continue;
            }
            mark_site(&format!("overlay-x11:release:{root_x},{root_y}"));
            on_overlay_release(state, root_x, root_y);
        }
    }
    // SAFETY: HostState display invariant.
    unsafe {
        x_flush(state.display.as_ptr());
    }
    saw_pointer
}
