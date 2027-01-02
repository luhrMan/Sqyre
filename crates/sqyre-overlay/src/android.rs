//! Accessibility-overlay windows for macro buttons (Android).
//!
//! The activity stops drawing while another app is in front, so this
//! host thread shows and hides windows itself from the focus report
//! and the image-gate found-map (the rules in
//! [`crate::button_visibility`]). A tap classifies exactly like a
//! desktop press (stop / busy-ignore / fire, by the run session's
//! mark) and fires through the constructor closures the app wires to
//! its shell events; relocate drags and long-press context picks
//! queue there too, for the app's next frame.
//!
//! Copied policy from `sqyre-overlay`'s `android.rs` at `f40e66e1`,
//! reshaped (Decision 3): window calls go through the adapters
//! surface over the kept `sqyre-android` bridge, focus reads through
//! the ports focuser, and the omit hook is this host's own (handed to
//! the façade's `SpanCounter` slot), not a kept-crate global.

use crate::button_visibility::{clamp_origin, shown_buttons, AndroidButtonSpec};
use crate::host_common::OmitHook;
use crate::host_common::StopFn;
use crate::host_press::overlay_press_kind;
use crate::overlay_windows::{OverlayWindowError, OverlayWindows};
use crate::raster::{self, ButtonPaint};
use crate::run_controls::{RunControl, RunControls, RunState, StopPlace};
use parking_lot::{Condvar, Mutex};
use sqyre_android::OverlayTouch;
use sqyre_domain::LogType;
use sqyre_domain::{kind, EntityName, NameKey};
use sqyre_ports::diag::{event_log, note};
use sqyre_ports::WindowFocuser;
use sqyre_theme::brand_s::SWEEP_PER_SEC;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const IDLE_TICK: Duration = Duration::from_millis(100);
const BUSY_TICK: Duration = Duration::from_millis(50);
const OMIT_ACK_WAIT: Duration = Duration::from_millis(500);

/// What the constructor hands the host: the windows surface, the
/// ports reads, the run-session slot, and the app's tap/move/context
/// closures (wired to real shell-event methods by the app).
pub struct AndroidHostServices {
    /// Overlay window calls (adapters over the kept bridge).
    pub windows: Arc<OverlayWindows>,
    /// Foreground-window reads for the focus gate.
    pub focuser: Arc<dyn WindowFocuser>,
    /// The run session's mark (busy / press-to-stop), never a selection.
    pub running: crate::RunningMark,
    /// Press-to-stop setting.
    pub press_stops: Arc<AtomicBool>,
    /// Image-gate found-map shared with the gate poller.
    pub found_map: Arc<Mutex<HashMap<String, bool>>>,
    /// Raises the run's stop on a press-to-stop tap.
    pub stop_raiser: StopFn,
    /// A tap that fires: launch this macro (by name).
    pub on_tap_run: Arc<dyn Fn(&str) + Send + Sync>,
    /// A relocate drag settled: queue the move for one commit.
    pub on_move: Arc<dyn Fn(&str, i32, i32) + Send + Sync>,
    /// A long-press pick (`disable` / `open_settings` wire words).
    pub on_context: Arc<dyn Fn(&str, &str) + Send + Sync>,
    /// What the run in flight is doing, known without a frame.
    pub run_state: Arc<dyn Fn() -> RunState + Send + Sync>,
    /// Continue was pressed.
    pub on_continue: Arc<dyn Fn() + Send + Sync>,
    /// The Stop button was dropped here.
    pub on_stop_moved: Arc<dyn Fn(StopPlace) + Send + Sync>,
}

/// The run controls as the app wants them, and how often the user moved
/// them: one dropped off the screen is drawn again though its place on
/// the screen stayed the same.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct ControlsSlot {
    wanted: Option<RunControls>,
    moves: u32,
}

/// What a tap decides, before anything fires.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TapDecision {
    /// Nothing (busy button, press-to-stop off).
    Ignore,
    /// Stop the run.
    Stop,
    /// Fire the button's macro.
    Fire,
}

