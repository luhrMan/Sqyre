//! Host-thread state shared by the X11, layer-shell, and Win32 button hosts,
//! plus the hub-fan and visibility loops that run over it.
//!
//! Each backend embeds one [`HostCore`] and implements [`HubFanHost`]'s four
//! OS hooks; placement, input re-arming, map/unmap decisions, and dismiss
//! arming are shared.

use crate::host_common::{button_should_show, GateVisibilityCtx, HostQueues, OverlayButtonSpec};
use crate::host_press::is_hub_face_token;
use crate::hub_fan::{hub_origin, satellite_pos, HubFanState};
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

/// Hub face size assumed before the hub button exists.
const HUB_FALLBACK_GEOM: (i32, i32, u32, u32) = (0, 0, 48, 48);

/// One hosted button: shared state plus the backend's OS handles in `os`.
///
/// Derefs to `os` so backends read their handles as `live.win` / `live.hwnd`.
pub(crate) struct Live<B> {
    pub spec: OverlayButtonSpec,
    pub mapped: bool,
    pub hovered: bool,
    /// Left press landed here and waits for its release.
    pub armed: bool,
    pub os: B,
}

impl<B> Live<B> {
    pub fn new(spec: OverlayButtonSpec, os: B) -> Self {
        Self {
            spec,
            mapped: false,
            hovered: false,
            armed: false,
            os,
        }
    }
}

impl<B> Deref for Live<B> {
    type Target = B;
    fn deref(&self) -> &B {
        &self.os
    }
}

impl<B> DerefMut for Live<B> {
    fn deref_mut(&mut self) -> &mut B {
        &mut self.os
    }
}

/// State every native host keeps the same way.
pub(crate) struct HostCore<B> {
    pub queues: HostQueues,
    pub hub_fan: HubFanState,
    /// Listening for a left press outside hub chrome (armed while the fan is open).
    pub hub_fan_dismiss: bool,
    /// Previous left-button sample for [`Self::hub_fan_dismiss`] edge detection.
    pub last_hub_dismiss_btn1: bool,
    /// A detection grab asked the buttons to leave the screen.
    pub capture_omit: bool,
    /// Left-drag relocates buttons instead of clicking them.
    pub relocate: bool,
    /// egui context woken after a click.
    pub wake: Option<egui::Context>,
    pub buttons: HashMap<String, Live<B>>,
}

impl<B> HostCore<B> {
    pub fn new(queues: HostQueues) -> Self {
        Self {
            queues,
            hub_fan: HubFanState::default(),
            hub_fan_dismiss: false,
            last_hub_dismiss_btn1: false,
            capture_omit: false,
            relocate: false,
            wake: None,
            buttons: HashMap::new(),
        }
    }

    /// Hub face rect: the hub id, else a button whose macro is the hub token.
    pub fn hub_face_geom(&self) -> (i32, i32, u32, u32) {
        self.buttons
            .get(sqyre_persist::QUICK_ACCESS_HUB_ID)
            .or_else(|| {
                self.buttons
                    .values()
                    .find(|b| is_hub_face_token(&b.spec.macro_name))
            })
            .map(|b| (b.spec.face.x, b.spec.face.y, b.spec.face.w, b.spec.face.h))
            .unwrap_or(HUB_FALLBACK_GEOM)
    }

    pub fn visibility_context(&self) -> GateVisibilityCtx {
        GateVisibilityCtx {
            capture_omit: self.capture_omit,
            relocate: self.relocate,
            fan_open_or_traveling: self.hub_fan.open_or_traveling(),
            found: self.queues.visibility.lock().clone(),
        }
    }

    /// Apply the app's dismiss-listen flag. Arming ignores a held press (the
    /// hub-open click). Returns true when the flag changed.
    pub fn set_hub_fan_dismiss(&mut self, enabled: bool) -> bool {
        if self.hub_fan_dismiss == enabled {
            return false;
        }
        self.hub_fan_dismiss = enabled;
        self.last_hub_dismiss_btn1 = enabled;
        true
    }
}

/// OS hooks for the shared hub-fan and visibility loops.
pub(crate) trait HubFanHost {
    type Os;
    /// Log prefix suffix: `overlay-<TAG>: …`.
    const TAG: &'static str;
    fn core(&self) -> &HostCore<Self::Os>;
    fn core_mut(&mut self) -> &mut HostCore<Self::Os>;
    /// OS move/repaint for a mapped button whose spec position changed.
    fn move_mapped(&mut self, id: &str);
    /// Apply `spec.input_enabled` to a mapped button's OS hit target.
    fn sync_input(&mut self, id: &str);
    /// OS show/hide plus the backend's own cleanup (drag, tip). The core
    /// `mapped` / `hovered` / `armed` flags are already updated.
    fn set_mapped(&mut self, id: &str, show: bool);
    /// Push queued OS requests after a fan step.
    fn flush(&mut self);
}

