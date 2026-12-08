//! Hub-fan OS hooks for the X11 overlay host.

use super::*;
use crate::host_core::{HostCore, HubFanHost};

impl HubFanHost for HostState {
    type Os = X11Button;
    const TAG: &'static str = "x11";

    fn core(&self) -> &HostCore<X11Button> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut HostCore<X11Button> {
        &mut self.core
    }

    fn move_mapped(&mut self, id: &str) {
        let Some(live) = self.core.buttons.get(id) else {
            return;
        };
        let (x, y, w, h, win, hit) = (
            live.spec.face.x,
            live.spec.face.y,
            live.spec.face.w,
            live.spec.face.h,
            live.win,
            live.hit,
        );
        // SAFETY: HostState display invariant; face+hit created on this display.
        unsafe {
            x_move_resize(self.display, hit, x, y, w, h);
            x_move_resize(self.display, win, x, y, w, h);
        }
    }

    fn sync_input(&mut self, id: &str) {
        let Some(live) = self.core.buttons.get(id) else {
            return;
        };
        let (hit, w, h, radius, enabled) = (
            live.hit,
            live.spec.face.w,
            live.spec.face.h,
            live.spec.face.corner_radius,
            live.spec.input_enabled,
        );
        sync_hit_input(self, hit, w, h, radius, enabled);
    }

    fn set_mapped(&mut self, id: &str, show: bool) {
        let Some(btn) = self.core.buttons.get(id) else {
            return;
        };
        let (hit, face) = (btn.hit, btn.win);
        if show {
            // SAFETY: HostState display invariant; face+hit created on this display.
            unsafe {
                if self.core.relocate && self.relocate_keep_above {
                    XMapRaised(self.display, face);
                    XMapRaised(self.display, hit);
                } else {
                    XMapWindow(self.display, face);
                    XMapWindow(self.display, hit);
                }
            }
            return;
        }
        if self.drag.as_ref().is_some_and(|d| d.id == id) {
            cancel_drag(self);
        }
        if self.tip.as_ref().is_some_and(|t| t.for_id == id) {
            hide_tip(self);
        }
        // SAFETY: HostState display invariant; face+hit created on this display.
        unsafe {
            x_unmap(self.display, hit);
            x_unmap(self.display, face);
        }
    }

    fn flush(&mut self) {
        // SAFETY: HostState display invariant.
        unsafe {
            x_flush(self.display);
        }
    }
}
