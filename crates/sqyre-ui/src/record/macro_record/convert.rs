//! Recorded events → actions, temporary points, and clipboard export.

use super::{RecordThresholds, TempPoint};

use sqyre_domain::{
    Action, ActionKind, CoordinateRef, Macro, MouseButton, PressState, ScalarValue,
    GENERAL_PROGRAM, PROGRAM_DELIMITER, TEMPORARY_PROGRAM,
};
use sqyre_hotkeys::{MacroRecordEvent, RecordMouseButton};
use sqyre_persist::{ProgramCatalog, ProgramPoint};
use std::collections::HashSet;
use std::time::Instant;
use thiserror::Error;

pub(super) fn reset_temporary_program(
    catalog: &mut ProgramCatalog,
) -> Result<(), sqyre_persist::PersistError> {
    if catalog.get(TEMPORARY_PROGRAM).is_none() {
        catalog.create_program(TEMPORARY_PROGRAM)?;
    } else {
        catalog.clear_points(TEMPORARY_PROGRAM)?;
    }
    Ok(())
}

#[derive(Debug, Error)]
pub(super) enum ReplaceTemporaryPointsError {
    #[error(transparent)]
    Persist(#[from] sqyre_persist::PersistError),
    #[error("point name cannot be empty")]
    EmptyPointName,
}

/// Wipe [`TEMPORARY_PROGRAM`] and upsert checked points (full replace).
pub(super) fn replace_temporary_points(
    catalog: &mut ProgramCatalog,
    points: &[TempPoint],
) -> Result<usize, ReplaceTemporaryPointsError> {
    reset_temporary_program(catalog)?;
    let live = crate::data_editor::helpers::sync_live_monitor_rects(catalog);
    let mut n = 0;
    for pt in points.iter().filter(|p| p.save) {
        let name = pt.name.trim();
        if name.is_empty() {
            return Err(ReplaceTemporaryPointsError::EmptyPointName);
        }
        let (monitor, rx, ry) = sqyre_persist::absolute_point_to_relative(&live, pt.x, pt.y);
        catalog.upsert_entity(
            TEMPORARY_PROGRAM,
            ProgramPoint {
                name: name.to_string(),
                monitor,
                x: ScalarValue::Int(rx as i64),
                y: ScalarValue::Int(ry as i64),
            },
        )?;
        n += 1;
    }
    Ok(n)
}

pub(super) fn sync_move_refs_to_points(actions: &mut [Action], points: &mut [TempPoint]) {
    for action in actions {
        let ActionKind::Move { point, .. } = &mut action.kind else {
            continue;
        };
        let entity = point.name().to_string();
        let full = point.as_str().to_string();
        for pt in points.iter() {
            let matches = entity == pt.original_name
                || entity == pt.name.trim()
                || full == pt.original_name
                || pt.link_to.as_deref() == Some(full.as_str());
            if !matches {
                continue;
            }
            let target = pt
                .link_to
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| {
                    format!("{TEMPORARY_PROGRAM}{PROGRAM_DELIMITER}{}", pt.name.trim())
                });
            *point = CoordinateRef(target);
            break;
        }
    }
    for pt in points.iter_mut() {
        if let Some(link) = pt.link_to.as_deref() {
            pt.original_name = link.to_string();
        } else {
            pt.original_name = pt.name.trim().to_string();
        }
    }
}

pub(super) fn actions_to_clipboard(
    actions: &[Action],
) -> Result<Vec<serde_yaml::Mapping>, sqyre_serialize::SerializeError> {
    let mut maps = Vec::with_capacity(actions.len());
    for action in actions {
        let map = sqyre_serialize::action_to_map(action)?;
        sqyre_serialize::action_from_map(&map)?;
        maps.push(map);
    }
    Ok(maps)
}

