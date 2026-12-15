//! Wayland layer-shell overlay host thread.

use super::*;
use crate::host_common::{button_should_show, SpecDelta, TipRefreshInput};
use crate::host_core::{
    apply_hosted_visibility, apply_hub_fan_cmd, button_at, deliver_menu_result, hub_fan_press_at,
    press_button, reconcile_specs, release_button, tick_hub_fan, HostCore, HubFanHost, Live,
    RelocateDrag, SpecHost,
};
use crate::hub_fan::HUB_FAN_TICK_MS;
use crate::popup_menu::{MenuEvent, MenuPurpose, MenuResult, PopupMenu};
use sqyre_next_adapters::host::LayerShellConn;
use sqyre_next_ports::diag::{event_log, note};
use std::time::Instant;

pub(super) fn host_loop(
    cmd_rx: Receiver<HostCmd>,
    queues: HostQueues,
    stop: Arc<AtomicBool>,
    session: Arc<dyn CaptureSession>,
    monitors: Arc<dyn MonitorLayout>,
) {
    let mut conn = match LayerShellConn::connect() {
        Ok(c) => c,
        Err(e) => {
            note(&format!("overlay-wl: connect failed: {e}"));
            return;
        }
    };
    let outputs = conn.outputs();
    if outputs.is_empty() {
        note("overlay-wl: no outputs");
        return;
    }
    let seat = match conn.state.seat.clone() {
        Some(s) => s,
        None => {
            note("overlay-wl: no seat");
            return;
        }
    };
    let qh = conn.queue.handle();
    let pointer = seat.get_pointer(&qh, ());
    let _ = conn.roundtrip();

    let mut state = HostState {
        conn,
        pointer: Some(pointer),
        core: HostCore::new(queues),
        session,
        monitors,
        surface_to_button: HashMap::new(),
        tip: None,
        chooser: None,
        relocate_keep_above: false,
        drag: None,
        last_ptr: (0, 0),
        outputs,
    };

    event_log("SQYRE_OVERLAY", &[("backend", "wayland-layer-shell")]);
    note("overlay-wl: layer-shell host running");

    let mut last_busy = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        while let Ok(cmd) = cmd_rx.try_recv() {
            if matches!(cmd, HostCmd::Shutdown) {
                destroy_all(&mut state);
                return;
            }
            handle_cmd(&mut state, cmd);
        }

        // Pump Wayland.
        let _ = state.conn.conn.flush();
        if let Some(guard) = state.conn.conn.prepare_read() {
            let _ = guard.read();
        }
        let _ = state.conn.queue.dispatch_pending(&mut state.conn.state);

        // Drain grab-style pointer samples from LayerShellState into host actions.
        // Overlay uses enter/button via surface focus tracked in HostState by polling
        // portal cursor + hit tests when grab accum moves, and also processes
        // LayerShellState.grab for global dismiss.
        drain_pointer(&mut state);

        if state.core.hub_fan.animating() {
            let _ = tick_hub_fan(&mut state);
        }

        // Busy spinner refresh.
        if last_busy.elapsed() >= Duration::from_millis(50) {
            last_busy = Instant::now();
            refresh_busy(&mut state);
        }

        apply_gate_visibility(&mut state);
        std::thread::sleep(Duration::from_millis(HUB_FAN_TICK_MS.min(16)));
    }
    destroy_all(&mut state);
}

fn handle_cmd(state: &mut HostState, cmd: HostCmd) {
    match cmd {
        HostCmd::SetButtons(specs) => reconcile_specs(state, specs),
        HostCmd::SetRelocateMode(on) => {
            if !on {
                state.cancel_drag();
            }
            state.core.relocate = on;
        }
        HostCmd::SetRelocateKeepAbove(on) => {
            state.relocate_keep_above = on;
        }
        HostCmd::SetVisibilityMap(map) => {
            state.core.queues.visibility = map;
        }
        HostCmd::SetWake(wake) => {
            state.core.wake = Some(wake);
        }
        HostCmd::SetHubFanDismiss(on) => {
            if state.core.set_hub_fan_dismiss(on) {
                note(&format!("overlay-wl: hub_fan_dismiss={on}"));
            }
        }
        HostCmd::SetHubFan { expanded, snap } => {
            apply_hub_fan_cmd(state, expanded, snap);
        }
        HostCmd::ShowChooser(spec) => show_chooser(state, spec),
        HostCmd::HideChooser => close_menu(state, None),
        HostCmd::SetCaptureOmit(omit, ack) => {
            state.core.capture_omit = omit;
            apply_gate_visibility(state);
            let _ = ack.send(());
        }
        HostCmd::Shutdown => {}
    }
}

