//! Floating overlay buttons: the façade over the native button hosts.
//!
//! The app builds this once from ports values (Decision 7) and drives it
//! with an app-resolved snapshot: enabled buttons with their desktop
//! positions already worked out, the hub's rested satellites, and the
//! overlay settings. Nothing here reads a list selection: the running
//! mark (busy, press-to-stop, the gate's pause) follows the run session's
//! own slot, an `Arc<Mutex<Option<EntityName>>>` the app updates on
//! launch and finish.
//!
//! Clicks, moves, and context picks drain as typed values for the app's
//! next frame; host threads never wait on the app.

use crate::focus_gate::button_is_focus_gated;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::focus_gate::{
    apply_active_focus, apply_no_focus, focus_for_overlay_button, keep_focus_gated_button,
    suppress_over_sqyre, window_is_our_process, window_is_transient_shell_focus, FocusSlot,
};
use crate::gate_poll::{GatePoller, GateTarget, GateWatch};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::host_common::OverlayButtonSpec;
use crate::host_common::{HostQueues, OmitHook, OverlayButtonMove, StopFn, WakeFn};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use crate::host_handle::{HostHandle, HostStartError};
use parking_lot::Mutex;
use sqyre_domain::LogType;
use sqyre_domain::{
    kind, Bounded, EntityName, ItemRef, OverlayButton, Percent, Rgb, PROGRAM_DELIMITER,
};
use sqyre_persist::settings::OverlaySettings;
use sqyre_ports::diag::note;
#[cfg(target_os = "linux")]
use sqyre_ports::CaptureSession;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::MonitorLayout;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::WindowInfo;
use sqyre_ports::{
    DesktopRect, RunCatalog, ScreenCapturer, SpanCounter, TemplateSearch, WindowBinding,
    WindowFocuser,
};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::Arc;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::thread::{self, JoinHandle};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use std::time::{Duration, Instant};

use crate::hub_layout::HubAction;
#[cfg(target_os = "android")]
use crate::run_controls::{RunControls, RunState, StopPlace};

#[cfg(any(target_os = "linux", target_os = "windows"))]
const FOCUS_POLL: Duration = Duration::from_millis(500);
#[cfg(any(target_os = "linux", target_os = "windows"))]
const FOCUS_ERR_LOG_EVERY: Duration = Duration::from_secs(5);

use sqyre_theme::{Color, Parts, BRAND_CREAM};

/// What the native button host starts from: the capture session its
/// cursor reads go through (Linux only; the Win32 host polls no cursor
/// through it) and the monitor layout its popup placement picks from.
#[cfg(any(target_os = "linux", target_os = "windows"))]
#[derive(Clone)]
pub struct HostServices {
    /// Capture session the hosts' cursor reads go through.
    #[cfg(target_os = "linux")]
    pub session: Arc<dyn CaptureSession>,
    /// Monitor layout the hosts' popup placement picks from.
    pub monitors: Arc<dyn MonitorLayout>,
}

/// The ports values the façade is built from. All are values the app
/// already holds for its own services; the façade installs nothing into
/// any global (I9).
pub struct OverlayServices {
    /// The native button host's values, when there is a desktop to host
    /// on. `None` (a headless test) starts no host and no focus poller:
    /// syncs still derive their specs and clicks still drain, but no
    /// window opens anywhere.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub host: Option<HostServices>,
    /// Mouse buttons down, written by the app's OS hook. The hosts read it
    /// for presses their own windows never see.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub pointer: sqyre_bridges::PointerButtons,
    /// Window list/active reads for the focus poller.
    pub focuser: Arc<dyn WindowFocuser>,
    /// The run session's mark: `Some` while a macro runs. Shared with the
    /// app, which writes it on launch/finish; the façade only reads it.
    pub running: crate::RunningMark,
    /// Raises the run's stop on a press-to-stop release.
    pub stop_raiser: StopFn,
    /// Runs another app frame when the hosts queue work.
    pub wake: WakeFn,
    /// Android host wiring (Android only): the windows surface and
    /// tap/move/context closures over the app's shell events.
    #[cfg(target_os = "android")]
    pub android: Option<AndroidServices>,
    /// The visibility gate's ports, when capture/search are available.
    /// Without them gated buttons simply stay hidden (the found-map's
    /// default), never shown stale.
    pub gate: Option<GateServices>,
}

/// Android wiring for [`MacroOverlay`]'s Android host: windows plus
/// the tap/move/context closures (the app wires them to its real
/// shell-event methods; nothing here is a placeholder slot).
#[cfg(target_os = "android")]
pub struct AndroidServices {
    /// Overlay window calls (adapters over the kept bridge).
    pub windows: Arc<crate::overlay_windows::OverlayWindows>,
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

/// The ports the visibility gate poller searches through.
pub struct GateServices {
    /// Captures each look's search rectangle.
    pub capturer: Arc<dyn ScreenCapturer>,
    /// The one template search (I8).
    pub search: Arc<dyn TemplateSearch>,
    /// Catalog snapshot variant files and masks come from; replaced
    /// through [`MacroOverlay::set_gate_catalog`] on commit.
    pub catalog: Arc<dyn RunCatalog>,
}

/// One enabled button as the app resolved it for a sync: stored values,
/// the desktop position in physical pixels, and the program's window
/// binding (empty path falls back to the program name, as today).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedButton {
    /// Program the button belongs to (`General` buttons ignore focus).
    pub program: EntityName<kind::Program>,
    /// Macro the button fires (also the stored button's name).
    pub name: EntityName<kind::Macro>,
    /// Stored button values (size, colours, gate).
    pub button: OverlayButton,
    /// Resolved desktop position, physical pixels.
    pub x: i32,
    /// Resolved desktop position, physical pixels.
    pub y: i32,
    /// The program's recorded window binding, when it has one.
    pub binding: Option<WindowBinding>,
    /// Resolved gate search rectangle for a `show_when_found` button
    /// (the whole desktop when its search area is unset); `None` when
    /// the button has no gate or the area cannot be resolved — a gated
    /// button without a rectangle is never looked at and stays hidden.
    pub gate_rect: Option<DesktopRect>,
}

/// What one `sync` shows. Rebuilt by the app on commit/settings change;
/// the façade re-derives specs (and focus gating) from it each sync.
#[derive(Debug, Clone, PartialEq)]
pub struct OverlaySnapshot {
    /// Enabled buttons in resolved form (the shown program's, while editing).
    pub buttons: Vec<ResolvedButton>,
    /// The Data Editor's live preview button, shown ungated.
    pub preview: Option<Box<ResolvedButton>>,
    /// Hub face + rested satellites ([`crate::hub_overlay_buttons`]).
    pub hub: Vec<crate::hub_layout::HubButton>,
    /// Overlay settings. `press_stops_run` and `buttons_over_sqyre`
    /// apply from here per sync; `buttons_in_detection` is pushed by
    /// the app on [`MacroOverlay::detection`] at settings settle.
    pub settings: OverlaySettings,
    /// What buttons with no colour of their own, and the hub, are drawn in.
    pub colors: Parts,
    /// Drag-to-relocate mode (Overlay Buttons tab active).
    pub relocate: bool,
    /// Physical pixels to a point of the specs' faces and tips, a phone's
    /// [`MacroOverlay::density`] included.
    pub ui_scale: f32,
}

