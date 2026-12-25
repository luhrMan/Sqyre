//! Recording what the user does into actions, and reviewing them before
//! they are added (`recording-input.md`).

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use sqyre_domain::{kind, Action, ActionKind, CoordRef, EntityRef, NameKey, PointTarget};
use sqyre_persist::Op;
use sqyre_ui::Path;

use super::temporary::{self, monitor_point};
use crate::placement::{nearest_point, PlaceCtx};
use crate::surfaces::Surface;
use crate::view::summary::build_tree_rows;
use crate::{recorder, seed, SqyreApp};

/// A finished recording waiting for its answer.
pub(crate) struct PendingRecording {
    started: std::time::Instant,
    /// Made into actions again when added: their Temporary points
    /// take names that are free then, not when the prompt opened.
    events: Vec<sqyre_bridges::RecordEvent>,
    /// What the prompt asks.
    pub(crate) message: String,
    pub(crate) review: Review,
}

/// What is chosen of a recording before it is added.
pub struct Review {
    /// The actions, in order.
    pub(crate) actions: Vec<ReviewedAction>,
    /// The points they move to, in order: one for each Move.
    pub(crate) points: Vec<ReviewedPoint>,
}

pub struct ReviewedAction {
    pub(crate) label: String,
    /// Whether it is added.
    pub(crate) keep: bool,
}

pub struct ReviewedPoint {
    /// The name it was given here.
    offered: String,
    pub(crate) name: String,
    pub(crate) near: Option<NearPoint>,
}

/// A saved point close to a recorded one.
pub struct NearPoint {
    point: EntityRef<kind::Point>,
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

    fn saved_one(&self) -> Option<&EntityRef<kind::Point>> {
        self.near
            .as_ref()
            .filter(|near| near.used)
            .map(|near| &near.point)
    }
}

impl SqyreApp {
    /// Start recording a macro, unless a run has the input.
    pub(crate) fn start_recording(&mut self) {
        if self.run.is_running() {
            let scope = self
                .macros
                .selected()
                .map(Path::macro_)
                .unwrap_or_else(Path::root);
            self.core.report.error(scope, "Stop the run to record");
        } else if seed::ensure_temporary_program(
            &mut self.core.library.handle,
            &mut self.core.library.live_filters,
        )
        .is_ok()
            && self.has_hooks()
        {
            self.opening(Surface::Recording, None);
            let bridges = &self.core.platform.bridges;
            bridges.recording.arm_over(bridges.chords.pressed_keys());
        }
    }

    /// The desktop's record shortcut: it starts a recording only where one
    /// has a macro to go to, and never over one still waiting for Add.
    pub(crate) fn drain_record_request(&mut self) {
        if !self.record_request.swap(false, Ordering::SeqCst) {
            return;
        }
        if self.pending_recording.is_some() {
            self.core
                .report
                .error(Path::root(), "Add or cancel the last recording first");
        } else if self.macros.selected().is_none() {
            self.core
                .report
                .error(Path::root(), "Select a macro to record into");
        } else {
            self.start_recording();
        }
    }

    /// Ask whether to add a finished recording, listing the actions it
    /// made.
    pub(crate) fn ask_recorded(
        &mut self,
        started: std::time::Instant,
        events: Vec<sqyre_bridges::RecordEvent>,
    ) {
        let (actions, points) = self.recorded_actions(started, &events, &[]);
        if actions.is_empty() {
            return;
        }
        let count = actions.len();
        let noun = if count == 1 { "action" } else { "actions" };
        let message = format!("Add {count} recorded {noun}?");
        let actions = actions
            .iter()
            .flat_map(build_tree_rows)
            .map(|row| ReviewedAction {
                label: format!("{} {}", row.label, row.pills.join(" ")),
                keep: true,
            })
            .collect();
        let review = Review {
            actions,
            points: self.reviewed_points(points),
        };
        self.opening(Surface::Recorded, None);
        self.pending_recording = Some(PendingRecording {
            started,
            events,
            message,
            review,
        });
    }

    fn reviewed_points(&self, points: Vec<recorder::TempPoint>) -> Vec<ReviewedPoint> {
        let library = self.core.library.handle.library();
        let within = sqyre_persist::settings::bounds::RECORD_SNAP_POINT_PX
            .clamp(self.core.settings.value.runtime.record_snap_point_px);
        let ctx = PlaceCtx::now(&self.core);
        points
            .into_iter()
            .map(|point| {
                let near = nearest_point(library, (point.x, point.y), within, &ctx);
                ReviewedPoint {
                    near: near.map(|(point, off)| NearPoint {
                        label: format!(
                            "Use {} in {} ({off} px away)",
                            point.name.as_str(),
                            point.program.as_str()
                        ),
                        point,
                        used: false,
                    }),
                    offered: point.name.clone(),
                    name: point.name,
                }
            })
            .collect()
    }