/// Null-buffer commit — Wayland unmap (XUnmapWindow / SW_HIDE equivalent).
fn unmap_surface(surface: &wl_surface::WlSurface) {
    surface.attach(None, 0, 0);
    surface.commit();
}

fn sync_button_input(state: &mut HostState, id: &str) {
    let Some(btn) = state.core.buttons.get(id) else {
        return;
    };
    if btn.spec.input_enabled {
        let _ = state.conn.set_input_full(&btn.surface);
    } else {
        let _ = state.conn.set_input_empty(&btn.surface);
    }
    btn.surface.commit();
    state.conn.flush();
}

impl HubFanHost for HostState {
    type Os = WlButton;
    const TAG: &'static str = "wl";

    fn core(&self) -> &HostCore<WlButton> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut HostCore<WlButton> {
        &mut self.core
    }

    fn move_mapped(&mut self, id: &str) {
        reposition_button(self, id);
    }

    fn sync_input(&mut self, id: &str) {
        sync_button_input(self, id);
    }

    fn set_mapped(&mut self, id: &str, show: bool) {
        if show {
            reposition_button(self, id);
            return;
        }
        if self.tip.as_ref().is_some_and(|t| t.for_id == id) {
            hide_tip(self);
        }
        if self.drag.as_ref().is_some_and(|d| d.id() == id) {
            self.drag = None;
        }
        if let Some(b) = self.core.buttons.get(id) {
            let _ = self.conn.set_input_empty(&b.surface);
            unmap_surface(&b.surface);
        }
        self.conn.flush();
    }

    fn flush(&mut self) {
        self.conn.flush();
    }
}

impl SpecHost for HostState {
    fn create(&mut self, spec: OverlayButtonSpec) {
        let id = spec.id.clone();
        if let Err(e) = create_button(self, spec) {
            note(&format!("overlay-wl: create_button id={id}: {e}"));
        }
    }

    fn update(&mut self, id: &str, delta: SpecDelta) {
        // One configure + attach covers move, resize, and repaint.
        let changed = delta.geom() || delta.style || delta.input;
        if changed && self.core.buttons.get(id).is_some_and(|b| b.mapped) {
            reposition_button(self, id);
        }
    }

    fn destroy(&mut self, live: Live<WlButton>) {
        let id = live.spec.id.as_str();
        self.surface_to_button.retain(|_, bid| bid != id);
        live.layer.destroy();
        live.surface.destroy();
    }

    fn drag_id(&self) -> Option<&str> {
        self.drag.as_ref().map(RelocateDrag::id)
    }

    fn cancel_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let id = drag.id().to_string();
        if drag.cancel(&mut self.core).is_some() {
            reposition_button(self, &id);
        }
    }

    fn tip_view(&self) -> Option<TipRefreshInput<'_>> {
        self.tip.as_ref().map(|tip| TipRefreshInput {
            for_id: tip.for_id.as_str(),
            text: tip.text.as_str(),
            ui_scale: tip.ui_scale,
            mapped: true,
        })
    }

    fn show_tip(&mut self, id: &str) {
        show_tip_for(self, id);
    }

    fn hide_tip(&mut self) {
        hide_tip(self);
    }

    fn after_specs(&mut self) {
        self.conn.flush();
    }
}

