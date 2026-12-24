//! What is captured for the selected macro: recorded keys, screen picks and
//! recorded actions (`recording-input.md`).

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::atomic::Ordering;

use crate::overlay::nearest_point;
use sqyre_bridges::Chord;
use sqyre_domain::{
    kind, Action, ActionKind, CoordRef, EntityName, EntityRef, NameKey, PointTarget,
};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::{Path, Segment};

use crate::field_path::{coord_target_at, key_field_at, set_coord_field, set_key_field};
use crate::macros::meta::macro_setting_segments;
use crate::surfaces::Surface;
use crate::view::summary::build_tree_rows;
use crate::{recorder, seed, SqyreApp};

/// Where a key recording goes when saved (`recording-input.md`):
/// back to the form field that started it (its walk segments
/// below that form), in the selected action's draft or the
/// macro meta draft.
#[derive(Clone)]
pub(crate) enum KeyRecordOrigin {
    Action(Vec<Segment>),
    Meta(Vec<Segment>),
}

/// An open key/hotkey record (`recording-input.md`): one prompt;
/// `chord` is the last pressed set (for single-key record, the
/// newest key only), kept while keys are released.
pub(crate) struct KeyRecord {
    pub(crate) origin: KeyRecordOrigin,
    pub(crate) single: bool,
    pub(crate) chord: Vec<sqyre_domain::Key>,
    pub(crate) prev_pressed: Vec<sqyre_domain::Key>,
}