/// Classify a tap on the button named `name` against the run session:
/// the shared press policy, with busy by name key (I6).
fn classify_tap(
    running: &Option<EntityName<kind::Macro>>,
    name: &str,
    press_stops: bool,
) -> TapDecision {
    let busy = running
        .as_ref()
        .is_some_and(|n| *n.key() == NameKey::of(name));
    match overlay_press_kind(true, press_stops, running.is_some(), busy) {
        crate::host_press::OverlayPressKind::Stop => TapDecision::Stop,
        crate::host_press::OverlayPressKind::Fire => TapDecision::Fire,
        crate::host_press::OverlayPressKind::IgnoreBusy
        | crate::host_press::OverlayPressKind::Disabled => TapDecision::Ignore,
    }
}

struct OmitGate {
    want: bool,
    seq: u64,
    applied: u64,
}

struct OmitState {
    gate: Mutex<OmitGate>,
    wake: Condvar,
}

impl OmitState {
    fn new() -> Self {
        Self {
            gate: Mutex::new(OmitGate {
                want: false,
                seq: 0,
                applied: 0,
            }),
            wake: Condvar::new(),
        }
    }
}

/// Owns the Android window thread. Drop removes every button.
pub struct AndroidButtonHost {
    specs: Arc<Mutex<Vec<AndroidButtonSpec>>>,
    relocate: Arc<AtomicBool>,
    /// When false, hide buttons while Sqyre is the foreground app.
    show_over_sqyre: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
    omit: Arc<OmitState>,
    windows: Arc<OverlayWindows>,
    controls: Arc<Mutex<ControlsSlot>>,
}

#[derive(PartialEq)]
struct Applied {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    touch: OverlayTouch,
    /// Sweep step while busy; `None` when the face is idle.
    phase_step: Option<u8>,
}

impl AndroidButtonHost {
    /// Start the host thread with handlers installed. `None` when the
    /// thread cannot spawn (handlers are cleared again).
    pub fn start(services: AndroidHostServices) -> Option<Self> {
        let specs = Arc::new(Mutex::new(Vec::new()));
        let relocate = Arc::new(AtomicBool::new(false));
        let show_over_sqyre = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let omit = Arc::new(OmitState::new());
        let controls = Arc::new(Mutex::new(ControlsSlot::default()));
        install_input_handlers(&specs, &controls, &services);
        let controls_t = Arc::clone(&controls);
        let stop_t = Arc::clone(&stop);
        let specs_t = Arc::clone(&specs);
        let relocate_t = Arc::clone(&relocate);
        let show_over_t = Arc::clone(&show_over_sqyre);
        let omit_t = Arc::clone(&omit);
        let windows_err = Arc::clone(&services.windows);
        let windows_host = Arc::clone(&services.windows);
        let join = match thread::Builder::new()
            .name("sqyre-android-overlay".into())
            .spawn(move || {
                host_loop(
                    specs_t,
                    controls_t,
                    relocate_t,
                    show_over_t,
                    services,
                    omit_t,
                    stop_t,
                );
            }) {
            Ok(join) => join,
            Err(e) => {
                note(
                    LogType::OverlayButtons.failed(),
                    &format!("overlay-android: host failed to start: {e}"),
                );
                windows_err.clear_input_handlers();
                return None;
            }
        };
        Some(Self {
            specs,
            relocate,
            show_over_sqyre,
            stop,
            join: Mutex::new(Some(join)),
            omit,
            windows: windows_host,
            controls,
        })
    }

    pub fn set_buttons(&self, buttons: Vec<AndroidButtonSpec>) {
        *self.specs.lock() = buttons;
    }

    /// The run controls to show during a run; `None` for none.
    pub fn set_run_controls(&self, wanted: Option<RunControls>) {
        self.controls.lock().wanted = wanted;
    }

    pub fn set_relocate(&self, enabled: bool) {
        self.relocate.store(enabled, Ordering::Relaxed);
    }

    /// Keep buttons visible while Sqyre is the foreground app.
    pub fn set_show_over_sqyre(&self, enabled: bool) {
        self.show_over_sqyre.store(enabled, Ordering::Relaxed);
    }

    /// This host's capture-omit hook (hide `true` / show `false` with
    /// ack-and-fresh-frame semantics), for the façade's SpanCounter.
    pub fn omit_hook(&self) -> OmitHook {
        let omit = Arc::clone(&self.omit);
        let windows = Arc::clone(&self.windows);
        Arc::new(move |want| request_capture_omit(&omit, &windows, want))
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        {
            let mut gate = self.omit.gate.lock();
            gate.want = false;
            gate.seq = gate.seq.wrapping_add(1);
            gate.applied = gate.seq;
            self.omit.wake.notify_all();
        }
        if let Some(join) = self.join.lock().take() {
            let _ = join.join();
        }
        self.windows.clear_input_handlers();
    }
}