fn create_button(
    state: &mut HostState,
    spec: OverlayButtonSpec,
) -> Result<(), crate::linux::wayland::OverlayError> {
    let show = button_should_show(
        &spec.id,
        spec.visibility_gated,
        &state.core.visibility_context(),
    );
    let geom = pick_output(state, spec.face.x, spec.face.y)?;
    let (surface, layer) = state
        .conn
        .create_overlay_surface(
            &geom.output,
            &format!("sqyre-btn-{}", spec.id),
            zwlr_layer_surface_v1::KeyboardInteractivity::None,
        )
        .map_err(|e| crate::linux::wayland::OverlayError::Wayland(e.to_string()))?;
    if show && spec.input_enabled {
        let _ = state.conn.set_input_full(&surface);
    } else {
        let _ = state.conn.set_input_empty(&surface);
    }
    let rect = sqyre_next_adapters::host::KeptDesktopRect {
        x: spec.face.x,
        y: spec.face.y,
        w: spec.face.w.max(1) as i32,
        h: spec.face.h.max(1) as i32,
    };
    let (lw, lh) = LayerShellConn::position_layer(&layer, rect, &geom);
    state.conn.state.configure_serial = None;
    surface.commit();
    if !state.conn.wait_configure(8) {
        layer.destroy();
        surface.destroy();
        return Err(crate::linux::wayland::OverlayError::Wayland(
            "configure timeout".into(),
        ));
    }
    let serial = state
        .conn
        .state
        .configure_serial
        .take()
        .ok_or_else(|| crate::linux::wayland::OverlayError::Wayland("no serial".into()))?;
    layer.ack_configure(serial);
    // Closed hub satellites stay created-but-unmapped (warm for the next open).
    // Attaching pixels then hiding via input-only left ghosts on KWin.
    if show {
        let (pw, ph, pixels) = paint_button_pixels(&spec, false, false);
        let image = ArgbImage {
            w: pw,
            h: ph,
            data: &pixels,
        };
        attach_face(&mut state.conn, &surface, &geom, lw, lh, image)?;
    }
    let sid = surface.id().protocol_id();
    state.surface_to_button.insert(sid, spec.id.clone());
    let mut live = Live::new(spec, WlButton { surface, layer });
    live.mapped = show;
    state.core.buttons.insert(live.spec.id.clone(), live);
    state.conn.flush();
    Ok(())
}

fn reposition_button(state: &mut HostState, id: &str) {
    let Some(btn) = state.core.buttons.get(id) else {
        return;
    };
    if !btn.mapped {
        return;
    }
    let (x, y, w, h) = (
        btn.spec.face.x,
        btn.spec.face.y,
        btn.spec.face.w.max(1) as i32,
        btn.spec.face.h.max(1) as i32,
    );
    let hovered = btn.hovered;
    let spec = btn.spec.clone();
    let Ok(geom) = pick_output(state, x, y) else {
        return;
    };
    let Some(btn) = state.core.buttons.get_mut(id) else {
        return;
    };
    if spec.input_enabled {
        let _ = state.conn.set_input_full(&btn.surface);
    } else {
        let _ = state.conn.set_input_empty(&btn.surface);
    }
    let rect = sqyre_next_adapters::host::KeptDesktopRect { x, y, w, h };
    let (lw, lh) = LayerShellConn::position_layer(&btn.layer, rect, &geom);
    state.conn.state.configure_serial = None;
    btn.surface.commit();
    if !state.conn.wait_configure(8) {
        return;
    }
    if let Some(serial) = state.conn.state.configure_serial.take() {
        btn.layer.ack_configure(serial);
    }
    let busy = state
        .core
        .queues
        .running_macro
        .lock()
        .as_ref()
        .is_some_and(|n| n.key() == &sqyre_next_domain::NameKey::of(&spec.macro_name));
    let (pw, ph, pixels) = paint_button_pixels(&spec, hovered, busy);
    let image = ArgbImage {
        w: pw,
        h: ph,
        data: &pixels,
    };
    let _ = attach_face(&mut state.conn, &btn.surface, &geom, lw, lh, image);
    state.conn.flush();
}

fn repaint_button(state: &mut HostState, id: &str) {
    reposition_button(state, id);
}

fn destroy_all(state: &mut HostState) {
    close_menu(state, None);
    hide_tip(state);
    let buttons = std::mem::take(&mut state.core.buttons);
    for (_, live) in buttons {
        state.destroy(live);
    }
    if let Some(p) = state.pointer.take() {
        p.release();
    }
    state.conn.flush();
}

fn pick_output(
    state: &HostState,
    x: i32,
    y: i32,
) -> Result<OutputGeom, crate::linux::wayland::OverlayError> {
    let cosmic = sqyre_next_adapters::host::cosmic_desktop_session();
    let pt = sqyre_next_adapters::host::KeptDesktopRect { x, y, w: 1, h: 1 };
    for o in &state.outputs {
        let dest = output_desktop_rect(o.x, o.y, o.width, o.height, o.scale, cosmic);
        if dest.overlaps(pt) {
            return Ok(o.clone());
        }
    }
    state
        .outputs
        .first()
        .cloned()
        .ok_or_else(|| crate::linux::wayland::OverlayError::Wayland("no output".into()))
}

fn apply_gate_visibility(state: &mut HostState) {
    apply_hosted_visibility(state);
}