impl OverlaySnapshot {
    /// Nothing shown (recording's screen-click capture, no buttons yet).
    pub fn empty(settings: OverlaySettings, colors: Parts, ui_scale: f32) -> Self {
        Self {
            buttons: Vec::new(),
            preview: None,
            hub: Vec::new(),
            settings,
            colors,
            relocate: false,
            ui_scale,
        }
    }

    /// Whether what shows depends on the window in front: a program's
    /// button does, and so does every button that hides over Sqyre and one
    /// being placed. The hub does not.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn needs_focus(&self) -> bool {
        self.relocate
            || self.buttons.iter().any(|b| {
                !self.settings.buttons_over_sqyre || button_is_focus_gated(b.program.as_str())
            })
    }
}

/// One drained button click: a macro to launch, or a hub action.
/// Macro identity is by `NameKey` (I6): `Macro(a) == Macro(b)` says the
/// names key alike, whatever their spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayClick {
    /// Fire this macro through the one launch path.
    Macro(EntityName<kind::Macro>),
    /// Toggle the hub fan.
    HubFace,
    /// Collapse the fan (outside press).
    HubDismiss,
    /// A radial satellite fired.
    Satellite(HubAction),
}

impl OverlayClick {
    fn from_token(token: &str) -> Self {
        if token == crate::HUB_FACE_ID {
            Self::HubFace
        } else if token == crate::HUB_DISMISS_TOKEN {
            Self::HubDismiss
        } else if let Some(action) = HubAction::from_token(token) {
            Self::Satellite(action)
        } else {
            Self::Macro(EntityName::new(token))
        }
    }
}

/// The running focus poller. It ends when its sender is dropped.
#[cfg(any(target_os = "linux", target_os = "windows"))]
struct FocusPoller {
    stop: mpsc::Sender<()>,
    thread: JoinHandle<()>,
}

/// The overlay façade: owns the host thread, the focus poller, and the
/// one [`SpanCounter`] whose hide/show the hosts honour.
pub struct MacroOverlay {
    /// The native host's starting values, when a host may start at all
    /// (see [`OverlayServices::host`]).
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    host_services: Option<HostServices>,
    focuser: Arc<dyn WindowFocuser>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    wake: WakeFn,
    /// The one detection counter: first span hides, last drop shows.
    detection: Arc<SpanCounter>,
    /// The running host's omit hook, filled when the host starts (before
    /// that there is nothing on screen to hide).
    omit_slot: Arc<Mutex<Option<OmitHook>>>,
    /// Slots shared with the native host thread.
    queues: HostQueues,
    /// The one found-map: the gate poller writes it, the hosts read it
    /// through `queues.visibility` (the same `Arc` from construction).
    found_map: Arc<Mutex<HashMap<String, bool>>>,
    gate_services: Option<GateServices>,
    gate_poller: Mutex<Option<Arc<GatePoller>>>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    host: Option<HostHandle>,
    #[cfg(target_os = "android")]
    android_host: Option<crate::android::AndroidButtonHost>,
    #[cfg(target_os = "android")]
    android_services: Option<AndroidServices>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    focus_slot: Arc<Mutex<FocusSlot>>,
    /// The app asks for the focused window, buttons or none.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    follow_focus: bool,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    focus_poller: Mutex<Option<FocusPoller>>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    last_focus_err_log: Option<Instant>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    last_sync_sig: Option<(usize, bool, bool, usize, usize, bool, bool)>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    last_specs: Option<Vec<OverlayButtonSpec>>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    last_relocate: Option<bool>,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    last_keep_above: Option<bool>,
    hub_fan_dismiss: bool,
    last_hub_fan_dismiss: Option<bool>,
    hub_fan_expanded: bool,
    last_hub_fan_expanded: Option<bool>,
}