/// Map or unmap one button: core flags, then the OS hook.
pub(crate) fn set_button_mapped<H: HubFanHost>(host: &mut H, id: &str, show: bool) {
    let Some(btn) = host.core_mut().buttons.get_mut(id) else {
        return;
    };
    btn.mapped = show;
    if !show {
        btn.armed = false;
        btn.hovered = false;
    }
    host.set_mapped(id, show);
}

/// Arm outside-click dismiss while the fan is open or traveling.
pub(crate) fn sync_dismiss_arm<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let want = core.hub_fan.open_or_traveling();
    if crate::hub_dismiss::sync_hub_fan_dismiss_fields(
        &mut core.hub_fan_dismiss,
        &mut core.last_hub_dismiss_btn1,
        want,
    ) {
        sqyre_ports::note(&format!("overlay-{}: hub_fan_dismiss={want} (fan)", H::TAG));
    }
}

/// Place every remembered satellite at the current fan `t` (mapped ones move on the OS).
pub(crate) fn place_all_satellites<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let (hx, hy, hw, hh) = core.hub_face_geom();
    let fan_t = core.hub_fan.t;
    let mut moved = Vec::new();
    for id in core.hub_fan.satellite_ids() {
        let Some(rest) = core.hub_fan.rest_of(&id) else {
            continue;
        };
        let Some(btn) = core.buttons.get_mut(&id) else {
            continue;
        };
        let origin = hub_origin(hx, hy, hw, hh, btn.spec.face.w, btn.spec.face.h);
        let (x, y) = satellite_pos(fan_t, rest, origin);
        if btn.spec.face.x == x && btn.spec.face.y == y {
            continue;
        }
        btn.spec.face.x = x;
        btn.spec.face.y = y;
        if btn.mapped {
            moved.push(id);
        }
    }
    for id in moved {
        host.move_mapped(&id);
    }
}

/// Arm or disarm satellite hit input from the fan's fully-open state.
pub(crate) fn rearm_satellite_input<H: HubFanHost>(host: &mut H) {
    let core = host.core_mut();
    let enabled = core.hub_fan.fully_open();
    let mut sync = Vec::new();
    for id in core.hub_fan.satellite_ids() {
        let Some(btn) = core.buttons.get_mut(&id) else {
            continue;
        };
        if btn.spec.input_enabled == enabled {
            continue;
        }
        btn.spec.input_enabled = enabled;
        if btn.mapped {
            sync.push(id);
        }
    }
    for id in sync {
        host.sync_input(&id);
    }
}

/// Map or unmap every hosted button from capture-omit, fan, relocate, and the found map.
pub(crate) fn apply_hosted_visibility<H: HubFanHost>(host: &mut H) {
    let core = host.core();
    let ctx = core.visibility_context();
    let flips: Vec<(String, bool)> = core
        .buttons
        .iter()
        .filter_map(|(id, b)| {
            let show = button_should_show(id, b.spec.visibility_gated, &ctx);
            (show != b.mapped).then(|| (id.clone(), show))
        })
        .collect();
    for (id, show) in flips {
        set_button_mapped(host, &id, show);
    }
}

/// Apply an expand/collapse command, placing immediately when snapped or settled.
pub(crate) fn apply_hub_fan_cmd<H: HubFanHost>(host: &mut H, expanded: bool, snap: bool) {
    let fan = &mut host.core_mut().hub_fan;
    let was_open = fan.fully_open();
    fan.set_expanded(expanded, snap);
    let place = snap || !fan.animating();
    let rearm = was_open != fan.fully_open();
    if place {
        place_all_satellites(host);
    }
    if rearm {
        rearm_satellite_input(host);
    }
    apply_hosted_visibility(host);
    sync_dismiss_arm(host);
    host.flush();
}