fn refresh_busy(state: &mut HostState) {
    let running = state.core.queues.running_macro.lock().clone();
    let Some(name) = running else {
        return;
    };
    let ids: Vec<String> = state
        .core
        .buttons
        .iter()
        .filter(|(_, b)| sqyre_next_domain::NameKey::of(&b.spec.macro_name) == *name.key())
        .map(|(id, _)| id.clone())
        .collect();
    for id in ids {
        repaint_button(state, &id);
    }
}

fn drain_pointer(state: &mut HostState) {
    // Prefer portal/desktop cursor; fall back to LayerShellState.grab samples.
    let ptr = state
        .session
        .cursor(sqyre_next_ports::CursorSource::Desktop)
        .or_else(|| {
            let g = state.conn.state.grab;
            if g.moved {
                Some((g.x, g.y))
            } else {
                None
            }
        });
    let Some((px, py)) = ptr else {
        // Still check escape / clicks from grab accum when exclusive grab isn't ours —
        // for overlay we synthesize clicks via seat only when over our surfaces.
        process_grab_clicks(state);
        return;
    };
    state.last_ptr = (px, py);

    if let Some(drag) = state.drag.as_ref().filter(|_| state.core.relocate) {
        if drag.move_to(&mut state.core, px, py).is_some() {
            let id = drag.id().to_string();
            reposition_button(state, &id);
        }
    }

    if let Some(ch) = state.chooser.as_mut() {
        let local = ch
            .menu
            .contains(px, py)
            .then(|| (px - ch.menu.x, py - ch.menu.y));
        let event = ch.menu.hover_local(local);
        apply_menu_event(state, event);
    }

    // Hover tip
    let over = button_at(&state.core, px, py);
    update_hover(state, over.as_deref());

    process_grab_clicks(state);

    // Hub dismiss: outside left-click while dismiss armed.
    // The grab accumulator already counts presses, so each one is an edge.
    let g = state.conn.state.grab;
    if state.core.hub_fan_dismiss && g.left_clicks > 0 {
        hub_fan_press_at(state, px, py);
    }
    // Clear accum
    state.conn.state.grab = sqyre_next_adapters::host::GrabAccum {
        x: px,
        y: py,
        ..Default::default()
    };
}

fn process_grab_clicks(state: &mut HostState) {
    let g = state.conn.state.grab;
    let (px, py) = state.last_ptr;
    if g.left_clicks > 0 {
        if let Some(ch) = state.chooser.as_mut() {
            // The open menu owns presses: rows arm, the title does nothing,
            // outside cancels.
            let event = if ch.menu.contains(px, py) {
                ch.menu.press_local(px - ch.menu.x, py - ch.menu.y)
            } else {
                MenuEvent::Close(ch.menu.dismissed())
            };
            apply_menu_event(state, event);
        } else if state.core.relocate {
            if let Some(id) = button_at(&state.core, px, py) {
                state.drag = RelocateDrag::begin(&state.core, &id, px, py);
            }
        } else if let Some(id) = button_at(&state.core, px, py) {
            press_button(state, &id);
        }
    }
    if g.left_releases > 0 {
        if let Some(drag) = state.drag.take() {
            drag.commit(&state.core);
        }
        if state.core.press.armed_id().is_some() {
            let over = button_at(&state.core, px, py);
            release_button(state, over.as_deref());
        }
        if let Some(ch) = state.chooser.as_mut() {
            let event = ch.menu.release_local(px - ch.menu.x, py - ch.menu.y);
            apply_menu_event(state, event);
        }
    }
    // Right click → context (BTN_RIGHT = 0x111) — not in GrabAccum; skip for now /
    // use pending from third button if we extend GrabAccum later.
}

fn update_hover(state: &mut HostState, over: Option<&str>) {
    let ids: Vec<String> = state.core.buttons.keys().cloned().collect();
    for id in ids {
        let want = over == Some(id.as_str());
        let Some(btn) = state.core.buttons.get_mut(&id) else {
            continue;
        };
        if btn.hovered == want {
            continue;
        }
        btn.hovered = want;
        repaint_button(state, &id);
        if want {
            show_tip_for(state, &id);
        } else if state.tip.as_ref().is_some_and(|t| t.for_id == id) {
            hide_tip(state);
        }
    }
}