pub(super) fn actions_to_yaml_text(
    actions: &[Action],
) -> Result<String, sqyre_serialize::SerializeError> {
    let mut docs = Vec::with_capacity(actions.len());
    for action in actions {
        let map = sqyre_serialize::action_to_map(action)?;
        let text = serde_yaml::to_string(&serde_yaml::Value::Mapping(map))
            .map_err(sqyre_serialize::SerializeError::Yaml)?;
        docs.push(text.trim().to_string());
    }
    Ok(docs.join("\n"))
}

pub(super) fn events_to_actions(
    events: &[MacroRecordEvent],
    started: Instant,
    catalog: &ProgramCatalog,
    t: &RecordThresholds,
) -> (Vec<Action>, Vec<TempPoint>) {
    let compressed = compress_events(events);
    let mut actions = Vec::new();
    let mut points = Vec::new();
    let mut used_names = existing_point_names(catalog);
    let mut last_t = started;
    let mut last_move: Option<(i32, i32)> = None;
    let mut pending_key: Option<(String, Instant)> = None;
    let mut pending_btn: Option<(RecordMouseButton, Instant)> = None;

    let flush_wait = |actions: &mut Vec<Action>, last_t: &mut Instant, at: Instant| {
        let ms = at.duration_since(*last_t).as_millis() as i64;
        if ms >= t.wait_ms {
            actions.push(Action::new(ActionKind::timed_wait(ScalarValue::Int(ms))));
        }
        *last_t = at;
    };

    let ensure_move = |actions: &mut Vec<Action>,
                       points: &mut Vec<TempPoint>,
                       used_names: &mut HashSet<String>,
                       last_move: &mut Option<(i32, i32)>,
                       last_t: &mut Instant,
                       x: i32,
                       y: i32,
                       at: Instant| {
        if *last_move == Some((x, y)) {
            return;
        }
        flush_wait(actions, last_t, at);
        let name = next_temp_point_name(used_names);
        used_names.insert(name.clone());
        points.push(TempPoint {
            original_name: name.clone(),
            name: name.clone(),
            x,
            y,
            save: true,
            link_to: None,
        });
        actions.push(Action::new(ActionKind::Move {
            point: CoordinateRef(format!("{TEMPORARY_PROGRAM}{PROGRAM_DELIMITER}{name}")),
            smooth: true,
            smooth_low: 0.05,
            smooth_high: 0.20,
            smooth_delay_ms: 1,
        }));
        *last_move = Some((x, y));
        *last_t = at;
    };

    for ev in &compressed {
        match ev {
            MacroRecordEvent::MouseMove { x, y, at } => {
                if last_move.is_none_or(|(lx, ly)| {
                    (x - lx).abs() >= t.move_min_px || (y - ly).abs() >= t.move_min_px
                }) {
                    ensure_move(
                        &mut actions,
                        &mut points,
                        &mut used_names,
                        &mut last_move,
                        &mut last_t,
                        *x,
                        *y,
                        *at,
                    );
                }
            }
            MacroRecordEvent::Button {
                button,
                pressed,
                x,
                y,
                at,
            } => {
                if *pressed {
                    if let Some((prev_btn, prev_at)) = pending_btn.take() {
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        actions.push(click_action(prev_btn, PressState::Down));
                        last_t = prev_at;
                    }
                    ensure_move(
                        &mut actions,
                        &mut points,
                        &mut used_names,
                        &mut last_move,
                        &mut last_t,
                        *x,
                        *y,
                        *at,
                    );
                    pending_btn = Some((*button, *at));
                } else if let Some((prev_btn, prev_at)) = pending_btn.take() {
                    if prev_btn == *button {
                        let held = at.duration_since(prev_at).as_millis();
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        if held <= t.tap_max_ms.max(0) as u128 {
                            actions.push(click_action(*button, PressState::Tap));
                        } else {
                            actions.push(click_action(*button, PressState::Down));
                            actions.push(click_action(*button, PressState::Up));
                        }
                        last_t = *at;
                    } else {
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        actions.push(click_action(prev_btn, PressState::Down));
                        flush_wait(&mut actions, &mut last_t, *at);
                        actions.push(click_action(*button, PressState::Up));
                        last_t = *at;
                    }
                } else {
                    flush_wait(&mut actions, &mut last_t, *at);
                    actions.push(click_action(*button, PressState::Up));
                    last_t = *at;
                }
            }
            MacroRecordEvent::Key { name, pressed, at } => {
                if *pressed {
                    if let Some((prev, _)) = pending_key.as_ref() {
                        if prev == name {
                            // Duplicate down (OS auto-repeat / dual sync) — keep hold.
                            continue;
                        }
                        let (prev, prev_at) = pending_key.take().expect("pending");
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        actions.push(key_action(&prev, PressState::Down));
                        last_t = prev_at;
                    }
                    pending_key = Some((name.clone(), *at));
                } else if let Some((prev, prev_at)) = pending_key.take() {
                    if prev == *name {
                        let held = at.duration_since(prev_at).as_millis();
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        if held <= t.tap_max_ms.max(0) as u128 {
                            actions.push(key_action(name, PressState::Tap));
                        } else {
                            actions.push(key_action(name, PressState::Down));
                            actions.push(key_action(name, PressState::Up));
                        }
                        last_t = *at;
                    } else {
                        flush_wait(&mut actions, &mut last_t, prev_at);
                        actions.push(key_action(&prev, PressState::Down));
                        flush_wait(&mut actions, &mut last_t, *at);
                        actions.push(key_action(name, PressState::Up));
                        last_t = *at;
                    }
                } else {
                    flush_wait(&mut actions, &mut last_t, *at);
                    actions.push(key_action(name, PressState::Up));
                    last_t = *at;
                }
            }
        }
    }

    if let Some((btn, at)) = pending_btn.take() {
        flush_wait(&mut actions, &mut last_t, at);
        actions.push(click_action(btn, PressState::Down));
    }
    if let Some((key, at)) = pending_key.take() {
        flush_wait(&mut actions, &mut last_t, at);
        actions.push(key_action(&key, PressState::Down));
    }

    (actions, points)
}

