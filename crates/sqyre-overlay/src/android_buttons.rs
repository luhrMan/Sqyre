//! Accessibility-overlay windows for macro buttons.
//!
//! The activity stops drawing while another app is in front, so this thread
//! shows and hides windows itself from the focus report and the image-gate map.
//! A tap starts the macro through [`sqyre_android::request_overlay_run`] instead
//! of waiting for the next egui frame. While a macro is running and press-to-stop
//! is on, the same tap calls [`sqyre_android::request_stop`].

use crate::button_visibility::{clamp_origin, shown_buttons, AndroidButtonSpec};
use crate::raster::{self, ButtonPaint};
use crate::OverlayButtonMove;
use parking_lot::Mutex;
use sqyre_android::{
    bridge, clear_overlay_input_handlers, frames, overlay_input, request_overlay_run, request_stop,
    AndroidError, Projection,
};
use sqyre_capture::get_active_window;
use sqyre_ports::note;
use sqyre_ui::theme::brand_s::SWEEP_PER_SEC;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

const IDLE_TICK: Duration = Duration::from_millis(100);
const BUSY_TICK: Duration = Duration::from_millis(50);
const OMIT_ACK_WAIT: Duration = Duration::from_millis(500);

/// Image-gate found map shared with the capture worker.
type VisibilityMap = Arc<Mutex<HashMap<String, bool>>>;
/// Host-swappable handle so `set_visibility_map` can replace the inner map.
type SwappableVisibility = Arc<Mutex<VisibilityMap>>;

struct OmitGate {
    want: bool,
    seq: u64,
    applied: u64,
}

static OMIT: Mutex<OmitGate> = Mutex::new(OmitGate {
    want: false,
    seq: 0,
    applied: 0,
});
static OMIT_WAKE: parking_lot::Condvar = parking_lot::Condvar::new();

#[derive(PartialEq)]
struct Applied {
    x: i32,
    y: i32,
    w: u32,
    h: u32,
    clickable: bool,
    relocate: bool,
    /// Sweep step while busy; `None` when the face is idle.
    phase_step: Option<u8>,
}

/// Owns the window thread. Drop removes every button.
pub struct AndroidButtonHost {
    specs: Arc<Mutex<Vec<AndroidButtonSpec>>>,
    relocate: Arc<AtomicBool>,
    /// When false, hide buttons while Sqyre is the foreground app.
    show_over_sqyre: Arc<AtomicBool>,
    visibility: SwappableVisibility,
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
}

impl Drop for AndroidButtonHost {
    fn drop(&mut self) {
        self.shutdown();
    }
}

impl AndroidButtonHost {
    pub fn start(
        pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
        pending_context: Arc<Mutex<Vec<crate::OverlayButtonContextAction>>>,
        running_macro: Arc<Mutex<Option<String>>>,
        visibility: VisibilityMap,
        press_stops: Arc<AtomicBool>,
    ) -> Option<Self> {
        let specs = Arc::new(Mutex::new(Vec::new()));
        let relocate = Arc::new(AtomicBool::new(false));
        let show_over_sqyre = Arc::new(AtomicBool::new(false));
        let visibility: SwappableVisibility = Arc::new(Mutex::new(visibility));
        let stop = Arc::new(AtomicBool::new(false));
        install_input_handlers(
            Arc::clone(&specs),
            Arc::clone(&running_macro),
            pending_moves,
            pending_context,
            Arc::clone(&press_stops),
        );
        let stop_t = Arc::clone(&stop);
        let specs_t = Arc::clone(&specs);
        let relocate_t = Arc::clone(&relocate);
        let show_over_t = Arc::clone(&show_over_sqyre);
        let visibility_t = Arc::clone(&visibility);
        let press_stops_t = Arc::clone(&press_stops);
        let join = match thread::Builder::new()
            .name("sqyre-android-overlay".into())
            .spawn(move || {
                host_loop(
                    specs_t,
                    relocate_t,
                    show_over_t,
                    running_macro,
                    visibility_t,
                    press_stops_t,
                    stop_t,
                );
            }) {
            Ok(join) => join,
            Err(e) => {
                note(&format!("overlay: android host failed to start: {e}"));
                clear_overlay_input_handlers();
                return None;
            }
        };
        sqyre_capture::set_overlay_omit_hook(Some(Arc::new(request_capture_omit)));
        Some(Self {
            specs,
            relocate,
            show_over_sqyre,
            visibility,
            stop,
            join: Mutex::new(Some(join)),
        })
    }