fn show_tip_for(state: &mut HostState, id: &str) {
    let monitors = crate::host_common::monitor_rects(state.monitors.as_ref());
    let layout = state
        .core
        .buttons
        .get(id)
        .and_then(|btn| crate::os_popup::layout_tip(&btn.spec, &monitors));
    hide_tip(state);
    let Some(crate::os_popup::TipLayout {
        text,
        ui_scale,
        w: tw,
        h: th,
        rgba,
        x: tx,
        y: ty,
    }) = layout
    else {
        return;
    };
    let argb = rgba_to_wayland_argb(&rgba);
    let Ok(geom) = pick_output(state, tx, ty) else {
        return;
    };
    let Ok((surface, layer)) = state.conn.create_overlay_surface(
        &geom.output,
        "sqyre-tip",
        zwlr_layer_surface_v1::KeyboardInteractivity::None,
    ) else {
        return;
    };
    let _ = state.conn.set_input_empty(&surface);
    let rect = sqyre_next_adapters::host::KeptDesktopRect {
        x: tx,
        y: ty,
        w: tw as i32,
        h: th as i32,
    };
    let (lw, lh) = LayerShellConn::position_layer(&layer, rect, &geom);
    state.conn.state.configure_serial = None;
    surface.commit();
    if !state.conn.wait_configure(8) {
        layer.destroy();
        surface.destroy();
        return;
    }
    if let Some(serial) = state.conn.state.configure_serial.take() {
        layer.ack_configure(serial);
    }
    let image = ArgbImage {
        w: tw,
        h: th,
        data: &argb,
    };
    let _ = attach_face(&mut state.conn, &surface, &geom, lw, lh, image);
    state.tip = Some(TipSurface {
        for_id: id.to_string(),
        text,
        ui_scale,
        surface,
        layer,
    });
    state.conn.flush();
}

fn hide_tip(state: &mut HostState) {
    if let Some(tip) = state.tip.take() {
        tip.layer.destroy();
        tip.surface.destroy();
        state.conn.flush();
    }
}

fn show_chooser(state: &mut HostState, spec: HotkeyChooserSpec) {
    close_menu(state, None);
    let monitors = crate::host_common::monitor_rects(state.monitors.as_ref());
    let Some((menu, rgba)) = PopupMenu::open(
        MenuPurpose::Chooser,
        spec.title,
        spec.names,
        spec.x,
        spec.y,
        &monitors,
    ) else {
        return;
    };
    let Ok(geom) = pick_output(state, menu.x, menu.y) else {
        return;
    };
    let Ok((surface, layer)) = state.conn.create_overlay_surface(
        &geom.output,
        "sqyre-chooser",
        zwlr_layer_surface_v1::KeyboardInteractivity::None,
    ) else {
        return;
    };
    let _ = state.conn.set_input_full(&surface);
    let rect = sqyre_next_adapters::host::KeptDesktopRect {
        x: menu.x,
        y: menu.y,
        w: menu.w as i32,
        h: menu.h as i32,
    };
    let (lw, lh) = LayerShellConn::position_layer(&layer, rect, &geom);
    state.conn.state.configure_serial = None;
    surface.commit();
    if !state.conn.wait_configure(8) {
        layer.destroy();
        surface.destroy();
        return;
    }
    if let Some(serial) = state.conn.state.configure_serial.take() {
        layer.ack_configure(serial);
    }
    let argb = rgba_to_wayland_argb(&rgba);
    let image = ArgbImage {
        w: menu.w,
        h: menu.h,
        data: &argb,
    };
    let _ = attach_face(&mut state.conn, &surface, &geom, lw, lh, image);
    state.chooser = Some(ChooserSurface {
        menu,
        surface,
        layer,
        geom,
        lw,
        lh,
    });
    state.conn.flush();
}

fn repaint_chooser(state: &mut HostState) {
    let Some(ch) = state.chooser.as_mut() else {
        return;
    };
    let Some(rgba) = ch.menu.paint() else {
        return;
    };
    let argb = rgba_to_wayland_argb(&rgba);
    let image = ArgbImage {
        w: ch.menu.w,
        h: ch.menu.h,
        data: &argb,
    };
    let _ = attach_face(&mut state.conn, &ch.surface, &ch.geom, ch.lw, ch.lh, image);
    state.conn.flush();
}

fn apply_menu_event(state: &mut HostState, event: MenuEvent) {
    match event {
        MenuEvent::None => {}
        MenuEvent::Repaint => repaint_chooser(state),
        MenuEvent::Close(result) => close_menu(state, Some(result)),
    }
}

/// Destroy the chooser surface and hand `result` to the app.
fn close_menu(state: &mut HostState, result: Option<MenuResult>) {
    if let Some(ch) = state.chooser.take() {
        ch.layer.destroy();
        ch.surface.destroy();
        state.conn.flush();
    }
    if let Some(result) = result {
        deliver_menu_result(&state.core, result);
    }
}