pub(super) fn compress_events(events: &[MacroRecordEvent]) -> Vec<MacroRecordEvent> {
    let mut out = Vec::new();
    let mut last_move: Option<(i32, i32)> = None;
    for ev in events {
        match ev {
            MacroRecordEvent::MouseMove { x, y, at } => {
                if last_move == Some((*x, *y)) {
                    continue;
                }
                if let Some(MacroRecordEvent::MouseMove { .. }) = out.last() {
                    out.pop();
                }
                last_move = Some((*x, *y));
                out.push(MacroRecordEvent::MouseMove {
                    x: *x,
                    y: *y,
                    at: *at,
                });
            }
            MacroRecordEvent::Key {
                name,
                pressed: true,
                ..
            } => {
                // Drop OS auto-repeat downs while this key is still held.
                let already_down = out.iter().rev().find_map(|e| match e {
                    MacroRecordEvent::Key {
                        name: n, pressed, ..
                    } if n == name => Some(*pressed),
                    _ => None,
                }) == Some(true);
                if already_down {
                    continue;
                }
                out.push(ev.clone());
            }
            other => {
                out.push(other.clone());
            }
        }
    }
    out
}

pub(super) fn existing_point_names(catalog: &ProgramCatalog) -> HashSet<String> {
    let mut names = HashSet::new();
    if let Some(prog) = catalog.get(TEMPORARY_PROGRAM) {
        for bucket in prog.points.values() {
            for name in bucket.keys() {
                names.insert(name.clone());
            }
        }
    }
    names
}

pub(super) struct NearbyPoint {
    /// Full `Program~Name` coordinate ref.
    pub(super) coord_ref: String,
    /// Catalog point key / name for the TempPoint name field.
    pub(super) name: String,
    /// UI label, e.g. `General~Rec001` or just the name when in General.
    pub(super) display: String,
    pub(super) dist: i32,
}