/// Advance hub fan travel; returns whether travel is still in progress.
pub(crate) fn tick_hub_fan<H: HubFanHost>(host: &mut H) -> bool {
    let fan = &mut host.core_mut().hub_fan;
    let was_open = fan.fully_open();
    let was_traveling = fan.open_or_traveling();
    if !fan.tick() {
        if was_traveling && !fan.open_or_traveling() {
            apply_hosted_visibility(host);
        }
        sync_dismiss_arm(host);
        return false;
    }
    if !was_traveling {
        apply_hosted_visibility(host);
    }
    place_all_satellites(host);
    if was_open != host.core().hub_fan.fully_open() {
        rearm_satellite_input(host);
    }
    sync_dismiss_arm(host);
    host.flush();
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::ButtonFace;

    pub(crate) fn spec(id: &str, x: i32, y: i32, size: u32) -> OverlayButtonSpec {
        OverlayButtonSpec {
            id: id.into(),
            macro_name: id.into(),
            face: ButtonFace {
                x,
                y,
                w: size,
                h: size,
                bg: [10, 20, 30, 200],
                border: [255; 4],
                border_width: 2.0,
                corner_radius: 0.0,
                icon_glyph: '+',
                icon: [255; 4],
                icon_hover: [200; 4],
                brand: false,
            },
            tip: String::new(),
            ui_scale: 1.0,
            busy: false,
            visibility_gated: false,
            input_enabled: true,
        }
    }

    /// Records OS hook calls; no windows.
    pub(crate) struct FakeHost {
        pub core: HostCore<()>,
        pub moved: Vec<String>,
        pub mapped_ops: Vec<(String, bool)>,
        pub input_sync: Vec<String>,
    }

    impl FakeHost {
        pub fn new() -> Self {
            Self {
                core: HostCore::new(HostQueues::new()),
                moved: Vec::new(),
                mapped_ops: Vec::new(),
                input_sync: Vec::new(),
            }
        }

        pub fn add(&mut self, spec: OverlayButtonSpec, mapped: bool) {
            let mut live = Live::new(spec, ());
            live.mapped = mapped;
            self.core.buttons.insert(live.spec.id.clone(), live);
        }
    }

    impl HubFanHost for FakeHost {
        type Os = ();
        const TAG: &'static str = "fake";
        fn core(&self) -> &HostCore<()> {
            &self.core
        }
        fn core_mut(&mut self) -> &mut HostCore<()> {
            &mut self.core
        }
        fn move_mapped(&mut self, id: &str) {
            self.moved.push(id.into());
        }
        fn sync_input(&mut self, id: &str) {
            self.input_sync.push(id.into());
        }
        fn set_mapped(&mut self, id: &str, show: bool) {
            self.mapped_ops.push((id.into(), show));
        }
        fn flush(&mut self) {}
    }

    const SAT: &str = "__sqyre_hub_new_point";

    fn hub_with_satellite() -> FakeHost {
        let mut host = FakeHost::new();
        host.add(spec(sqyre_persist::QUICK_ACCESS_HUB_ID, 10, 20, 48), true);
        host.core.hub_fan.remember_rest(SAT, 100, 200);
        let mut sat = spec(SAT, 10 + 4, 20 + 4, 40);
        sat.input_enabled = false;
        host.add(sat, false);
        host
    }

    #[test]
    fn shared_place_and_visibility_drive_host_hooks() {
        let mut host = hub_with_satellite();

        // Closed: satellite stays unmapped; hub stays up.
        apply_hosted_visibility(&mut host);
        assert!(host.mapped_ops.is_empty());

        apply_hub_fan_cmd(&mut host, true, true);
        let sat = &host.core.buttons[SAT];
        assert!(sat.mapped);
        assert_eq!((sat.spec.face.x, sat.spec.face.y), (100, 200));
        assert!(sat.spec.input_enabled);
        assert!(host.mapped_ops.contains(&(SAT.into(), true)));

        // Travel with a mapped satellite moves it on the OS (smoothstep may
        // take a few ticks to change a pixel).
        host.core.hub_fan.set_expanded(false, false);
        host.moved.clear();
        for _ in 0..20 {
            if !tick_hub_fan(&mut host) || host.moved.iter().any(|id| id == SAT) {
                break;
            }
        }
        assert!(host.moved.iter().any(|id| id == SAT));
    }

    #[test]
    fn opening_the_fan_arms_outside_dismiss_and_closing_disarms_it() {
        let mut host = hub_with_satellite();
        apply_hub_fan_cmd(&mut host, true, true);
        assert!(host.core.hub_fan_dismiss);
        assert!(
            host.core.last_hub_dismiss_btn1,
            "the open click must not count as an outside press"
        );
        apply_hub_fan_cmd(&mut host, false, true);
        assert!(!host.core.hub_fan_dismiss);
    }

    #[test]
    fn hiding_a_button_clears_its_hover_and_armed_press() {
        let mut host = FakeHost::new();
        host.add(spec("b", 0, 0, 40), true);
        if let Some(b) = host.core.buttons.get_mut("b") {
            b.hovered = true;
            b.armed = true;
        }
        set_button_mapped(&mut host, "b", false);
        let b = &host.core.buttons["b"];
        assert!(!b.mapped && !b.hovered && !b.armed);
        assert_eq!(host.mapped_ops, vec![("b".to_string(), false)]);
    }

    #[test]
    fn hub_geom_falls_back_to_the_hub_macro_token() {
        let mut host = FakeHost::new();
        let mut face = spec("custom-hub", 5, 6, 50);
        face.macro_name = sqyre_persist::QUICK_ACCESS_HUB_ID.into();
        host.add(face, true);
        assert_eq!(host.core.hub_face_geom(), (5, 6, 50, 50));
        host.add(spec(sqyre_persist::QUICK_ACCESS_HUB_ID, 1, 2, 30), true);
        assert_eq!(host.core.hub_face_geom(), (1, 2, 30, 30));
    }
}