impl Drop for AndroidButtonHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn install_input_handlers(
    specs: &Arc<Mutex<Vec<AndroidButtonSpec>>>,
    controls: &Arc<Mutex<ControlsSlot>>,
    services: &AndroidHostServices,
) {
    let specs_click = Arc::clone(specs);
    let running_click = Arc::clone(&services.running);
    let press_stops = Arc::clone(&services.press_stops);
    let stop_raiser = Arc::clone(&services.stop_raiser);
    let on_tap_run = Arc::clone(&services.on_tap_run);
    let on_continue = Arc::clone(&services.on_continue);
    let click = Arc::new(move |id: &str| {
        if let Some(control) = RunControl::from_id(id) {
            note(
                LogType::OverlayButtons,
                &format!("overlay-android: run control pressed: {}", control.label()),
            );
            match control {
                RunControl::Stop => stop_raiser(),
                RunControl::Continue => on_continue(),
            }
            return;
        }
        let name = {
            let specs = specs_click.lock();
            specs
                .iter()
                .find(|b| b.id == id)
                .map(|b| b.macro_name.clone())
        };
        let Some(name) = name.filter(|n| !n.trim().is_empty()) else {
            return;
        };
        let running = running_click.lock().clone();
        match classify_tap(&running, &name, press_stops.load(Ordering::Relaxed)) {
            TapDecision::Stop => {
                note(
                    LogType::OverlayButtons,
                    &format!("overlay-android: press-stop id={id} name={name}"),
                );
                stop_raiser();
            }
            TapDecision::Ignore => {
                note(
                    LogType::OverlayButtons,
                    &format!("overlay-android: press-busy-ignore name={name}"),
                );
            }
            TapDecision::Fire => {
                note(
                    LogType::OverlayButtons,
                    &format!("overlay-android: click id={id} macro={name}"),
                );
                event_log(
                    LogType::OverlayButtons,
                    "SQYRE_OVERLAY",
                    &[("click", "press"), ("id", id), ("name", name.as_str())],
                );
                on_tap_run(&name);
            }
        }
    });

    let specs_move = Arc::clone(specs);
    let on_move = Arc::clone(&services.on_move);
    let controls_move = Arc::clone(controls);
    let windows_move = Arc::clone(&services.windows);
    let on_stop_moved = Arc::clone(&services.on_stop_moved);
    let moved = Arc::new(move |id: &str, x: i32, y: i32| {
        if let Some(control) = RunControl::from_id(id) {
            let Some(was) = controls_move.lock().wanted else {
                return;
            };
            let place = was.dropped(control, (x, y), windows_move.display_size());
            // The app first: a frame in between puts the saved place back.
            on_stop_moved(place);
            let mut slot = controls_move.lock();
            slot.moves = slot.moves.wrapping_add(1);
            if let Some(wanted) = &mut slot.wanted {
                wanted.place = place;
            }
            return;
        }
        {
            let mut specs = specs_move.lock();
            if let Some(btn) = specs.iter_mut().find(|b| b.id == id) {
                btn.face.x = x;
                btn.face.y = y;
            }
        }
        on_move(id, x, y);
        note(
            LogType::OverlayMoving,
            &format!("overlay-android: move id={id} x={x} y={y}"),
        );
    });

    let on_context = Arc::clone(&services.on_context);
    let windows_ctx = Arc::clone(&services.windows);
    let context = Arc::new(move |id: &str, action: &str| {
        match action {
            "open_settings" | "disable" => {}
            other => {
                note(
                    LogType::OverlayButtons,
                    &format!("overlay-android: unknown context action={other} id={id}"),
                );
                return;
            }
        }
        note(
            LogType::OverlayButtons,
            &format!("overlay-android: context id={id} action={action}"),
        );
        on_context(id, action);
        // Bring the shell forward so the app can drain (the activity
        // pauses when another app is in front).
        if let Err(e) = windows_ctx.show_shell() {
            note(
                LogType::OverlayButtons.failed(),
                &format!("overlay-android: show_shell failed: {e}"),
            );
        }
    });

    services.windows.set_input_handlers(click, moved, context);
}