/// A screen pick armed from a form field (`recording-input.md`):
/// the field's walk segments below the action form and its full
/// walk path (for error reports on the asking form).
pub(crate) struct ScreenPick {
    pub(crate) segments: Vec<Segment>,
    pub(crate) path: Path,
}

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
    /// Open the key recorder for the field at `path` (its last
    /// segment is the Record button's `record`): the action
    /// form's fields resolve in the action draft, the macro
    /// settings' in the meta draft (`recording-input.md`).
    /// Macro hotkeys suspend while it is open.
    pub(crate) fn open_key_record(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((_, field_path)) = segments.split_last() else {
            return;
        };
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        let resolved = if let Some(rest) = macro_setting_segments(field_path) {
            self.meta_draft
                .get()
                .and_then(|draft| key_field_at(&draft.value, rest))
                .map(|single| (KeyRecordOrigin::Meta(rest.to_vec()), single))
        } else if let Some(rest) = field_path.strip_prefix(form_prefix) {
            self.draft
                .get()
                .and_then(|draft| key_field_at(&draft.value.kind, rest))
                .map(|single| (KeyRecordOrigin::Action(rest.to_vec()), single))
        } else {
            None
        };
        let Some((origin, single)) = resolved else {
            return;
        };
        self.begin_key_record(origin, single);
    }

    /// Begin waiting on a chord for `origin` (see
    /// `open_key_record`): hotkeys suspend until it settles.
    pub(crate) fn begin_key_record(&mut self, origin: KeyRecordOrigin, single: bool) {
        // The Hotkey popup's recorder is opened from inside it.
        let from = match &origin {
            KeyRecordOrigin::Meta(_) => Some(Surface::TreePopup),
            KeyRecordOrigin::Action(_) => None,
        };
        self.opening(Surface::KeyRecorder, from);
        self.core.platform.bridges.chords.suspend();
        self.key_record = Some(KeyRecord {
            origin,
            single,
            chord: Vec::new(),
            prev_pressed: self.core.platform.bridges.chords.pressed_keys(),
        });
    }

    /// Cancel the open key record, if one is, and give the macro
    /// hotkeys back.
    pub(crate) fn cancel_key_record(&mut self) {
        if self.key_record.take().is_some() {
            self.core.platform.bridges.chords.resume();
        }
    }

    /// Save the open key record into its origin field
    /// (`recording-input.md`): hotkeys stay suspended until the
    /// saved chord is released (`poll_key_record`).
    pub(crate) fn save_key_record(&mut self) {
        let Some(record) = self.key_record.take() else {
            return;
        };
        if record.chord.is_empty() {
            self.core.platform.bridges.chords.resume();
            return;
        }
        match &record.origin {
            KeyRecordOrigin::Action(segments) => {
                if let Some(draft) = self.draft.get_mut() {
                    if set_key_field(&mut draft.value.kind, segments, &record.chord) {
                        self.draft.measure();
                    }
                }
            }
            KeyRecordOrigin::Meta(segments) => {
                if let Some(draft) = self.meta_draft.get_mut() {
                    if set_key_field(&mut draft.value, segments, &record.chord) {
                        self.meta_draft.measure();
                    }
                }
            }
        }
        self.record_release = Some(record.chord);
    }

    /// Track the open record's chord from the hook's pressed set
    /// and lift a saved record's suspend once its chord is
    /// released (`recording-input.md`). Runs every frame.
    pub(crate) fn poll_key_record(&mut self) {
        if let Some(record) = &mut self.key_record {
            let pressed = self.core.platform.bridges.chords.pressed_keys();
            if pressed != record.prev_pressed {
                if !pressed.is_empty() {
                    if record.single {
                        if let Some(newest) = pressed
                            .iter()
                            .find(|key| !record.prev_pressed.contains(key))
                        {
                            record.chord = vec![*newest];
                        }
                    } else {
                        record.chord = pressed.clone();
                    }
                }
                record.prev_pressed = pressed;
            }
        }
        if let Some(saved) = self.record_release.clone() {
            if self
                .core
                .platform
                .bridges
                .chords
                .released(&Chord::new(&saved))
            {
                self.record_release = None;
                self.core.platform.bridges.chords.resume();
            }
        }
    }

    /// Arm a screen pick for the coord/color field at `path`
    /// (its last segment is the pick button's `pick-screen`),
    /// in the selected action's form (`recording-input.md`):
    /// the grab takes the desktop until the pick finishes.
    /// Macro hotkeys suspend while it is armed.
    pub(crate) fn open_screen_pick(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((_, field_path)) = segments.split_last() else {
            return;
        };
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if !field_path.starts_with(form_prefix) {
            return;
        }
        let rest = field_path[form_prefix.len()..].to_vec();
        let target = self
            .draft
            .get()
            .and_then(|draft| coord_target_at(&draft.value.kind, &rest));
        let Some(target) = target else {
            return;
        };
        self.core.platform.bridges.chords.suspend();
        self.core.platform.bridges.screen_click.arm(target);
        self.screen_pick = Some(ScreenPick {
            segments: rest,
            path: path.clone(),
        });
    }

    /// A finished screen pick (`recording-input.md`): a point or
    /// area becomes a Temporary-program entity and goes into its
    /// field; a color sample is read at the picked spot, its
    /// failure reported on the asking form. Hotkeys resume.
    pub(crate) fn poll_screen_pick(&mut self) {
        if self.screen_pick.is_none() {
            return;
        }
        let Some(picked) = self.core.platform.bridges.screen_click.take() else {
            return;
        };
        let Some(pick) = self.screen_pick.take() else {
            return;
        };
        self.core.platform.bridges.chords.resume();
        use sqyre_bridges::Picked;
        match picked {
            Picked::Cancelled => {}
            Picked::Point { x, y } => {
                if let Some(wire) = self.create_temp_point(x, y) {
                    self.set_picked_coord(&pick, &wire);
                }
            }
            Picked::Area { rect, .. } => {
                if let Some(wire) = self.create_temp_area(rect) {
                    if pick.path == crate::data::tools::screen_cap_path() {
                        self.select_shot_area(&wire);
                    } else {
                        self.set_picked_coord(&pick, &wire);
                    }
                }
            }
            Picked::Color { x, y } => match self.sample_color(x, y) {
                Ok(rgb) => self.set_picked_coord(&pick, &rgb.to_string()),
                Err(error) => {
                    self.core.report.error(
                        pick.path.clone(),
                        format!("Could not sample the color: {error}"),
                    );
                }
            },
        }
    }

    fn set_picked_coord(&mut self, pick: &ScreenPick, wire: &str) {
        if let Some(draft) = self.draft.get_mut() {
            if set_coord_field(&mut draft.value.kind, &pick.segments, wire) {
                self.draft.measure();
            }
        }
    }

    /// The pixel at a picked spot, for a color sample.
    fn sample_color(&self, x: i32, y: i32) -> Result<sqyre_domain::Rgb, String> {
        let rect = sqyre_ports::DesktopRect::new(x, y, 1, 1);
        let capture = self
            .core
            .platform
            .adapters
            .capturer
            .capture(rect, sqyre_ports::Freshness::Fresh)
            .map_err(|error| error.to_string())?;
        capture
            .image
            .pixel(0, 0)
            .map(|[r, g, b]| sqyre_domain::Rgb::new(r, g, b))
            .ok_or_else(|| "the capture came back empty".to_string())
    }

    /// Create the Temporary program's next `RecNNN` point at a
    /// picked spot (monitor-relative, as the recorder's points
    /// are), returning its wire reference.
    fn create_temp_point(&mut self, x: i32, y: i32) -> Option<String> {
        use sqyre_domain::{MonitorSlot, ScalarValue};
        let library = self.core.library.handle.library().clone();
        let temp_id = library
            .programs()
            .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
        let temp_target = library.target::<kind::Program>(temp_id)?;
        let taken: std::collections::HashSet<String> = library
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .points
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let name = recorder::next_name(&taken);
        let monitors = self.core.platform.adapters.monitors.monitors();
        let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, x, y);
        let resolution = self
            .primary_resolution
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or(sqyre_domain::Resolution::new(
                std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
            ));
        let op = Op::create::<sqyre_domain::Point>(
            InProgram {
                program: temp_target,
                at: resolution,
                name: EntityName::<kind::Point>::new(name.clone()),
            },
            sqyre_domain::Point {
                monitor: MonitorSlot::new(
                    std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                        .expect("monitor index is positive"),
                ),
                x: ScalarValue::Int(i64::from(rel_x)),
                y: ScalarValue::Int(i64::from(rel_y)),
            },
        );
        if self.core.commit(vec![op], &Path::root()) {
            Some(format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
        } else {
            None
        }
    }

    /// Create the Temporary program's next `RecNNN` search area
    /// over a picked rectangle, returning its wire reference.
    fn create_temp_area(&mut self, rect: sqyre_ports::DesktopRect) -> Option<String> {
        use sqyre_domain::{MonitorSlot, ScalarValue};
        let library = self.core.library.handle.library().clone();
        let temp_id = library
            .programs()
            .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))?;
        let temp_target = library.target::<kind::Program>(temp_id)?;
        let taken: std::collections::HashSet<String> = library
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .search_areas
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let name = recorder::next_name(&taken);
        let monitors = self.core.platform.adapters.monitors.monitors();
        let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, rect.x, rect.y);
        let resolution = self
            .primary_resolution
            .or_else(|| monitors.first().and_then(|m| m.resolution()))
            .unwrap_or(sqyre_domain::Resolution::new(
                std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
            ));
        let area = sqyre_domain::SearchArea {
            monitor: MonitorSlot::new(
                std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                    .expect("monitor index is positive"),
            ),
            left_x: ScalarValue::Int(i64::from(rel_x)),
            top_y: ScalarValue::Int(i64::from(rel_y)),
            right_x: ScalarValue::Int(i64::from(rel_x + rect.w)),
            bottom_y: ScalarValue::Int(i64::from(rel_y + rect.h)),
            ..sqyre_domain::SearchArea::default()
        };
        let op = Op::create::<sqyre_domain::SearchArea>(
            InProgram {
                program: temp_target,
                at: resolution,
                name: EntityName::<kind::SearchArea>::new(name.clone()),
            },
            area,
        );
        if self.core.commit(vec![op], &Path::root()) {
            Some(format!("{}~{name}", sqyre_domain::TEMPORARY_PROGRAM))
        } else {
            None
        }
    }

    /// Absolute desktop pixels to the monitor-relative point the
    /// catalog stores, on the monitor holding it (else the nearest,
    /// clamped inside): the one conversion recorder points and
    /// screen picks share.
    fn monitor_relative(monitors: &[sqyre_ports::Monitor], x: i32, y: i32) -> (usize, i32, i32) {
        let (index, rect) = monitors
            .iter()
            .enumerate()
            .map(|(i, m)| (i, m.rect))
            .find(|(_, r)| x >= r.x && x < r.x + r.w.max(1) && y >= r.y && y < r.y + r.h.max(1))
            .unwrap_or_else(|| {
                monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.rect))
                    .min_by_key(|(_, r)| {
                        let dx = (x - r.x).max(r.x + r.w - x).max(0);
                        let dy = (y - r.y).max(r.y + r.h - y).max(0);
                        dx.abs() + dy.abs()
                    })
                    .unwrap_or((0, sqyre_ports::DesktopRect::new(0, 0, 1920, 1080)))
            });
        let rel_x = (x - rect.x).clamp(0, rect.w.max(1) - 1);
        let rel_y = (y - rect.y).clamp(0, rect.h.max(1) - 1);
        (index, rel_x, rel_y)
    }

    /// Start recording a macro, unless a run has the input.
    pub(crate) fn start_recording(&mut self) {
        if self.running.is_some() {
            let scope = self
                .selected_macro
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
        } else if self.selected_macro.is_none() {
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
        let ctx = self.place_ctx();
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

    /// The names of the Temporary program's points.
    fn temporary_points(&self) -> HashSet<String> {
        self.core
            .library
            .handle
            .library()
            .program(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .points
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default()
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
        let mut used_names = self.temporary_points();
        used_names.extend(typed.iter().map(|name| (*name).to_string()));
        recorder::events_to_actions(events, started, &thresholds, &used_names)
    }

    /// Insert a recording's actions at the selected place, with their
    /// Temporary points, as one commit. Whether it landed.
    fn insert_recorded(&mut self, recording: &PendingRecording) -> bool {
        use sqyre_domain::{MonitorSlot, ScalarValue};
        let Some(macro_id) = self.selected_macro else {
            return false;
        };
        let (actions, points) = match self.chosen_of(recording) {
            Ok(chosen) => chosen,
            Err(message) => {
                self.core.report.error(Path::macro_(macro_id), message);
                return false;
            }
        };
        let library = self.core.library.handle.library();
        let mut ops: Vec<Op> = Vec::new();
        if !points.is_empty() {
            let Some(temp_target) = library
                .programs()
                .id(&NameKey::of(sqyre_domain::TEMPORARY_PROGRAM))
                .and_then(|id| library.target::<kind::Program>(id))
            else {
                self.core.report.error(
                    Path::macro_(macro_id),
                    "The Temporary program is missing, so the recording was not inserted",
                );
                return false;
            };
            let monitors = self.core.platform.adapters.monitors.monitors();
            let resolution = self
                .primary_resolution
                .or_else(|| monitors.first().and_then(|m| m.resolution()))
                .unwrap_or(sqyre_domain::Resolution::new(
                    std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                    std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
                ));
            for point in &points {
                let (index, rel_x, rel_y) = Self::monitor_relative(&monitors, point.x, point.y);
                ops.push(Op::create::<sqyre_domain::Point>(
                    sqyre_persist::InProgram {
                        program: temp_target,
                        at: resolution,
                        name: EntityName::<kind::Point>::new(point.name.clone()),
                    },
                    sqyre_domain::Point {
                        monitor: MonitorSlot::new(
                            std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                                .expect("monitor index is positive"),
                        ),
                        x: ScalarValue::Int(i64::from(rel_x)),
                        y: ScalarValue::Int(i64::from(rel_y)),
                    },
                ));
            }
        }
        self.insert_actions(ops, actions)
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
        let mut taken: HashSet<NameKey> = self
            .temporary_points()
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