    /// Add the recording that was asked about. One that could not be
    /// added is still there to add.
    pub(crate) fn add_recorded(&mut self) {
        if self.refused_by_run(Path::root(), "add the recording") {
            return;
        }
        if let Some(recording) = self.pending_recording.take() {
            if !self.insert_recorded(&recording) {
                self.pending_recording = Some(recording);
            }
        }
    }

    /// The actions a recording's events make, and the Temporary points
    /// they name: none of the `typed` names, which others have.
    fn recorded_actions(
        &self,
        started: std::time::Instant,
        events: &[sqyre_bridges::RecordEvent],
        typed: &[&str],
    ) -> (Vec<Action>, Vec<recorder::TempPoint>) {
        let thresholds = recorder::Thresholds {
            wait_ms: i64::from(self.core.settings.value.runtime.record_wait_threshold_ms),
            move_min_px: self.core.settings.value.runtime.record_move_min_distance,
            tap_max_ms: i64::from(self.core.settings.value.runtime.record_tap_max_ms),
        };
        let mut used_names = temporary::names(self.core.library.handle.library(), |at| &at.points);
        used_names.extend(typed.iter().map(|name| (*name).to_string()));
        recorder::events_to_actions(events, started, &thresholds, &used_names)
    }

    /// Insert a recording's actions at the selected place, with their
    /// Temporary points, as one commit. Whether it landed.
    fn insert_recorded(&mut self, recording: &PendingRecording) -> bool {
        let Some(macro_id) = self.macros.selected() else {
            return false;
        };
        let (actions, points) = match self.chosen_of(recording) {
            Ok(chosen) => chosen,
            Err(message) => {
                self.core.report.error(Path::macro_(macro_id), message);
                return false;
            }
        };
        let monitors = self.core.platform.adapters.monitors.monitors();
        let created = points.iter().map(|point| {
            let library = self.core.library.handle.library();
            let at = temporary::place(library, self.primary_resolution, &monitors, &point.name)?;
            Some(Op::create(at, monitor_point(&monitors, point.x, point.y)))
        });
        let Some(ops) = created.collect::<Option<Vec<Op>>>() else {
            self.core.report.error(
                Path::macro_(macro_id),
                "The Temporary program is missing, so the recording was not inserted",
            );
            return false;
        };
        self.macros.insert_actions(&mut self.core, ops, actions)
    }

    /// The actions and new points the review leaves of a recording; why
    /// not, when it cannot be added as it is.
    fn chosen_of(
        &self,
        recording: &PendingRecording,
    ) -> Result<(Vec<Action>, Vec<recorder::TempPoint>), String> {
        let review = &recording.review;
        let typed: Vec<&str> = review
            .points
            .iter()
            .filter_map(ReviewedPoint::typed)
            .collect();
        let (actions, points) = self.recorded_actions(recording.started, &recording.events, &typed);
        let library = self.core.library.handle.library();
        let mut taken: HashSet<NameKey> = temporary::names(library, |at| &at.points)
            .iter()
            .map(|name| NameKey::of(name))
            .collect();
        let mut kept = Vec::new();
        let mut made = Vec::new();
        let mut moves = points.into_iter().zip(&review.points);
        for (mut action, reviewed) in actions.into_iter().zip(&review.actions) {
            // Each Move has a point of its own, in the same order.
            if let ActionKind::Move(to) = &mut action.kind {
                let Some((mut point, chosen)) = moves.next() else {
                    return Err("The recording's points do not fit its moves".into());
                };
                if !reviewed.keep {
                    continue;
                }
                if let Some(saved) = chosen.saved_one() {
                    to.point = CoordRef::Entity(PointTarget::Point(saved.clone()));
                } else {
                    if let Some(name) = chosen.typed() {
                        point.name = name.to_string();
                        to.point = CoordRef::Entity(PointTarget::Point(EntityRef::new(
                            sqyre_domain::TEMPORARY_PROGRAM,
                            name,
                        )));
                    }
                    if !taken.insert(NameKey::of(&point.name)) {
                        let name = &point.name;
                        return Err(format!("There is already a Temporary point named {name}"));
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