fn host_loop(
    specs: Arc<Mutex<Vec<AndroidButtonSpec>>>,
    controls: Arc<Mutex<ControlsSlot>>,
    relocate: Arc<AtomicBool>,
    show_over_sqyre: Arc<AtomicBool>,
    services: AndroidHostServices,
    omit: Arc<OmitState>,
    stop: Arc<AtomicBool>,
) {
    note(
        LogType::OverlayButtons,
        "overlay: using android accessibility button host",
    );
    let mut applied: HashMap<String, Applied> = HashMap::new();
    let mut phases: HashMap<String, f32> = HashMap::new();
    let mut logged_off = false;
    let mut last_tick = Instant::now();
    let mut controls_up = HashMap::new();
    while !stop.load(Ordering::Relaxed) {
        // The windows went with the service: all are drawn anew once it is on.
        if !services.windows.service_on() {
            applied.clear();
            phases.clear();
            controls_up.clear();
        }
        // Not hidden from a run's looks as the buttons can be: that is for
        // the whole run, and the run would have no way to be stopped.
        reconcile_controls(&controls, &services, &mut controls_up, &mut logged_off);
        if sync_capture_omit(&omit, &services.windows, &mut applied, &mut phases) {
            park(&omit, &stop, IDLE_TICK);
            continue;
        }
        let dt = last_tick.elapsed().as_secs_f32().clamp(0.016, 0.5);
        last_tick = Instant::now();
        let any_busy = reconcile(
            &specs,
            relocate.load(Ordering::Relaxed),
            show_over_sqyre.load(Ordering::Relaxed),
            services.press_stops.load(Ordering::Relaxed),
            &services,
            &mut applied,
            &mut phases,
            &mut logged_off,
            dt,
        );
        let slice = if any_busy { BUSY_TICK } else { IDLE_TICK };
        park(&omit, &stop, slice);
    }
    applied.clear();
    if let Err(e) = services.windows.clear() {
        note(
            LogType::OverlayButtons.failed(),
            &format!("overlay-android: clear on stop: {e}"),
        );
    }
    note(
        LogType::OverlayButtons,
        "overlay: android button host stopped",
    );
}

fn request_capture_omit(omit: &OmitState, windows: &OverlayWindows, want: bool) {
    let seq = {
        let mut gate = omit.gate.lock();
        gate.want = want;
        gate.seq = gate.seq.wrapping_add(1);
        omit.wake.notify_all();
        gate.seq
    };
    let deadline = Instant::now() + OMIT_ACK_WAIT;
    let mut gate = omit.gate.lock();
    while gate.applied != seq {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        omit.wake.wait_for(&mut gate, deadline - now);
    }
    drop(gate);
    if want && windows.projection_running() {
        // Ask the projection for a frame taken after the buttons were cleared.
        let _ = windows.fresh_frame(OMIT_ACK_WAIT);
    }
}

/// Apply a pending omit or restore. `true` means buttons stay cleared.
fn sync_capture_omit(
    omit: &OmitState,
    windows: &OverlayWindows,
    applied: &mut HashMap<String, Applied>,
    phases: &mut HashMap<String, f32>,
) -> bool {
    let gate = omit.gate.lock();
    let want = gate.want;
    if gate.applied == gate.seq {
        return want;
    }
    let seq = gate.seq;
    drop(gate);
    if want {
        for (id, _) in applied.drain() {
            remove_window(windows, &id);
        }
        phases.clear();
    }
    let mut gate = omit.gate.lock();
    if gate.seq == seq {
        gate.applied = seq;
        omit.wake.notify_all();
    }
    gate.want
}

