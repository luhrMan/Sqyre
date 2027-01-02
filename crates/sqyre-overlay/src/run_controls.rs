//! The buttons over every app that stop a run, or let a waiting one go on,
//! on a phone: it has no keys to do either with, and a run can have hold
//! of the screen.

use crate::host_common::free_way;
use crate::macro_overlay::button_face;
use crate::ButtonFace;
use sqyre_domain::OverlayButton;
use sqyre_persist::settings::OverlaySettings;
use sqyre_theme::Color;

/// Points across: what a finger hits without looking.
const SIZE: f64 = 44.0;
/// How opaque the dark disc is: the icon must show over any app.
const FILL: u8 = 220;
/// Points between the two.
const GAP: f32 = 10.0;

/// What a run is doing, as far as the controls show it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Idle,
    Running,
    /// At a Wait for its continue key.
    Waiting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunControl {
    Stop,
    Continue,
}

impl RunControl {
    pub const ALL: [Self; 2] = [Self::Stop, Self::Continue];

    /// The id of its window.
    pub fn id(self) -> &'static str {
        match self {
            Self::Stop => "run-control:stop",
            Self::Continue => "run-control:continue",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|control| control.id() == id)
    }

    /// What a screen reader calls it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Stop => "Stop macro",
            Self::Continue => "Continue macro",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Stop => "stop",
            Self::Continue => "play",
        }
    }

    fn shows(self, run: RunState) -> bool {
        match self {
            Self::Stop => run != RunState::Idle,
            Self::Continue => run == RunState::Waiting,
        }
    }
}

/// Where Stop is, as the share of the way it can go from the left edge to
/// the right and from the top to the bottom, so it stays on the screen
/// when that turns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopPlace {
    pub x: f64,
    pub y: f64,
}

/// How the controls are drawn, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunControls {
    pub place: StopPlace,
    /// What they are drawn in.
    pub accent: Color,
    /// Physical pixels to a point.
    pub ui_scale: f32,
}

impl RunControls {
    /// The controls the settings ask for, if any.
    pub fn wanted(settings: &OverlaySettings, accent: Color, ui_scale: f32) -> Option<Self> {
        settings.stop_button_during_runs.then_some(Self {
            place: StopPlace {
                x: settings.stop_button_x,
                y: settings.stop_button_y,
            },
            accent,
            ui_scale,
        })
    }

    /// The controls that show during `run` on a screen of `screen` pixels.
    pub fn shown(self, run: RunState, screen: (i32, i32)) -> Vec<(RunControl, ButtonFace)> {
        RunControl::ALL
            .into_iter()
            .filter(|control| control.shows(run))
            .map(|control| (control, self.face(control, screen)))
            .collect()
    }

    /// Where Stop goes when `control` is dropped with its corner at `to`:
    /// the two move as one.
    pub fn dropped(self, control: RunControl, to: (i32, i32), screen: (i32, i32)) -> StopPlace {
        let was = self.face(control, screen);
        let stop = self.face(RunControl::Stop, screen);
        let free = free_way(screen, (stop.w, stop.h));
        StopPlace {
            x: share(stop.x + to.0 - was.x, free.0),
            y: share(stop.y + to.1 - was.y, free.1),
        }
    }

    fn face(self, control: RunControl, screen: (i32, i32)) -> ButtonFace {
        let button = OverlayButton {
            icon: control.icon().to_string(),
            size: SIZE,
            corner_radius: SIZE / 2.0,
            bg_alpha: FILL,
            ..OverlayButton::default()
        };
        let face = button_face(&button, 0, 0, self.ui_scale, self.accent);
        let free = free_way(screen, (face.w, face.h));
        let x = along(self.place.x, free.0);
        let y = along(self.place.y, free.1);
        // Continue is on the side with more room.
        let step = face.w as i32 + (GAP * self.ui_scale).round() as i32;
        let aside = if x * 2 > free.0 { -step } else { step };
        let x = match control {
            RunControl::Stop => x,
            RunControl::Continue => x + aside,
        };
        ButtonFace { x, y, ..face }
    }
}

fn along(share: f64, free: i32) -> i32 {
    (share.clamp(0.0, 1.0) * f64::from(free)).round() as i32
}

fn share(at: i32, free: i32) -> f64 {
    if free == 0 {
        return 0.0;
    }
    (f64::from(at) / f64::from(free)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (i32, i32) = (1080, 2400);

    fn controls() -> RunControls {
        RunControls::wanted(&OverlaySettings::default(), sqyre_theme::BRAND_GOLD, 2.0)
            .expect("on by default")
    }

    fn shown(run: RunState) -> Vec<RunControl> {
        let shown = controls().shown(run, SCREEN);
        shown.into_iter().map(|(control, _)| control).collect()
    }

    #[test]
    fn stop_shows_during_a_run_and_continue_while_it_waits() {
        assert_eq!(shown(RunState::Idle), []);
        assert_eq!(shown(RunState::Running), [RunControl::Stop]);
        assert_eq!(
            shown(RunState::Waiting),
            [RunControl::Stop, RunControl::Continue]
        );
        let off = OverlaySettings {
            stop_button_during_runs: false,
            ..OverlaySettings::default()
        };
        assert_eq!(
            RunControls::wanted(&off, sqyre_theme::BRAND_GOLD, 2.0),
            None
        );
    }

    #[test]
    fn stop_starts_in_the_middle_of_the_right_edge_with_continue_inward() {
        let shown = controls().shown(RunState::Waiting, SCREEN);
        let (stop, go_on) = (shown[0].1, shown[1].1);
        assert_eq!(stop.x + stop.w as i32, SCREEN.0);
        assert_eq!(stop.y + stop.h as i32 / 2, SCREEN.1 / 2);
        assert_eq!(go_on.y, stop.y);
        assert!(go_on.x + (go_on.w as i32) < stop.x);
    }

    #[test]
    fn stop_stays_where_it_is_dropped_and_on_the_screen() {
        let mut controls = controls();
        controls.place = controls.dropped(RunControl::Stop, (100, 300), SCREEN);
        let face = controls.shown(RunState::Running, SCREEN)[0].1;
        assert_eq!((face.x, face.y), (100, 300));
        let turned = controls.shown(RunState::Running, (SCREEN.1, SCREEN.0))[0].1;
        assert!(turned.y + turned.h as i32 <= SCREEN.0);
        let past = controls.dropped(RunControl::Stop, (5000, -40), SCREEN);
        assert_eq!(past, StopPlace { x: 1.0, y: 0.0 });
    }

    #[test]
    fn dragging_continue_takes_stop_along() {
        let controls = controls();
        let before = controls.shown(RunState::Waiting, SCREEN);
        let (stop, go_on) = (before[0].1, before[1].1);
        let to = (go_on.x - 30, go_on.y + 50);
        let moved = RunControls {
            place: controls.dropped(RunControl::Continue, to, SCREEN),
            ..controls
        };
        let stop_now = moved.shown(RunState::Waiting, SCREEN)[0].1;
        assert_eq!((stop_now.x, stop_now.y), (stop.x - 30, stop.y + 50));
    }

    #[test]
    fn a_control_is_known_by_its_windows_id() {
        for control in RunControl::ALL {
            assert_eq!(RunControl::from_id(control.id()), Some(control));
        }
        assert_eq!(RunControl::from_id("General|Farm"), None);
    }
}
