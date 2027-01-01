//! A recording made into actions, reviewed before they are added (`recording-input.md`).

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_bridges::RecordEvent;
use sqyre_domain::{
    kind, Action, ActionKind, CoordRef, EntityRef, LogType, MousePath, NameKey, PointTarget,
};
use sqyre_persist::Op;
use sqyre_ui::PlaceRef;

use super::temporary::{self, monitor_point};
use crate::core::Core;
use crate::placement::{nearest_point, PlaceCtx};
use crate::recorder;
use crate::view::summary::build_tree_rows;

/// The last recording, while it waits for its answer.
#[derive(Default)]
pub(super) struct Recorded {
    pending: Option<Pending>,
}

/// A finished recording waiting for its answer.
struct Pending {
    started: std::time::Instant,
    /// Made into actions again when added: their Temporary places
    /// take names that are free then, not when the prompt opened.
    events: Vec<RecordEvent>,
    /// What the prompt asks.
    message: String,
    review: Review,
}

/// What is added of a recording.
pub(super) struct Chosen {
    /// What makes the Temporary points and mouse paths the actions name.
    pub(super) places: Vec<Op>,
    pub(super) actions: Vec<Action>,
}

/// What is chosen of a recording before it is added.
pub struct Review {
    /// The actions, in order.
    pub(crate) actions: Vec<ReviewedAction>,
    /// The places they name, in order: one for each Move and Follow Path.
    pub(crate) points: Vec<ReviewedPoint>,
}

pub struct ReviewedAction {
    pub(crate) label: String,
    /// Whether it is added.
    pub(crate) keep: bool,
    /// Which of the review's points it has, for a Move or Follow Path.
    pub(crate) point: Option<usize>,
}

/// The point a Move goes to, or a Follow Path starts at.
pub struct ReviewedPoint {
    /// The name it was given here.
    offered: String,
    pub(crate) name: String,
    /// Where it was recorded.
    pub(crate) place: PlaceRef,
    /// A mouse path goes on from it, and has its name too.
    pub(crate) is_path: bool,
    /// For a Move only: a path moved to start elsewhere would end elsewhere.
    pub(crate) near: Option<NearPoint>,
}

/// A saved point close to a recorded one.
pub struct NearPoint {
    point: CoordRef<kind::Point>,
    pub(crate) label: String,
    /// Whether the Move goes there and no new point is made.
    pub(crate) used: bool,
}

impl ReviewedPoint {
    /// The name typed for it, when one was.
    fn typed(&self) -> Option<&str> {
        let name = self.name.trim();
        (!name.is_empty() && name != self.offered).then_some(name)
    }

    /// The saved point its Move goes to instead, when that is chosen.
    fn saved_one(&self) -> Option<&NearPoint> {
        self.near.as_ref().filter(|near| near.used)
    }

    /// Where its Move goes, as chosen now.
    pub(crate) fn goes_to(&self) -> PlaceRef {
        let saved = self.saved_one().map(NearPoint::place);
        saved.unwrap_or_else(|| self.place.clone())
    }
}

impl NearPoint {
    pub(crate) fn place(&self) -> PlaceRef {
        PlaceRef::Point(self.point.clone())
    }
}

impl Recorded {
    /// Ask whether to add a finished recording, listing the actions it
    /// made. Whether it made any to ask about.
    pub(super) fn ask(
        &mut self,
        core: &Core,
        started: std::time::Instant,
        events: Vec<RecordEvent>,
    ) -> bool {
        let (actions, points) = recorded_actions(core, started, &events, &[]);
        if actions.is_empty() {
            return false;
        }
        sqyre_ports::diag::note(
            LogType::Application,
            &format!("recording: {}", recorder::sampling(&events)),
        );
        let count = actions.len();
        let noun = if count == 1 { "action" } else { "actions" };
        let message = format!("Add {count} recorded {noun}?");
        // Each has a point of its own, in the same order.
        let mut moved_to = 0..points.len();
        let actions = actions
            .iter()
            .flat_map(build_tree_rows)
            .zip(&actions)
            .map(|(row, action)| ReviewedAction {
                label: format!("{} {}", row.label, row.pills.join(" ")),
                keep: true,
                point: matches!(action.kind, ActionKind::Move(_) | ActionKind::FollowPath(_))
                    .then(|| moved_to.next())
                    .flatten(),
            })
            .collect();
        let review = Review {
            actions,
            points: reviewed_points(core, points),
        };
        self.pending = Some(Pending {
            started,
            events,
            message,
            review,
        });
        true
    }

    /// Whether a recording waits for its answer.
    pub(super) fn asks(&self) -> bool {
        self.pending.is_some()
    }

    /// Drop the recording that was asked about.
    pub(super) fn drop_recording(&mut self) {
        self.pending = None;
    }

    /// What to add of the recording that was asked about; why not, when it
    /// cannot be added as it is.
    pub(super) fn chosen(&self, core: &Core) -> Option<Result<Chosen, String>> {
        let pending = self.pending.as_ref();
        pending.map(|pending| pending.chosen_ops(core))
    }