fn park(omit: &OmitState, stop: &AtomicBool, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    let mut gate = omit.gate.lock();
    let seq = gate.seq;
    while !stop.load(Ordering::Relaxed) && gate.seq == seq {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        omit.wake.wait_for(&mut gate, deadline - now);
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "reconcile owns the gate inputs, paint caches, and busy-sweep clock together"
)]
fn reconcile(
    specs: &Mutex<Vec<AndroidButtonSpec>>,
    relocate: bool,
    show_over_sqyre: bool,
    press_stops: bool,
    services: &AndroidHostServices,
    applied: &mut HashMap<String, Applied>,
    phases: &mut HashMap<String, f32>,
    logged_off: &mut bool,
    dt: f32,
) -> bool {
    let specs = specs.lock().clone();
    let running = services.running.lock().clone();
    let focus = services.focuser.active().ok().flatten();
    let found = services.found_map.lock().clone();
    let show = shown_buttons(&specs, focus.as_ref(), relocate, show_over_sqyre, &found);
    let (screen_w, screen_h) = services.windows.display_size();
    let mut live = Vec::new();
    let mut any_busy = false;
    for spec in show {
        live.push(spec.id.clone());
        let busy = running
            .as_ref()
            .is_some_and(|n| *n.key() == NameKey::of(&spec.macro_name));
        if busy {
            any_busy = true;
        }
        let phase = if busy {
            let p = phases.entry(spec.id.clone()).or_insert(0.0);
            *p = (*p + SWEEP_PER_SEC * dt) % 1.0;
            *p
        } else {
            phases.remove(&spec.id);
            0.0
        };
        let (x, y) = clamp_origin(
            spec.face.x,
            spec.face.y,
            spec.face.w,
            spec.face.h,
            screen_w,
            screen_h,
        );
        let touch = if relocate {
            OverlayTouch::Relocate
        } else if (!busy || press_stops) && !spec.macro_name.trim().is_empty() {
            OverlayTouch::Press
        } else {
            OverlayTouch::Ignore
        };
        let stamp = Applied {
            x,
            y,
            w: spec.face.w,
            h: spec.face.h,
            touch,
            phase_step: busy.then_some((phase * 32.0) as u8),
        };
        if applied.get(&spec.id) == Some(&stamp) {
            continue;
        }
        let rgba = raster::rasterize_argb(&ButtonPaint::from_face(&spec.face, false, busy, phase));
        let drawn = services.windows.upsert(
            &spec.id,
            x,
            y,
            spec.face.w as i32,
            spec.face.h as i32,
            &rgba,
            touch,
            spec.macro_name.trim(),
        );
        if is_up(drawn, &spec.id, logged_off) {
            applied.insert(spec.id.clone(), stamp);
        }
    }
    let stale: Vec<String> = applied
        .keys()
        .filter(|id| !live.iter().any(|live_id| live_id == *id))
        .cloned()
        .collect();
    for id in stale {
        applied.remove(&id);
        phases.remove(&id);
        remove_window(&services.windows, &id);
    }
    any_busy
}

/// Show the run controls the run in flight calls for, and no others.
fn reconcile_controls(
    controls: &Mutex<ControlsSlot>,
    services: &AndroidHostServices,
    up: &mut HashMap<RunControl, (crate::ButtonFace, u32)>,
    logged_off: &mut bool,
) {
    let slot = *controls.lock();
    let shown = slot.wanted.map_or_else(Vec::new, |wanted| {
        wanted.shown((services.run_state)(), services.windows.display_size())
    });
    up.retain(|control, _| {
        let stays = shown.iter().any(|(shown, _)| shown == control);
        if !stays {
            remove_window(&services.windows, control.id());
        }
        stays
    });
    for (control, face) in shown {
        let stamp = (face, slot.moves);
        if up.get(&control) == Some(&stamp) {
            continue;
        }
        let rgba = raster::rasterize_argb(&ButtonPaint::from_face(&face, false, false, 0.0));
        let drawn = services.windows.upsert(
            control.id(),
            face.x,
            face.y,
            face.w as i32,
            face.h as i32,
            &rgba,
            OverlayTouch::RunControl,
            control.label(),
        );
        if is_up(drawn, control.id(), logged_off) {
            up.insert(control, stamp);
        }
    }
}

/// Whether window `id` was drawn. Why not is logged, the accessibility
/// service being off only once.
fn is_up(drawn: Result<(), OverlayWindowError>, id: &str, logged_off: &mut bool) -> bool {
    match drawn {
        Ok(()) => {
            *logged_off = false;
            return true;
        }
        Err(OverlayWindowError::AccessibilityOff) => {
            if !*logged_off {
                note(
                    LogType::OverlayButtons,
                    "overlay-android: accessibility service is off; buttons hidden",
                );
                *logged_off = true;
            }
        }
        Err(e) => note(
            LogType::OverlayButtons.failed(),
            &format!("overlay-android: upsert {id} failed: {e}"),
        ),
    }
    false
}

fn remove_window(windows: &OverlayWindows, id: &str) {
    if let Err(e) = windows.remove(id) {
        note(
            LogType::OverlayButtons.failed(),
            &format!("overlay-android: remove {id} failed: {e}"),
        );
    }
}