    pub fn set_buttons(&self, buttons: Vec<AndroidButtonSpec>) {
        *self.specs.lock() = buttons;
    }

    pub fn set_visibility_map(&self, map: VisibilityMap) {
        *self.visibility.lock() = map;
    }

    pub fn set_relocate(&self, enabled: bool) {
        self.relocate.store(enabled, Ordering::Relaxed);
    }

    /// Keep buttons visible while Sqyre is the foreground app.
    pub fn set_show_over_sqyre(&self, enabled: bool) {
        self.show_over_sqyre.store(enabled, Ordering::Relaxed);
    }

    pub fn shutdown(&self) {
        self.stop.store(true, Ordering::Relaxed);
        {
            let mut gate = OMIT.lock();
            gate.want = false;
            gate.seq = gate.seq.wrapping_add(1);
            gate.applied = gate.seq;
            OMIT_WAKE.notify_all();
        }
        sqyre_capture::set_overlay_omit_hook(None);
        if let Some(join) = self.join.lock().take() {
            let _ = join.join();
        }
        clear_overlay_input_handlers();
    }
}

fn install_input_handlers(
    specs: Arc<Mutex<Vec<AndroidButtonSpec>>>,
    running_macro: Arc<Mutex<Option<String>>>,
    pending_moves: Arc<Mutex<Vec<OverlayButtonMove>>>,
    pending_context: Arc<Mutex<Vec<crate::OverlayButtonContextAction>>>,
    press_stops: Arc<AtomicBool>,
) {
    let specs_click = Arc::clone(&specs);
    let running_click = Arc::clone(&running_macro);
    overlay_input::set_overlay_click_handler(Arc::new(move |id| {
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
        if running.as_deref().is_some_and(|n| !n.trim().is_empty())
            && press_stops.load(Ordering::Relaxed)
        {
            note(&format!("overlay-android: press-stop id={id} name={name}"));
            request_stop();
            return;
        }
        let busy = running
            .as_deref()
            .is_some_and(|n| n.eq_ignore_ascii_case(&name));
        if busy {
            note(&format!("overlay-android: press-busy-ignore name={name}"));
            return;
        }
        note(&format!("overlay-android: click id={id} macro={name}"));
        sqyre_ports::event_log(
            "SQYRE_OVERLAY",
            &[("click", "press"), ("id", id), ("name", name.as_str())],
        );
        request_overlay_run(&name);
    }));
    overlay_input::set_overlay_move_handler(Arc::new(move |id, x, y| {
        let mut specs = specs.lock();
        if let Some(btn) = specs.iter_mut().find(|b| b.id == id) {
            btn.face.x = x;
            btn.face.y = y;
        }
        drop(specs);
        pending_moves.lock().push(OverlayButtonMove {
            id: id.to_string(),
            x,
            y,
        });
        note(&format!("overlay-android: move id={id} x={x} y={y}"));
    }));
    overlay_input::set_overlay_context_handler(Arc::new(move |id, action| {
        let row = match action {
            "open_settings" => crate::CTX_OPEN_SETTINGS,
            "disable" => crate::CTX_DISABLE,
            other => {
                note(&format!(
                    "overlay-android: unknown context action={other} id={id}"
                ));
                return;
            }
        };
        let Some(ctx_action) = crate::action_from_context_pick(id, row) else {
            return;
        };
        note(&format!("overlay-android: context id={id} action={action}"));
        pending_context.lock().push(ctx_action);
        // Bring the shell forward so App::logic can drain (activity pauses when
        // another app is in front).
        if let Err(e) = bridge::show_shell() {
            note(&format!("overlay-android: show_shell failed: {e}"));
        }
    }));
}

fn host_loop(
    specs: Arc<Mutex<Vec<AndroidButtonSpec>>>,
    relocate: Arc<AtomicBool>,
    show_over_sqyre: Arc<AtomicBool>,
    running_macro: Arc<Mutex<Option<String>>>,
    visibility: SwappableVisibility,
    press_stops: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
) {
    note("overlay: using android accessibility button host");
    let mut applied: HashMap<String, Applied> = HashMap::new();
    let mut phases: HashMap<String, f32> = HashMap::new();
    let mut logged_off = false;
    let mut last_tick = Instant::now();
    while !stop.load(Ordering::Relaxed) {
        if sync_capture_omit(&mut applied, &mut phases) {
            park(&stop, IDLE_TICK);
            continue;
        }
        let dt = last_tick.elapsed().as_secs_f32().clamp(0.016, 0.5);
        last_tick = Instant::now();
        let any_busy = reconcile(
            &specs,
            relocate.load(Ordering::Relaxed),
            show_over_sqyre.load(Ordering::Relaxed),
            press_stops.load(Ordering::Relaxed),
            &running_macro,
            &visibility,
            &mut applied,
            &mut phases,
            &mut logged_off,
            dt,
        );
        let slice = if any_busy { BUSY_TICK } else { IDLE_TICK };
        park(&stop, slice);
    }
    applied.clear();
    if let Err(e) = bridge::clear_overlays() {
        note(&format!("overlay-android: clear on stop: {e}"));
    }
    note("overlay: android button host stopped");
}

