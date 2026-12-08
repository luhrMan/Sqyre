//! Overlay button press policy shared by the native hosts.
//!
//! A left press decides what the click will do; the release performs it only
//! when it lands over the same button. Dragging off a button cancels.

use std::time::{Duration, Instant};

/// What a left press on a button decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPressKind {
    /// Hit input is off (hub fan travelling).
    Disabled,
    /// A macro is running and press-to-stop is on.
    Stop,
    /// This button is the busy one and press-to-stop is off.
    IgnoreBusy,
    /// Enqueue the button's macro.
    Fire,
}

/// Classify a press from the button and click-policy flags.
pub fn overlay_press_kind(
    input_enabled: bool,
    press_stops: bool,
    running: bool,
    busy: bool,
) -> OverlayPressKind {
    if !input_enabled {
        OverlayPressKind::Disabled
    } else if press_stops && running {
        OverlayPressKind::Stop
    } else if busy {
        OverlayPressKind::IgnoreBusy
    } else {
        OverlayPressKind::Fire
    }
}

/// Action performed by a release over the pressed button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PressAction {
    Stop,
    Fire,
}

#[derive(Debug)]
struct Armed {
    id: String,
    action: PressAction,
    #[cfg_attr(
        all(target_os = "windows", not(test)),
        expect(
            dead_code,
            reason = "Win32 captures the mouse, so its releases are not lost"
        )
    )]
    at: Instant,
}

/// Press → release state for the left button.
#[derive(Debug, Default)]
pub struct PressMachine {
    armed: Option<Armed>,
}

impl PressMachine {
    /// Record a press on `id`. Stop and Fire arm; a later press replaces an
    /// earlier one. Returns whether the press armed.
    pub fn on_press(&mut self, id: &str, kind: OverlayPressKind, now: Instant) -> bool {
        let action = match kind {
            OverlayPressKind::Stop => PressAction::Stop,
            OverlayPressKind::Fire => PressAction::Fire,
            OverlayPressKind::Disabled | OverlayPressKind::IgnoreBusy => {
                self.armed = None;
                return false;
            }
        };
        self.armed = Some(Armed {
            id: id.to_string(),
            action,
            at: now,
        });
        true
    }

    /// Left release with `over` the button under the pointer. Returns the
    /// pressed button and its action when the release lands on it.
    pub fn on_release(&mut self, over: Option<&str>) -> Option<(String, PressAction)> {
        let armed = self.armed.take()?;
        (over == Some(armed.id.as_str())).then_some((armed.id, armed.action))
    }

    pub fn armed_id(&self) -> Option<&str> {
        self.armed.as_ref().map(|a| a.id.as_str())
    }

    /// How long the current press has been held.
    #[cfg_attr(
        all(target_os = "windows", not(test)),
        expect(
            dead_code,
            reason = "Win32 captures the mouse, so its releases are not lost"
        )
    )]
    pub fn held_for(&self, now: Instant) -> Option<Duration> {
        self.armed
            .as_ref()
            .map(|a| now.saturating_duration_since(a.at))
    }

    /// Drop the press when its button goes away.
    pub fn cancel(&mut self, id: &str) {
        if self.armed_id() == Some(id) {
            self.armed = None;
        }
    }
}

/// True when `macro_name` is the quick-access hub face token.
pub fn is_hub_face_token(name: &str) -> bool {
    name.trim() == sqyre_persist::QUICK_ACCESS_HUB_ID
}

/// Hub expand/collapse / dismiss should keep at most one queued press.
pub fn should_coalesce_hub_click(pending: &[String], macro_name: &str) -> bool {
    let hub_token = is_hub_face_token(macro_name)
        || macro_name.trim() == sqyre_persist::QUICK_ACCESS_HUB_DISMISS;
    hub_token && pending.iter().any(|n| n == macro_name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_press_kind_matches_click_policy() {
        use OverlayPressKind::*;
        assert_eq!(
            overlay_press_kind(true, true, true, true),
            Stop,
            "press-to-stop wins over busy"
        );
        assert_eq!(overlay_press_kind(true, false, true, true), IgnoreBusy);
        assert_eq!(overlay_press_kind(true, false, false, false), Fire);
        assert_eq!(
            overlay_press_kind(true, true, false, false),
            Fire,
            "press-to-stop does nothing while idle"
        );
        assert_eq!(overlay_press_kind(false, true, true, false), Disabled);
    }

    #[test]
    fn release_over_the_pressed_button_performs_the_press_decision() {
        let now = Instant::now();
        let mut m = PressMachine::default();
        assert!(m.on_press("a", OverlayPressKind::Fire, now));
        assert_eq!(
            m.on_release(Some("a")),
            Some(("a".into(), PressAction::Fire))
        );
        assert_eq!(m.on_release(Some("a")), None, "one release per press");

        assert!(m.on_press("a", OverlayPressKind::Stop, now));
        assert_eq!(
            m.on_release(Some("a")),
            Some(("a".into(), PressAction::Stop))
        );
    }

    #[test]
    fn release_elsewhere_cancels_the_press() {
        let now = Instant::now();
        let mut m = PressMachine::default();
        m.on_press("a", OverlayPressKind::Fire, now);
        assert_eq!(m.on_release(Some("b")), None);
        m.on_press("a", OverlayPressKind::Fire, now);
        assert_eq!(m.on_release(None), None);
        assert_eq!(m.armed_id(), None);
    }

    #[test]
    fn busy_and_disabled_presses_do_not_arm() {
        let now = Instant::now();
        let mut m = PressMachine::default();
        assert!(!m.on_press("a", OverlayPressKind::IgnoreBusy, now));
        assert!(!m.on_press("a", OverlayPressKind::Disabled, now));
        assert_eq!(m.on_release(Some("a")), None);
    }

    #[test]
    fn hiding_the_pressed_button_cancels_and_held_time_is_tracked() {
        let t0 = Instant::now();
        let mut m = PressMachine::default();
        m.on_press("a", OverlayPressKind::Fire, t0);
        assert_eq!(
            m.held_for(t0 + Duration::from_millis(300)),
            Some(Duration::from_millis(300))
        );
        m.cancel("b");
        assert_eq!(m.armed_id(), Some("a"));
        m.cancel("a");
        assert_eq!(m.on_release(Some("a")), None);
    }

    #[test]
    fn hub_click_coalesce_keeps_one() {
        let hub = sqyre_persist::QUICK_ACCESS_HUB_ID.to_string();
        assert!(should_coalesce_hub_click(std::slice::from_ref(&hub), &hub));
        assert!(!should_coalesce_hub_click(&[], &hub));
        assert!(!should_coalesce_hub_click(
            std::slice::from_ref(&hub),
            "other"
        ));
        let dismiss = sqyre_persist::QUICK_ACCESS_HUB_DISMISS.to_string();
        assert!(should_coalesce_hub_click(
            std::slice::from_ref(&dismiss),
            &dismiss
        ));
    }
}