/// Nearest saved catalog point within `snap_px` (Chebyshev), if any.
pub(super) fn nearby_saved_point(
    catalog: &ProgramCatalog,
    pt: &TempPoint,
    snap_px: i32,
) -> Option<NearbyPoint> {
    let empty = Macro::new("", 0, vec![]);
    let mut best: Option<NearbyPoint> = None;
    for prog in catalog.program_names() {
        if prog == TEMPORARY_PROGRAM {
            continue;
        }
        let Some(pdata) = catalog.get(prog) else {
            continue;
        };
        let Some(bucket) = pdata.listed::<ProgramPoint>(catalog.resolution_key()) else {
            continue;
        };
        for (key, saved) in bucket {
            let display_name = crate::model::entity_label(&saved.name, key);
            let coord = format!("{prog}{PROGRAM_DELIMITER}{key}");
            let Ok((sx, sy)) = catalog.resolve_point(&CoordinateRef(coord.clone()), &empty) else {
                continue;
            };
            let dist = (sx - pt.x).abs().max((sy - pt.y).abs());
            if dist > snap_px {
                continue;
            }
            let better = best
                .as_ref()
                .is_none_or(|b| dist < b.dist || (dist == b.dist && coord < b.coord_ref));
            if better {
                let display = if prog == GENERAL_PROGRAM {
                    display_name.to_string()
                } else {
                    format!("{prog}{PROGRAM_DELIMITER}{display_name}")
                };
                best = Some(NearbyPoint {
                    coord_ref: coord,
                    name: key.clone(),
                    display,
                    dist,
                });
            }
        }
    }
    best
}

pub(super) fn next_temp_point_name(used: &HashSet<String>) -> String {
    for i in 1..10_000 {
        let name = format!("Rec{i:03}");
        if !used.contains(&name) {
            return name;
        }
    }
    format!("Rec{}", used.len() + 1)
}

pub(super) fn click_action(button: RecordMouseButton, state: PressState) -> Action {
    Action::new(ActionKind::Click {
        button: match button {
            RecordMouseButton::Left => MouseButton::Left,
            RecordMouseButton::Right => MouseButton::Right,
            RecordMouseButton::Middle => MouseButton::Middle,
        },
        state,
    })
}

pub(super) fn key_action(key: &str, state: PressState) -> Action {
    Action::new(ActionKind::Key {
        key: key.to_string(),
        state,
    })
}

/// Move points that would be created from the live event stream (same distance
/// rules as [`events_to_actions`]), for on-screen crosshairs while recording.
pub(super) fn live_record_points(
    events: &[MacroRecordEvent],
    t: &RecordThresholds,
) -> Vec<TempPoint> {
    let compressed = compress_events(events);
    let mut out = Vec::new();
    let mut last_move: Option<(i32, i32)> = None;
    let push = |out: &mut Vec<TempPoint>, last_move: &mut Option<(i32, i32)>, x: i32, y: i32| {
        if *last_move == Some((x, y)) {
            return;
        }
        let name = format!("Rec{:03}", out.len() + 1);
        out.push(TempPoint {
            original_name: name.clone(),
            name,
            x,
            y,
            save: true,
            link_to: None,
        });
        *last_move = Some((x, y));
    };
    for ev in &compressed {
        match ev {
            MacroRecordEvent::MouseMove { x, y, .. }
                if last_move.is_none_or(|(lx, ly)| {
                    (x - lx).abs() >= t.move_min_px || (y - ly).abs() >= t.move_min_px
                }) =>
            {
                push(&mut out, &mut last_move, *x, *y);
            }
            MacroRecordEvent::Button {
                x,
                y,
                pressed: true,
                ..
            } => {
                push(&mut out, &mut last_move, *x, *y);
            }
            _ => {}
        }
    }
    out
}