fn request_capture_omit(omit: bool) {
    let seq = {
        let mut gate = OMIT.lock();
        gate.want = omit;
        gate.seq = gate.seq.wrapping_add(1);
        OMIT_WAKE.notify_all();
        gate.seq
    };
    let deadline = Instant::now() + OMIT_ACK_WAIT;
    let mut gate = OMIT.lock();
    while gate.applied != seq {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        OMIT_WAKE.wait_for(&mut gate, deadline - now);
    }
    drop(gate);
    if omit && frames().projection() == Projection::Running {
        // `fresh` asks the projection to copy a frame taken after the buttons were cleared.
        let _ = frames().fresh(OMIT_ACK_WAIT);
    }
}

/// Apply a pending omit or restore. `true` means buttons must stay cleared.
fn sync_capture_omit(
    applied: &mut HashMap<String, Applied>,
    phases: &mut HashMap<String, f32>,
) -> bool {
    let gate = OMIT.lock();
    let want = gate.want;
    if gate.applied == gate.seq {
        return want;
    }
    let seq = gate.seq;
    drop(gate);
    if want {
        if let Err(e) = bridge::clear_overlays() {
            note(&format!("overlay-android: capture omit clear: {e}"));
        }
        applied.clear();
        phases.clear();
    }
    let mut gate = OMIT.lock();
    if gate.seq == seq {
        gate.applied = seq;
        OMIT_WAKE.notify_all();
    }
    gate.want
}

fn park(stop: &AtomicBool, timeout: Duration) {
    let deadline = Instant::now() + timeout;
    let mut gate = OMIT.lock();
    let seq = gate.seq;
    while !stop.load(Ordering::Relaxed) && gate.seq == seq {
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        OMIT_WAKE.wait_for(&mut gate, deadline - now);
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
    running_macro: &Mutex<Option<String>>,
    visibility: &Mutex<VisibilityMap>,
    applied: &mut HashMap<String, Applied>,
    phases: &mut HashMap<String, f32>,
    logged_off: &mut bool,
    dt: f32,
) -> bool {
    let specs = specs.lock().clone();
    let running = running_macro.lock().clone();
    let focus = get_active_window().ok().flatten();
    let map = visibility.lock().clone();
    let found = map.lock().clone();
    let show = shown_buttons(&specs, focus.as_ref(), relocate, show_over_sqyre, &found);
    let (screen_w, screen_h) = bridge::display_size().unwrap_or((0, 0));
    let mut live = Vec::new();
    let mut any_busy = false;
    for spec in show {
        live.push(spec.id.clone());
        let busy = running
            .as_deref()
            .is_some_and(|n| spec.macro_name.eq_ignore_ascii_case(n));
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
        let clickable = (!busy || press_stops) && !relocate && !spec.macro_name.trim().is_empty();
        let stamp = Applied {
            x,
            y,
            w: spec.face.w,
            h: spec.face.h,
            clickable,
            relocate,
            phase_step: busy.then_some((phase * 32.0) as u8),
        };
        if applied.get(&spec.id) == Some(&stamp) {
            continue;
        }
        let rgba = raster::rasterize_argb(&ButtonPaint::from_face(&spec.face, false, busy, phase));
        match bridge::upsert_overlay(
            &spec.id,
            x,
            y,
            spec.face.w as i32,
            spec.face.h as i32,
            &rgba,
            clickable,
            relocate,
            spec.macro_name.trim(),
        ) {
            Ok(()) => {
                applied.insert(spec.id.clone(), stamp);
                *logged_off = false;
            }
            Err(AndroidError::AccessibilityOff) => {
                if !*logged_off {
                    note("overlay-android: accessibility service is off; buttons hidden");
                    *logged_off = true;
                }
            }
            Err(e) => note(&format!("overlay-android: upsert {} failed: {e}", spec.id)),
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
        if let Err(e) = bridge::remove_overlay(&id) {
            note(&format!("overlay-android: remove {id} failed: {e}"));
        }
    }
    any_busy
}