    pub(super) fn view(&mut self) -> Option<(&str, &mut Review)> {
        let pending = self.pending.as_mut()?;
        Some((pending.message.as_str(), &mut pending.review))
    }
}

impl Pending {
    fn chosen_ops(&self, core: &Core) -> Result<Chosen, String> {
        let (actions, recorded) = self.chosen(core)?;
        let monitors = core.platform.adapters.monitors.monitors();
        let mut places = Vec::new();
        for place in recorded {
            let missing = "The Temporary program is missing, so the recording was not inserted";
            let at = temporary::place(&core.library, &monitors, &place.name).ok_or(missing)?;
            places.push(Op::create(at, monitor_point(&monitors, place.x, place.y)));
            if let Some(steps) = place.steps {
                let at = temporary::path_place(&core.library, &place.name).ok_or(missing)?;
                places.push(Op::create(at, MousePath { track: Ok(steps) }));
            }
        }
        Ok(Chosen { places, actions })
    }

    /// The actions and new places the review leaves of a recording; why
    /// not, when it cannot be added as it is.
    fn chosen(&self, core: &Core) -> Result<(Vec<Action>, Vec<recorder::TempPlace>), String> {
        let review = &self.review;
        let typed: Vec<&str> = review
            .points
            .iter()
            .filter_map(ReviewedPoint::typed)
            .collect();
        let (actions, points) = recorded_actions(core, self.started, &self.events, &typed);
        let library = core.library.handle.library();
        let mut taken: HashSet<NameKey> = temporary::recorded_names(library)
            .iter()
            .map(|name| NameKey::of(name))
            .collect();
        let mut kept = Vec::new();
        let mut made = Vec::new();
        let mut places = points.into_iter().zip(&review.points);
        for (mut action, reviewed) in actions.into_iter().zip(&review.actions) {
            // Each has a point of its own, in the same order.
            let named = if let ActionKind::Move(to) = &mut action.kind {
                Some((&mut to.point, None))
            } else if let ActionKind::FollowPath(follow) = &mut action.kind {
                Some((&mut follow.start, Some(&mut follow.path)))
            } else {
                None
            };
            if let Some((to, path)) = named {
                let Some((mut point, chosen)) = places.next() else {
                    return Err("The recording's points do not fit its moves".into());
                };
                if !reviewed.keep {
                    continue;
                }
                if let Some(saved) = chosen.saved_one() {
                    *to = saved.point.clone();
                } else {
                    if let Some(name) = chosen.typed() {
                        point.name = name.to_string();
                        let program = sqyre_domain::TEMPORARY_PROGRAM;
                        *to = CoordRef::Entity(PointTarget::Point(EntityRef::new(program, name)));
                        if let Some(path) = path {
                            *path = CoordRef::Entity(EntityRef::new(program, name));
                        }
                    }
                    if !taken.insert(NameKey::of(&point.name)) {
                        let name = &point.name;
                        return Err(format!(
                            "There is already a Temporary point or mouse path named {name}"
                        ));
                    }
                    made.push(point);
                }
            }
            if reviewed.keep {
                kept.push(action);
            }
        }
        if kept.is_empty() {
            return Err("No recorded action is checked".into());
        }
        Ok((kept, made))
    }
}

fn reviewed_points(core: &Core, points: Vec<recorder::TempPlace>) -> Vec<ReviewedPoint> {
    let library = core.library.handle.library();
    let within = sqyre_persist::settings::bounds::RECORD_SNAP_POINT_PX
        .clamp(core.settings.value.runtime.record_snap_point_px);
    let ctx = PlaceCtx::now(core);
    points
        .into_iter()
        .map(|point| {
            let is_path = point.steps.is_some();
            let near = (!is_path)
                .then(|| nearest_point(library, (point.x, point.y), within, &ctx))
                .flatten();
            ReviewedPoint {
                near: near.map(|(point, off)| NearPoint {
                    label: format!(
                        "Use {} in {} ({off} px away)",
                        point.name.as_str(),
                        point.program.as_str()
                    ),
                    point: CoordRef::Entity(PointTarget::Point(point)),
                    used: false,
                }),
                place: PlaceRef::Spot(temporary::spot(&ctx, point.x, point.y)),
                is_path,
                offered: point.name.clone(),
                name: point.name,
            }
        })
        .collect()
}

/// The actions a recording's events make, and the Temporary places
/// they name: none of the `typed` names, which others have.
fn recorded_actions(
    core: &Core,
    started: std::time::Instant,
    events: &[RecordEvent],
    typed: &[&str],
) -> (Vec<Action>, Vec<recorder::TempPlace>) {
    let thresholds = recorder::Thresholds {
        wait_ms: i64::from(core.settings.value.runtime.record_wait_threshold_ms),
        move_min_px: core.settings.value.runtime.record_move_min_distance,
        tap_max_ms: i64::from(core.settings.value.runtime.record_tap_max_ms),
    };
    let mut used_names = temporary::recorded_names(core.library.handle.library());
    used_names.extend(typed.iter().map(|name| (*name).to_string()));
    recorder::events_to_actions(events, started, &thresholds, &used_names)
}