impl MacroOverlay {
    /// Build from ports values. Starts no thread: the host and the focus
    /// poller start on the first non-empty sync, as today's façade did.
    pub fn new(services: OverlayServices) -> Self {
        let omit_slot: Arc<Mutex<Option<OmitHook>>> = Arc::new(Mutex::new(None));
        let hide_slot = Arc::clone(&omit_slot);
        let show_slot = Arc::clone(&omit_slot);
        let detection = SpanCounter::new(
            move || omit_call(&hide_slot, true),
            move || omit_call(&show_slot, false),
        );
        let mut queues = HostQueues::new();
        queues.running_macro = Arc::clone(&services.running);
        queues.stop_raiser = Arc::clone(&services.stop_raiser);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            queues.pointer = services.pointer;
        }
        let found_map: Arc<Mutex<HashMap<String, bool>>> = Arc::new(Mutex::new(HashMap::new()));
        queues.visibility = Arc::clone(&found_map);
        Self {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host_services: services.host,
            focuser: services.focuser,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            wake: services.wake,
            detection,
            omit_slot,
            queues,
            found_map,
            gate_services: services.gate,
            gate_poller: Mutex::new(None),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: None,
            #[cfg(target_os = "android")]
            android_host: None,
            #[cfg(target_os = "android")]
            android_services: services.android,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            focus_slot: Arc::new(Mutex::new(FocusSlot::idle())),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            follow_focus: false,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            focus_poller: Mutex::new(None),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            last_focus_err_log: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            last_sync_sig: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            last_specs: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            last_relocate: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            last_keep_above: None,
            hub_fan_dismiss: false,
            last_hub_fan_dismiss: None,
            hub_fan_expanded: false,
            last_hub_fan_expanded: None,
        }
    }

    /// The façade's one detection counter, for the app's service sets.
    pub fn detection(&self) -> Arc<SpanCounter> {
        Arc::clone(&self.detection)
    }

    /// Physical pixels to a point of the screen, where the monitors do not
    /// tell it as their scale: on a phone. 1 on a desktop.
    pub fn density(&self) -> f32 {
        #[cfg(target_os = "android")]
        {
            let android = self.android_services.as_ref();
            android.map_or(1.0, |android| android.windows.density())
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            1.0
        }
    }

    /// Show/hide buttons from the snapshot; clicks queue for draining.
    pub fn sync(&mut self, snapshot: &OverlaySnapshot) {
        self.queues
            .press_stops
            .store(snapshot.settings.press_stops_run, Ordering::Relaxed);
        // buttons_in_detection is pushed by the app on the detection
        // counter itself (settled-settings change), not per sync.
        #[cfg(target_os = "android")]
        self.sync_android(snapshot);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.sync_desktop(snapshot);
    }

    /// Desktop sync: focus gate here, map/unmap on the native host.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn sync_desktop(&mut self, snapshot: &OverlaySnapshot) {
        let hub_enabled = snapshot.hub.iter().any(|h| h.button.enabled);
        if snapshot.preview.is_none() && snapshot.buttons.is_empty() && !hub_enabled {
            self.set_gate_watches(Vec::new());
            if !self.follow_focus {
                self.stop_focus_poller();
            }
            if let Some(host) = &self.host {
                host.set_buttons(Vec::new());
            }
            self.last_specs = Some(Vec::new());
            self.set_relocate_mode(false);
            return;
        }

        if self.follow_focus || snapshot.needs_focus() {
            self.ensure_focus_poller();
        } else {
            self.stop_focus_poller();
        }
        let (focus, last_foreign, sqyre_focused) = self.resolve_focus_views();
        let hide_over_sqyre = suppress_over_sqyre(
            snapshot.settings.buttons_over_sqyre,
            sqyre_focused,
            snapshot.relocate,
        );
        let running = self.queues.running_macro.lock().clone();
        let preview_id = snapshot.preview.as_ref().map(|b| spec_id(b));
        let ppp = snapshot.ui_scale.max(0.01);
        let mut any_gated = false;
        let mut gated_skips = 0usize;
        let mut shown = 0usize;
        let mut busy_shown = 0usize;
        let mut specs: Vec<OverlayButtonSpec> = Vec::new();

        for btn in &snapshot.buttons {
            if preview_id.as_deref() == Some(spec_id(btn).as_str()) {
                continue;
            }
            if hide_over_sqyre {
                continue;
            }
            let gated = button_is_focus_gated(btn.program.as_str());
            if gated {
                any_gated = true;
                // Overlay editor open: keep the selected program's buttons
                // hosted for relocate even when OS focus is elsewhere.
                if !snapshot.relocate {
                    let gate_active = btn.button.show_when_found.is_some();
                    let win = focus_for_overlay_button(
                        gated,
                        gate_active,
                        focus.as_ref(),
                        last_foreign.as_ref(),
                    );
                    if !keep_focus_gated_button(
                        btn.binding.as_ref(),
                        btn.program.as_str(),
                        gate_active,
                        win,
                    ) {
                        gated_skips += 1;
                        continue;
                    }
                }
            }
            let busy = button_busy(&running, &btn.name);
            if busy {
                busy_shown += 1;
            }
            let mut spec = spec_from_resolved(btn, busy, ppp, &snapshot.colors);
            if snapshot.relocate {
                spec.visibility_gated = false;
            }
            specs.push(spec);
            shown += 1;
        }

        if let Some(btn) = snapshot.preview.as_deref() {
            let busy = button_busy(&running, &btn.name);
            if busy {
                busy_shown += 1;
            }
            let mut spec = spec_from_resolved(btn, busy, ppp, &snapshot.colors);
            spec.visibility_gated = false;
            specs.push(spec);
            shown += 1;
        }

        // Hub (+ radial satellites) are Sqyre chrome: no focus gate.
        for hb in snapshot.hub.iter().filter(|h| h.button.enabled) {
            specs.push(spec_from_hub(hb, ppp, &snapshot.colors));
            shown += 1;
        }

        // Raise OR buttons above Sqyre while editing unless a foreign/game
        // window owns focus (MapRaised over fullscreen XWayland latches a
        // drag freeze).
        let foreign_focus = focus
            .as_ref()
            .is_some_and(|w| !window_is_our_process(w) && !window_is_transient_shell_focus(w));
        let keep_above = snapshot.relocate && !foreign_focus;

        let sig = (
            shown,
            any_gated,
            snapshot.preview.is_some(),
            busy_shown,
            gated_skips,
            snapshot.relocate,
            hide_over_sqyre,
        );
        if self.last_sync_sig != Some(sig) {
            self.last_sync_sig = Some(sig);
            let focus_label = focus
                .as_ref()
                .map(|w| format!("{} ({})", w.process_name.trim(), w.process_path.trim()))
                .unwrap_or_else(|| sqyre_domain::EMPTY_NONE.into());
            note(LogType::OverlayVisibility, &format!(
                "overlay: sync shown={shown} busy={busy_shown} gated={any_gated} skips={gated_skips} preview={} relocate={} keep_above={keep_above} hide_over_sqyre={hide_over_sqyre} focus={focus_label}",
                snapshot.preview.is_some(),
                snapshot.relocate,
            ));
        }

        let watches: Vec<GateWatch> = snapshot.buttons.iter().filter_map(gate_watch).collect();
        self.set_gate_watches(watches);
        self.ensure_host();
        // keep_above before relocate_mode so the first X11 map uses MapRaised.
        if snapshot.relocate {
            self.set_relocate_keep_above(keep_above);
            self.set_relocate_mode(true);
        } else {
            self.set_relocate_mode(false);
            self.set_relocate_keep_above(false);
        }
        // The specs are the façade's own derivation, host or none: keep
        // the last-sent mirror current even when no host receives it.
        let specs_changed = self.last_specs.as_ref() != Some(&specs);
        if specs_changed {
            self.last_specs = Some(specs.clone());
        }
        if let Some(host) = &self.host {
            // Fan target before button specs so first place uses the new t.
            if self.last_hub_fan_expanded != Some(self.hub_fan_expanded) {
                host.set_hub_fan(self.hub_fan_expanded, false);
                self.last_hub_fan_expanded = Some(self.hub_fan_expanded);
            }
            if specs_changed {
                host.set_buttons(specs.clone());
            }
            // Host may have been created after the first dismiss flag was set.
            if self.last_hub_fan_dismiss != Some(self.hub_fan_dismiss) {
                host.set_hub_fan_dismiss(self.hub_fan_dismiss);
                self.last_hub_fan_dismiss = Some(self.hub_fan_dismiss);
            }
        }
    }

    /// Clicks queued on the host threads, as typed values.
    pub fn drain_clicks(&self) -> Vec<OverlayClick> {
        std::mem::take(&mut *self.queues.pending.lock())
            .iter()
            .map(|t| OverlayClick::from_token(t))
            .collect()
    }

    /// Positions committed by drag-relocate while the Overlay editor tab is open.
    pub fn drain_moves(&self) -> Vec<OverlayButtonMove> {
        std::mem::take(&mut *self.queues.pending_moves.lock())
    }

    /// Context-menu picks from native overlay hosts (Open settings / Disable).
    pub fn drain_context_actions(&self) -> Vec<crate::OverlayButtonContextAction> {
        std::mem::take(&mut *self.queues.pending_context.lock())
    }

    /// Replace the gate's catalog snapshot (on commit). A poller that
    /// has not started picks it up from the stored services.
    pub fn set_gate_catalog(&mut self, catalog: Arc<dyn RunCatalog>) {
        if let Some(poller) = self.gate_poller.lock().as_ref() {
            poller.set_catalog(catalog);
        } else if let Some(gate) = &mut self.gate_services {
            gate.catalog = catalog;
        }
    }

    /// Publish the gated buttons' watches; starts the poller on first
    /// use when gate services exist.
    fn set_gate_watches(&self, watches: Vec<GateWatch>) {
        if watches.is_empty() {
            if let Some(poller) = self.gate_poller.lock().as_ref() {
                poller.set_watches(watches);
            }
            return;
        }
        let Some(gate) = &self.gate_services else {
            return;
        };
        let mut slot = self.gate_poller.lock();
        if slot.is_none() {
            let poller = GatePoller::new(
                Arc::clone(&gate.capturer),
                Arc::clone(&gate.search),
                Arc::clone(&gate.catalog),
                Arc::clone(&self.focuser),
                Arc::clone(&self.detection),
                Arc::clone(&self.queues.running_macro),
                Arc::clone(&self.found_map),
            );
            poller.start();
            *slot = Some(poller);
        }
        if let Some(poller) = slot.as_ref() {
            poller.set_watches(watches);
        }
    }

    /// Listen for a global left-press outside hub chrome and collapse the fan.
    pub fn set_hub_fan_dismiss(&mut self, enabled: bool) {
        if self.last_hub_fan_dismiss == Some(enabled) {
            return;
        }
        self.hub_fan_dismiss = enabled;
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if let Some(host) = &self.host {
            host.set_hub_fan_dismiss(enabled);
            self.last_hub_fan_dismiss = Some(enabled);
        }
    }

    /// Drive hub fan expand/collapse on the overlay host clock.
    pub fn set_hub_fan(&mut self, expanded: bool, snap: bool) {
        self.hub_fan_expanded = expanded;
        let send = snap || self.last_hub_fan_expanded != Some(expanded);
        if !send {
            return;
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if let Some(host) = &self.host {
            host.set_hub_fan(expanded, snap);
            self.last_hub_fan_expanded = Some(expanded);
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn set_relocate_mode(&mut self, enabled: bool) {
        if self.last_relocate == Some(enabled) {
            return;
        }
        // Only record the mode once the host accepted it — otherwise a
        // pre-host call could skip the real SetRelocateMode after start.
        if let Some(host) = &self.host {
            host.set_relocate_mode(enabled);
            self.last_relocate = Some(enabled);
            if !enabled {
                self.last_keep_above = Some(false);
            }
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn set_relocate_keep_above(&mut self, enabled: bool) {
        if self.last_keep_above == Some(enabled) {
            return;
        }
        if let Some(host) = &self.host {
            host.set_relocate_keep_above(enabled);
            self.last_keep_above = Some(enabled);
        }
    }

    /// Start the native host on first use with the app's click queue.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn ensure_host(&mut self) {
        if self.host.is_some() {
            return;
        }
        let Some(host_services) = &self.host_services else {
            return;
        };
        #[cfg(target_os = "linux")]
        let started = crate::linux::start(
            self.queues.clone(),
            Arc::clone(&host_services.session),
            Arc::clone(&host_services.monitors),
        );
        #[cfg(target_os = "windows")]
        let started = crate::win::start(self.queues.clone(), Arc::clone(&host_services.monitors));
        match started {
            Ok(host) => {
                note(
                    LogType::OverlayButtons,
                    &format!(
                        "overlay: using native {} button host (direct enqueue)",
                        host.backend().name()
                    ),
                );
                *self.omit_slot.lock() = Some(host.omit_hook());
                host.set_wake(Arc::clone(&self.wake));
                self.host = Some(host);
                self.last_specs = None;
                self.last_relocate = None;
                self.last_keep_above = None;
            }
            Err(e) => note(
                LogType::OverlayButtons.failed(),
                &format!(
                    "overlay: native button host failed: {}",
                    start_error_detail(&e)
                ),
            ),
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn ensure_focus_poller(&self) {
        // No host, no poller: the poller exists to feed the host's
        // focus gating, and a headless façade never polls the desktop.
        if self.host_services.is_none() {
            return;
        }
        let mut slot = self.focus_poller.lock();
        if slot.is_some() {
            return;
        }
        let (stop, stopped) = mpsc::channel();
        let focus_slot = Arc::clone(&self.focus_slot);
        let focuser = Arc::clone(&self.focuser);
        let wake = Arc::clone(&self.wake);
        *slot = thread::Builder::new()
            .name("sqyre-overlay-focus".into())
            .spawn(move || focus_poll_loop(focus_slot, stopped, focuser, wake))
            .ok()
            .map(|thread| FocusPoller { stop, thread });
    }

    /// The window in front that is not Sqyre's, watched while `follow`
    /// even with no button to show. `None` while there is none to name:
    /// Sqyre is in front, or the desktop does not say.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub fn focused_program_window(&mut self, follow: bool) -> Option<WindowInfo> {
        self.follow_focus = follow;
        if !follow {
            return None;
        }
        self.ensure_focus_poller();
        self.focus_slot.lock().last_foreign.clone()
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn stop_focus_poller(&self) {
        let mut slot = self.focus_poller.lock();
        if let Some(FocusPoller { stop, thread }) = slot.take() {
            drop(stop);
            let _ = thread.join();
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn resolve_focus_views(&mut self) -> (Option<WindowInfo>, Option<WindowInfo>, bool) {
        let mut g = self.focus_slot.lock();
        if let Some(err) = g.last_err.take() {
            let now = Instant::now();
            let should_log = self
                .last_focus_err_log
                .map(|t| now.duration_since(t) >= FOCUS_ERR_LOG_EVERY)
                .unwrap_or(true);
            if should_log {
                self.last_focus_err_log = Some(now);
                note(
                    LogType::OverlayVisibility.failed(),
                    &format!("overlay: active window read failed: {err}"),
                );
            }
        }
        (g.cached.clone(), g.last_foreign.clone(), g.sqyre_focused)
    }

    /// Android sync: every spec goes to the accessibility host, which
    /// applies the focus and image gates itself (the activity does
    /// not draw while another app is in front).
    #[cfg(target_os = "android")]
    fn sync_android(&mut self, snapshot: &OverlaySnapshot) {
        let watches: Vec<GateWatch> = snapshot.buttons.iter().filter_map(gate_watch).collect();
        self.set_gate_watches(watches);
        let ppp = snapshot.ui_scale.max(0.01);
        let preview_id = snapshot.preview.as_ref().map(|b| spec_id(b));
        let mut specs: Vec<crate::button_visibility::AndroidButtonSpec> = Vec::new();
        for btn in &snapshot.buttons {
            if preview_id.as_deref() == Some(spec_id(btn).as_str()) {
                continue;
            }
            specs.push(android_spec(
                btn,
                ppp,
                &snapshot.colors,
                snapshot.relocate,
                false,
            ));
        }
        if let Some(btn) = snapshot.preview.as_deref() {
            specs.push(android_spec(btn, ppp, &snapshot.colors, true, true));
        }
        for hb in snapshot.hub.iter().filter(|h| h.button.enabled) {
            specs.push(crate::button_visibility::AndroidButtonSpec {
                id: hb.id.clone(),
                macro_name: hb.macro_name.clone(),
                program: sqyre_domain::GENERAL_PROGRAM.to_string(),
                process_path: String::new(),
                window_title: String::new(),
                face: button_face(
                    &hb.button,
                    hb.button.x.round() as i32,
                    hb.button.y.round() as i32,
                    ppp,
                    snapshot.colors.hub_button,
                ),
                focus_gated: false,
                visibility_gated: false,
                editor_pinned: false,
            });
        }
        let controls =
            RunControls::wanted(&snapshot.settings, snapshot.colors.overlay_buttons, ppp);
        if specs.is_empty() && controls.is_none() {
            if let Some(host) = self.android_host.take() {
                host.shutdown();
            }
            return;
        }
        self.ensure_android_host();
        if let Some(host) = &self.android_host {
            host.set_relocate(snapshot.relocate);
            host.set_show_over_sqyre(snapshot.settings.buttons_over_sqyre);
            host.set_run_controls(controls);
            host.set_buttons(specs);
        }
    }

    #[cfg(target_os = "android")]
    fn ensure_android_host(&mut self) {
        if self.android_host.is_some() {
            return;
        }
        let Some(android) = self.android_services.as_ref() else {
            note(
                LogType::OverlayButtons.failed(),
                "overlay: android host not wired (no AndroidServices)",
            );
            return;
        };
        let services = crate::android::AndroidHostServices {
            windows: Arc::clone(&android.windows),
            focuser: Arc::clone(&self.focuser),
            running: Arc::clone(&self.queues.running_macro),
            press_stops: Arc::clone(&self.queues.press_stops),
            found_map: Arc::clone(&self.found_map),
            stop_raiser: Arc::clone(&self.queues.stop_raiser),
            on_tap_run: Arc::clone(&android.on_tap_run),
            on_move: Arc::clone(&android.on_move),
            on_context: Arc::clone(&android.on_context),
            run_state: Arc::clone(&android.run_state),
            on_continue: Arc::clone(&android.on_continue),
            on_stop_moved: Arc::clone(&android.on_stop_moved),
        };
        match crate::android::AndroidButtonHost::start(services) {
            Some(host) => {
                *self.omit_slot.lock() = Some(host.omit_hook());
                self.android_host = Some(host);
            }
            None => note(
                LogType::OverlayButtons.failed(),
                "overlay: android button host failed to start",
            ),
        }
    }
}

impl Drop for MacroOverlay {
    fn drop(&mut self) {
        if let Some(poller) = self.gate_poller.lock().take() {
            poller.shutdown();
        }
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.stop_focus_poller();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        if let Some(host) = self.host.take() {
            host.shutdown();
        }
        #[cfg(target_os = "android")]
        if let Some(host) = self.android_host.take() {
            host.shutdown();
        }
    }
}

fn omit_call(slot: &Arc<Mutex<Option<OmitHook>>>, omit: bool) {
    // Clone out first: the hook waits for the host thread's ack, and the
    // slot lock must not be held across it.
    let hook = slot.lock().clone();
    if let Some(hook) = hook {
        hook(omit);
    }
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn focus_poll_loop(
    focus_slot: Arc<Mutex<FocusSlot>>,
    stopped: mpsc::Receiver<()>,
    focuser: Arc<dyn WindowFocuser>,
    wake: WakeFn,
) {
    loop {
        match focuser.active() {
            Ok(Some(active)) => {
                let mut g = focus_slot.lock();
                let repaint = apply_active_focus(&mut g, &active);
                g.last_err = None;
                drop(g);
                if repaint {
                    wake();
                }
            }
            Ok(None) => {
                let mut g = focus_slot.lock();
                let repaint = apply_no_focus(&mut g);
                g.last_err = None;
                drop(g);
                if repaint {
                    wake();
                }
            }
            Err(e) => {
                let mut g = focus_slot.lock();
                g.last_err = Some(e.to_string());
                g.last_err_at = Some(Instant::now());
            }
        }
        if stopped.recv_timeout(FOCUS_POLL) != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// `error: source` for diagnostics (`Display` alone drops the spawn cause).
#[cfg(any(target_os = "linux", target_os = "windows"))]
fn start_error_detail(e: &HostStartError) -> String {
    match std::error::Error::source(e) {
        Some(source) => format!("{e}: {source}"),
        None => e.to_string(),
    }
}

/// Whether `name` is the macro the run session is running: by key (I6),
/// never by a list selection.
#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn button_busy(running: &Option<EntityName<kind::Macro>>, name: &EntityName<kind::Macro>) -> bool {
    running.as_ref().is_some_and(|n| n.key() == name.key())
}

/// Spec id for a resolved button: `program~macro`, the same join the
/// visibility map and relocate moves key on.
fn spec_id(btn: &ResolvedButton) -> String {
    format!(
        "{}{}{}",
        btn.program.as_str(),
        PROGRAM_DELIMITER,
        btn.name.as_str()
    )
}

/// One Android button spec from a resolved snapshot button:
/// `ungate` (relocate/preview) drops the focus and image gates.
#[cfg(target_os = "android")]
fn android_spec(
    btn: &ResolvedButton,
    ppp: f32,
    colors: &Parts,
    ungate: bool,
    editor_pinned: bool,
) -> crate::button_visibility::AndroidButtonSpec {
    let (process_path, window_title) = match &btn.binding {
        Some(b) => (b.process_path.clone(), b.window_title.clone()),
        None => (String::new(), String::new()),
    };
    crate::button_visibility::AndroidButtonSpec {
        id: spec_id(btn),
        macro_name: btn.name.as_str().to_string(),
        program: btn.program.as_str().to_string(),
        process_path,
        window_title,
        face: button_face(&btn.button, btn.x, btn.y, ppp, colors.overlay_buttons),
        focus_gated: !ungate && button_is_focus_gated(btn.program.as_str()),
        visibility_gated: !ungate && btn.button.show_when_found.is_some(),
        editor_pinned,
    }
}

/// The gate look for one resolved button, when it is gated and its
/// search rectangle resolved. Variable/malformed targets name nothing
/// at gate time and are dropped (as today's gate composition did).
fn gate_watch(btn: &ResolvedButton) -> Option<GateWatch> {
    let gate = btn.button.show_when_found.as_ref()?;
    let rect = btn.gate_rect?;
    let targets = gate
        .targets
        .iter()
        .filter_map(|t| match t {
            ItemRef::Item(t) => Some(GateTarget {
                program: t.item.program.key().clone(),
                item: t.item.name.key().clone(),
                item_name: t.item.name.as_str().to_string(),
                variant: t.variant.as_ref().map(|v| v.key().clone()),
            }),
            ItemRef::Var(_) | ItemRef::Malformed(_) => None,
        })
        .collect();
    Some(GateWatch {
        id: spec_id(btn),
        program: btn.program.as_str().to_string(),
        binding: btn.binding.clone(),
        interval_ms: u64::try_from(gate.interval.0).unwrap_or(0).max(1),
        rect,
        targets,
        tolerance: gate.tolerance,
        blur: u32::try_from(gate.blur).unwrap_or(0),
        scale: Percent(
            u32::try_from(Bounded::MATCH_SCALE_PERCENT.clamp(gate.match_scale_percent.0))
                .unwrap_or(100),
        ),
        method: gate.match_method,
    })
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn spec_from_resolved(
    btn: &ResolvedButton,
    busy: bool,
    ppp: f32,
    colors: &Parts,
) -> OverlayButtonSpec {
    OverlayButtonSpec {
        id: spec_id(btn),
        macro_name: btn.name.as_str().to_string(),
        face: button_face(&btn.button, btn.x, btn.y, ppp, colors.overlay_buttons),
        tip: btn.name.as_str().trim().to_string(),
        ui_scale: ppp,
        accent: colors.overlay_buttons,
        busy,
        visibility_gated: btn.button.show_when_found.is_some(),
        input_enabled: true,
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
/// The host arms satellites itself, once the fan is fully open
/// ([`crate::host_common::prepare_hub_satellite_spec`]).
fn spec_from_hub(hb: &crate::hub_layout::HubButton, ppp: f32, colors: &Parts) -> OverlayButtonSpec {
    OverlayButtonSpec {
        id: hb.id.clone(),
        macro_name: hb.macro_name.clone(),
        face: button_face(
            &hb.button,
            hb.button.x.round() as i32,
            hb.button.y.round() as i32,
            ppp,
            colors.hub_button,
        ),
        tip: hub_tip(&hb.id),
        ui_scale: ppp,
        accent: colors.overlay_buttons,
        busy: false,
        visibility_gated: false,
        input_enabled: true,
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", test))]
fn hub_tip(id: &str) -> String {
    if id == crate::HUB_FACE_ID {
        return "Sqyre".into();
    }
    match HubAction::from_token(id) {
        Some(HubAction::NewPoint) => "New Point".into(),
        Some(HubAction::NewSearchArea) => "New Search Area".into(),
        Some(HubAction::ScreenCap) => "Screen Cap".into(),
        Some(HubAction::ToggleWindow) => "Show / Hide Sqyre".into(),
        None => id.to_string(),
    }
}

/// The side of `button` in physical pixels, at `ppp` of them to a point.
fn face_side(button: &OverlayButton, ppp: f32) -> u32 {
    let points = Bounded::BUTTON_SIZE.clamp(button.size) as f32;
    (points * ppp.max(0.01)).round().max(1.0) as u32
}

/// Painted face for one stored button at resolved desktop position. Its
/// border and hovered icon are in `accent` where it has no colour of its
/// own, and the shield is always.
pub(crate) fn button_face(
    button: &OverlayButton,
    x: i32,
    y: i32,
    ppp: f32,
    accent: Color,
) -> crate::ButtonFace {
    let ppp = ppp.max(0.01);
    let side = face_side(button, ppp);
    let brand = is_shield(button);
    let (icon, icon_hover) = if brand {
        let shield = accent.with_alpha(button.icon_alpha).to_rgba();
        (shield, shield)
    } else {
        (
            rgba(button.icon_color, button.icon_alpha, BRAND_CREAM),
            rgba(button.icon_hover_color, button.icon_alpha, accent),
        )
    };
    crate::ButtonFace {
        x,
        y,
        w: side,
        h: side,
        bg: rgba(button.bg_color, button.bg_alpha, Color::rgb(0, 0, 0)),
        border: rgba(button.border_color, button.border_alpha, accent),
        // Round to whole physical pixels so high-DPI borders stay a single
        // crisp ring instead of a soft double fringe from fractional coverage.
        border_width: {
            let w = (Bounded::BORDER_WIDTH.clamp(button.border_width) as f32 * ppp).max(0.0);
            if w <= 0.0 {
                0.0
            } else {
                w.round().max(1.0)
            }
        },
        corner_radius: (Bounded::CORNER_RADIUS.clamp(button.corner_radius) as f32 * ppp).max(0.0),
        icon_glyph: if brand {
            '\u{0}'
        } else {
            resolve_icon_glyph(&button.icon)
        },
        icon,
        icon_hover,
        brand,
    }
}

/// Whether `button` shows the Sqyre shield: the hub does.
fn is_shield(button: &OverlayButton) -> bool {
    button.icon.trim() == crate::HUB_ICON_ID
}

/// Where `button` is drawn when its corner is at `(x, y)`, all in physical
/// pixels, at `ppp` of them to a point.
pub fn button_rect(button: &OverlayButton, (x, y): (i32, i32), ppp: f32) -> DesktopRect {
    let side = face_side(button, ppp) as i32;
    DesktopRect::new(x, y, side, side)
}

/// `button`'s face as the overlay paints it, shrunk to `side` pixels
/// square: its list row's icon (`lists.md`).
pub fn button_icon(button: &OverlayButton, side: u32, colors: &Parts) -> sqyre_ports::RgbaIcon {
    let size = Bounded::BUTTON_SIZE.clamp(button.size) as f32;
    let accent = if is_shield(button) {
        colors.hub_button
    } else {
        colors.overlay_buttons
    };
    let face = button_face(button, 0, 0, side.max(1) as f32 / size, accent);
    let paint = crate::raster::ButtonPaint::from_face(&face, false, false, 0.0);
    sqyre_ports::RgbaIcon {
        width: paint.face.w,
        height: paint.face.h,
        rgba: crate::raster::rasterize_straight(&paint),
    }
}

/// Stored colour (or its seeded fallback) at its stored alpha, through
/// the theme's `Color` — the one conversion every face channel takes.
fn rgba(color: Option<Rgb>, alpha: u8, fallback: Color) -> [u8; 4] {
    color
        .map(|c| Color::rgba(c.r, c.g, c.b, alpha))
        .unwrap_or_else(|| fallback.with_alpha(alpha))
        .to_rgba()
}

/// Icon catalog id → Phosphor glyph, as today's overlay resolved it:
/// kebab-case ids from the Phosphor table, unknown ids fall back to play.
fn resolve_icon_glyph(id: &str) -> char {
    use std::sync::OnceLock;
    static CATALOG: OnceLock<Vec<(String, char)>> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| {
        egui_phosphor::regular::ICONS
            .iter()
            .map(|&(screaming, glyph)| {
                (
                    screaming.to_ascii_lowercase().replace('_', "-"),
                    glyph.chars().next().unwrap_or('\u{0}'),
                )
            })
            .collect()
    });
    let fallback = catalog
        .iter()
        .find(|(i, _)| i == "play")
        .or_else(|| catalog.first());
    let id = id.trim();
    if id.is_empty() {
        return fallback.map(|(_, g)| *g).unwrap_or('\u{0}');
    }
    catalog
        .iter()
        .find(|(i, _)| i == id)
        .or(fallback)
        .map(|(_, g)| *g)
        .unwrap_or('\u{0}')
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::kind;
    use sqyre_ports::test_support::ListedWindows;

    fn services(running: crate::RunningMark) -> OverlayServices {
        OverlayServices {
            // No host: these tests assert the derived specs, and must
            // not open windows on the developer's desktop to do it.
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            pointer: sqyre_bridges::PointerButtons::new(),
            focuser: Arc::new(ListedWindows::new(vec![])),
            running,
            stop_raiser: Arc::new(|| {}),
            wake: Arc::new(|| {}),
            gate: None,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn a_press_the_app_hook_sees_outside_the_open_fan_dismisses_it() {
        use sqyre_bridges::{Bridges, ContinueSource, HookEvent, Router};
        use sqyre_domain::MouseButton;

        let bridges = Bridges::new(ContinueSource::Keys);
        let mut hook = Router::new(bridges.clone());
        let mut left = |pressed| {
            let _no_key_effects = hook.route(HookEvent::Button {
                button: MouseButton::Left,
                pressed,
                at: None,
            });
        };
        let overlay = MacroOverlay::new(OverlayServices {
            pointer: bridges.pointer.clone(),
            ..services(Arc::default())
        });
        let mut host = crate::host_core::tests::FakeHost::new();
        host.core = crate::host_core::HostCore::new(overlay.queues.clone());
        host.add(
            crate::host_core::tests::spec(crate::HUB_FACE_ID, 100, 200, 40),
            true,
        );
        host.core.set_hub_fan_dismiss(true);
        let mut poll = || {
            let down = host.core.left_down();
            crate::host_core::poll_hub_fan_dismiss(&mut host, down, Some((900, 900)))
        };

        assert!(!poll(), "nothing pressed");
        left(true);
        assert!(poll());
        left(false);
        assert!(!poll());
        assert_eq!(overlay.drain_clicks(), vec![OverlayClick::HubDismiss]);
    }

    fn resolved(program: &str, name: &str) -> ResolvedButton {
        ResolvedButton {
            program: EntityName::new(program),
            name: EntityName::new(name),
            button: OverlayButton::default(),
            x: 10,
            y: 20,
            binding: None,
            gate_rect: None,
        }
    }

    fn brand() -> Parts {
        sqyre_theme::Palette::brand().parts
    }

    /// The hub and its satellites take its colour, a button with none of its
    /// own the buttons' one, and one with its own keeps it
    /// (overlay-buttons.md).
    #[test]
    fn faces_take_the_themes_colours_and_keep_their_own() {
        let [hub, buttons] = [Color::rgb(40, 90, 230), Color::rgb(30, 200, 90)];
        let colors = Parts {
            hub_button: hub,
            overlay_buttons: buttons,
            ..brand()
        };
        let monitor = DesktopRect::new(0, 0, 1920, 1080);
        let scale = crate::hub_layout::HubScale {
            place: 1.0,
            size: 1.0,
        };
        let stored = sqyre_persist::settings::default_quick_access_hub_button();
        let faces = crate::hub_overlay_buttons(&stored, monitor, 1.0, scale, false);
        let [face, satellite, ..] = faces.as_slice() else {
            panic!("the hub and its satellites");
        };
        let of = |hb| spec_from_hub(hb, 1.0, &colors);
        assert_eq!(of(face).face.icon, hub.with_alpha(220).to_rgba());
        assert_eq!(of(satellite).face.border, hub.with_alpha(220).to_rgba());
        assert_eq!(of(face).accent, buttons, "its tip, as every button's");

        let plain = OverlayButton::default();
        let own = OverlayButton {
            border_color: Some(Rgb::new(1, 2, 3)),
            ..OverlayButton::default()
        };
        let border = |button| {
            let [r, g, b, _] = button_face(button, 0, 0, 1.0, buttons).border;
            [r, g, b]
        };
        assert_eq!(border(&plain), [30, 200, 90]);
        assert_eq!(border(&own), [1, 2, 3]);

        let drawn = |colors: &Parts| button_icon(&stored, 26, colors).rgba;
        assert_ne!(drawn(&colors), drawn(&brand()), "the hub's row");
    }

    fn snapshot(buttons: Vec<ResolvedButton>) -> OverlaySnapshot {
        OverlaySnapshot {
            buttons,
            preview: None,
            hub: Vec::new(),
            settings: OverlaySettings::default(),
            colors: brand(),
            relocate: false,
            ui_scale: 1.0,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn the_window_in_front_is_followed_only_while_a_button_depends_on_it() {
        let over_sqyre = |buttons, relocate| {
            let mut snap = snapshot(buttons);
            snap.settings.buttons_over_sqyre = true;
            snap.relocate = relocate;
            snap
        };
        let general = || vec![resolved("General", "Farm")];
        let mut hides_over_sqyre = over_sqyre(general(), false);
        hides_over_sqyre.settings.buttons_over_sqyre = false;
        let mut hub_only = OverlaySnapshot::empty(OverlaySettings::default(), brand(), 1.0);
        let hub = OverlayButton {
            enabled: true,
            ..OverlayButton::default()
        };
        let monitor = DesktopRect::from_corners(0, 0, 1920, 1080);
        hub_only.hub = crate::hub_overlay_buttons(
            &hub,
            monitor,
            1.0,
            crate::HubScale {
                place: 1.0,
                size: 1.0,
            },
            false,
        );
        assert!(!hub_only.hub.is_empty());
        let cases = [
            ("the hub alone", hub_only, false),
            ("General over Sqyre", over_sqyre(general(), false), false),
            ("General hidden over Sqyre", hides_over_sqyre, true),
            (
                "a program's button",
                over_sqyre(vec![resolved("Raid", "Loot")], false),
                true,
            ),
            ("placing a button", over_sqyre(general(), true), true),
        ];
        for (case, snap, follows) in cases {
            assert_eq!(snap.needs_focus(), follows, "{case}");
        }
    }

    #[cfg(any(target_os = "linux", target_os = "windows"))]
    #[test]
    fn the_focus_poller_follows_the_window_in_front_until_stopped() {
        use sqyre_ports::test_support::window;

        let windows = Arc::new(ListedWindows::new(vec![]));
        let slot = Arc::new(Mutex::new(FocusSlot::idle()));
        let (changed, changes) = mpsc::channel();
        let (stop, stopped) = mpsc::channel();
        let poller = {
            let (slot, windows) = (Arc::clone(&slot), Arc::clone(&windows));
            let wake: WakeFn = Arc::new(move || changed.send(()).expect("test listens"));
            thread::spawn(move || focus_poll_loop(slot, stopped, windows, wake))
        };
        for title in ["Raid", "Notes"] {
            windows
                .activate(&window(title, title, title))
                .expect("activate");
            changes
                .recv_timeout(Duration::from_secs(10))
                .expect("a new window in front wakes the app");
            let front = slot.lock().cached.clone().expect("a window in front");
            assert_eq!(front.title, title);
        }
        drop(stop);
        poller.join().expect("the poller ends once stopped");
        assert!(changes.try_recv().is_err(), "the same window wakes nothing");
    }

    fn busy_by_id(overlay: &MacroOverlay) -> Vec<(String, bool)> {
        overlay
            .last_specs
            .as_ref()
            .expect("synced specs")
            .iter()
            .map(|s| (s.id.clone(), s.busy))
            .collect()
    }

    #[test]
    fn the_running_mark_follows_the_run_session_not_a_selection() {
        let running = Arc::new(Mutex::new(Some(EntityName::<kind::Macro>::new("Busy"))));
        let mut overlay = MacroOverlay::new(services(Arc::clone(&running)));
        let snap = snapshot(vec![
            resolved("General", "Busy"),
            resolved("General", "Idle"),
        ]);
        overlay.sync(&snap);
        assert_eq!(
            busy_by_id(&overlay),
            vec![
                ("General~Busy".to_string(), true),
                ("General~Idle".to_string(), false)
            ],
            "the session's macro is busy"
        );

        // Selecting (or whatever the app's list does) is not an input to
        // this façade: a resync with the same snapshot changes nothing.
        let selection = EntityName::<kind::Macro>::new("Idle");
        assert_eq!(selection.as_str(), "Idle");
        overlay.sync(&snap);
        assert_eq!(
            busy_by_id(&overlay),
            vec![
                ("General~Busy".to_string(), true),
                ("General~Idle".to_string(), false)
            ],
        );

        // The mark moves only when the run session does (by key, I6).
        *running.lock() = Some(EntityName::new("idle"));
        overlay.sync(&snap);
        assert_eq!(
            busy_by_id(&overlay),
            vec![
                ("General~Busy".to_string(), false),
                ("General~Idle".to_string(), true)
            ],
        );
        *running.lock() = None;
        overlay.sync(&snap);
        assert!(busy_by_id(&overlay).iter().all(|(_, b)| !b));
    }

    #[test]
    fn press_decisions_read_the_run_session() {
        use crate::host_press::{overlay_press_kind, OverlayPressKind};
        // (running macro, press_to_stop, button, expected decision) — the
        // busy flag the façade derives from the session slot feeds the
        // shared press policy.
        let cases: Vec<(Option<&str>, bool, &str, OverlayPressKind)> = vec![
            (Some("Busy"), true, "Idle", OverlayPressKind::Stop),
            (Some("Busy"), true, "Busy", OverlayPressKind::Stop),
            (Some("Busy"), false, "Busy", OverlayPressKind::IgnoreBusy),
            (Some("Busy"), false, "Idle", OverlayPressKind::Fire),
            (None, true, "Idle", OverlayPressKind::Fire),
            (None, false, "Busy", OverlayPressKind::Fire),
        ];
        for (running_name, press_stops, button, want) in cases {
            let running = running_name.map(EntityName::<kind::Macro>::new);
            let name = EntityName::<kind::Macro>::new(button);
            let busy = button_busy(&running, &name);
            let kind = overlay_press_kind(true, press_stops, running.is_some(), busy);
            assert_eq!(
                kind, want,
                "running={running_name:?} press_stops={press_stops} button={button}"
            );
        }
    }

    #[test]
    fn specs_carry_gate_flags_and_preview_is_ungated() {
        let running = Arc::new(Mutex::new(None));
        let mut overlay = MacroOverlay::new(services(running));
        let mut gated = resolved("General", "Gated");
        gated.button.show_when_found = Some(sqyre_domain::ShowWhenFound::default());
        let mut preview = resolved("General", "Gated");
        preview.button = gated.button.clone();
        let mut snap = snapshot(vec![gated]);
        snap.preview = Some(Box::new(preview));
        overlay.sync(&snap);
        let specs = overlay.last_specs.as_ref().expect("specs");
        assert_eq!(specs.len(), 1, "preview replaces its button: {specs:?}");
        assert!(!specs[0].visibility_gated, "preview never gate-hides");

        let mut snap = snapshot(vec![resolved("General", "Gated")]);
        snap.buttons[0].button.show_when_found = Some(sqyre_domain::ShowWhenFound::default());
        overlay.sync(&snap);
        let specs = overlay.last_specs.as_ref().expect("specs");
        assert!(
            specs[0].visibility_gated,
            "a gate button gates without preview"
        );
    }

    /// Syncing the empty snapshot (what the app syncs while
    /// recording captures) clears every shown button.
    #[test]
    fn an_empty_snapshot_clears_every_shown_button() {
        let running = Arc::new(Mutex::new(None));
        let mut overlay = MacroOverlay::new(services(running));
        overlay.sync(&snapshot(vec![resolved("General", "Farm")]));
        assert_eq!(
            overlay.last_specs.as_ref().expect("specs").len(),
            1,
            "the button shows"
        );
        overlay.sync(&OverlaySnapshot::empty(
            OverlaySettings::default(),
            brand(),
            1.0,
        ));
        assert_eq!(
            overlay.last_specs.as_ref().expect("specs").len(),
            0,
            "the empty snapshot cleared it"
        );
    }

    #[test]
    fn clicks_drain_as_typed_values() {
        let running = Arc::new(Mutex::new(None));
        let overlay = MacroOverlay::new(services(running));
        overlay.queues.pending.lock().extend([
            "Farm".to_string(),
            crate::HUB_FACE_ID.to_string(),
            crate::HUB_DISMISS_TOKEN.to_string(),
            HubAction::NewPoint.token().to_string(),
        ]);
        let clicks = overlay.drain_clicks();
        assert_eq!(
            clicks,
            vec![
                OverlayClick::Macro(EntityName::new("farm")),
                OverlayClick::HubFace,
                OverlayClick::HubDismiss,
                OverlayClick::Satellite(HubAction::NewPoint),
            ],
            "macro names compare by key (I6)"
        );
        assert!(overlay.drain_clicks().is_empty());
    }

    #[test]
    fn gate_watch_carries_the_resolved_look() {
        let mut btn = resolved("Game", "Farm");
        btn.gate_rect = Some(sqyre_ports::DesktopRect {
            x: 5,
            y: 6,
            w: 100,
            h: 80,
        });
        btn.button.show_when_found = Some(sqyre_domain::ShowWhenFound {
            targets: vec![
                sqyre_domain::ItemRef::item("Game", "Gem"),
                sqyre_domain::ItemRef::Var(EntityName::new("n")),
            ],
            ..sqyre_domain::ShowWhenFound::default()
        });
        let watch = gate_watch(&btn).expect("watch");
        assert_eq!(watch.id, "Game~Farm");
        assert_eq!(watch.rect.w, 100);
        assert_eq!(
            watch.targets.len(),
            1,
            "variable targets name nothing at gate time"
        );
        assert_eq!(watch.targets[0].item_name, "Gem");
        assert!(
            gate_watch(&resolved("General", "Idle")).is_none(),
            "ungated button"
        );
        let mut no_rect = btn.clone();
        no_rect.gate_rect = None;
        assert!(
            gate_watch(&no_rect).is_none(),
            "unresolved area is never looked at"
        );
    }

    #[test]
    fn face_reads_stored_values() {
        let mut btn = resolved("General", "Farm");
        btn.button.size = 40.0;
        let face = button_face(&btn.button, 5, 6, 2.0, sqyre_theme::BRAND_GOLD);
        assert_eq!((face.x, face.y, face.w), (5, 6, 80));
        assert_eq!(face.border, [0xdc, 0x9d, 0x2e, 255], "seeded gold border");
        assert_eq!(face.icon, [0xf5, 0xe6, 0xc0, 255], "seeded cream icon");
        assert_eq!(face.bg[3], 0, "stored no-background alpha");
    }

    /// A button's row icon is its whole face at the side asked for: the
    /// rounded corners left clear, the border ring in its colour.
    #[test]
    fn a_button_icon_is_its_face_at_the_side_asked() {
        let button = OverlayButton {
            size: 52.0,
            ..OverlayButton::default()
        };
        let icon = button_icon(&button, 26, &brand());
        assert_eq!((icon.width, icon.height), (26, 26));
        assert_eq!(icon.rgba.len(), 26 * 26 * 4);
        let pixel = |x: usize, y: usize| &icon.rgba[(y * 26 + x) * 4..][..4];
        assert_eq!(pixel(0, 0)[3], 0, "a rounded corner is clear");
        assert_eq!(
            pixel(0, 13),
            [0xdc, 0x9d, 0x2e, 255],
            "the gold border, unpremultiplied"
        );
        assert_eq!(pixel(3, 3)[3], 0, "no background inside");
    }
}
