//! The shared wait → repeat → single-shot shell, driven by scripted attempts.
//!
//! Image Search, OCR and Find Pixel all run through [`run_detection_shell`]
//! and [`apply_detection_hits`]; their own tests cover only how each kind
//! captures and what a hit writes.

use super::*;
use crate::search::common::{apply_detection_hits, run_detection_shell, DetectionPass};
use sqyre_ports::AutomationBackend;
use std::sync::atomic::AtomicBool;

/// Child run on a hit.
const THEN_MS: i64 = 7;
/// Else run on a miss.
const ELSE_MS: i64 = 8;
/// Wait / repeat poll interval (distinct from the child waits).
const POLL_MS: i32 = 5;

/// What one scripted shell run did.
struct ShellRun {
    /// `fresh` per attempt, in order.
    fresh: Vec<bool>,
    passes: Vec<DetectionPass>,
    lines: Vec<String>,
    macro_: Macro,
    result: crate::error::Result<()>,
}

/// Run the shell with a then and an else child; attempt `i` finds
/// `hits(i)` hits.
fn run_shell(
    backend: &mut dyn AutomationBackend,
    stop: Option<&AtomicBool>,
    wait: WaitTilFoundConfig,
    mut hits: impl FnMut(usize) -> usize,
) -> ShellRun {
    let logger = SharedActionLog::new();
    let id = ActionId::new();
    let branch = detection_branch(
        Some(THEN_MS),
        Some(ELSE_MS),
        wait,
        coords_xy("foundX", "foundY"),
    );
    let area = CoordinateRef::default();
    let targets = ["target".to_owned()];
    let mut macro_ = fast_macro_of(vec![]);
    let mut fresh = Vec::new();
    let mut passes = Vec::new();
    let result = {
        let mut exec = crate::run::Executor::new(backend);
        exec.deps.logger = Some(&logger);
        exec.deps.stop_flag = stop;
        let ctx = DetectionCtx::new(
            id,
            "Shell",
            &area,
            &targets,
            &branch,
            crate::run::run_children,
        );
        run_detection_shell(
            &mut exec,
            &mut macro_,
            &ctx,
            |_, _, is_fresh| {
                let attempt = fresh.len();
                fresh.push(is_fresh);
                Ok((0..hits(attempt))
                    .map(|i| named("target", 10 + 40 * i as i32, 20, 0, 0))
                    .collect::<Vec<_>>())
            },
            |found| !found.is_empty(),
            |exec, macro_, found, pass| {
                passes.push(pass);
                apply_detection_hits(exec, &ctx, found, macro_, pass)
            },
        )
    };
    ShellRun {
        fresh,
        passes,
        lines: lines_for(&logger.entries_for(id)),
        macro_,
        result,
    }
}

/// `script[i]` hits on attempt `i`; the last entry repeats.
fn script(script: &[usize]) -> impl FnMut(usize) -> usize + '_ {
    |i| script[i.min(script.len() - 1)]
}

#[test]
fn one_shot_hit_runs_then_per_hit_and_miss_runs_else() {
    let mut backend = RecordingBackend::default();
    let run = run_shell(&mut backend, None, Default::default(), script(&[2]));
    run.result.unwrap();
    assert_eq!(run.fresh, [false], "a one-shot reuses the cached frame");
    assert_eq!(run.passes, [DetectionPass::Final]);
    assert_eq!(count_sleeps(&backend, THEN_MS), 2, "then runs per hit");
    assert_did_not_sleep(&backend, ELSE_MS);
    assert_eq!(
        run.macro_.variables.get("foundX").map(|v| v.as_display()),
        Some("10".into()),
        "coords end on the first hit"
    );

    let mut backend = RecordingBackend::default();
    let run = run_shell(&mut backend, None, Default::default(), script(&[0]));
    run.result.unwrap();
    assert_eq!(count_sleeps(&backend, ELSE_MS), 1);
    assert_did_not_sleep(&backend, THEN_MS);
    assert!(run.macro_.variables.get("foundX").is_none());
}

#[test]
fn wait_until_found_retries_fresh_then_runs_then() {
    let mut backend = RecordingBackend::default();
    let run = run_shell(
        &mut backend,
        None,
        wait_until_found(5, POLL_MS),
        script(&[0, 0, 1]),
    );
    run.result.unwrap();
    assert_eq!(run.fresh, [false, true, true], "retries capture fresh");
    assert_eq!(count_sleeps(&backend, THEN_MS), 1);
    assert_did_not_sleep(&backend, ELSE_MS);
    let intents = run
        .lines
        .iter()
        .filter(|l| l.contains("Shell: waiting up to 5s until found"))
        .count();
    assert_eq!(intents, 1, "wait intent logs once: {:?}", run.lines);
}

/// When the wait runs out, one last fresh search decides the branch.
#[test]
fn wait_until_found_searches_once_more_on_timeout() {
    // A window of 100 ms or less is one sleep, then that last search.
    let mut backend = RecordingBackend::default();
    let run = run_shell(
        &mut backend,
        None,
        wait_until_found(0.05, 30),
        script(&[0, 1]),
    );
    run.result.unwrap();
    assert_eq!(run.fresh, [false, true]);
    assert_eq!(run.passes, [DetectionPass::Final]);
    assert_eq!(count_sleeps(&backend, THEN_MS), 1);

    // A longer window polls until the deadline; the last search still runs
    // fresh and, missing, runs else. (Poll sleeps take every chunk size, so
    // read the branch from the coords, not the child's sleep.)
    let mut backend = RecordingBackend::default();
    let run = run_shell(&mut backend, None, wait_until_found(0.15, 30), script(&[0]));
    run.result.unwrap();
    assert!(run.fresh.len() >= 2, "{:?}", run.fresh);
    assert_eq!(run.fresh.last(), Some(&true));
    assert_eq!(run.passes, [DetectionPass::Final]);
    assert!(run.macro_.variables.get("foundX").is_none());
}

#[test]
fn wait_until_found_stops_when_flag_set() {
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let mut backend = StopAfterSleeps::new(std::sync::Arc::clone(&stop), 1);
    let run = run_shell(
        &mut backend,
        Some(stop.as_ref()),
        wait_until_found(30, 50),
        script(&[0]),
    );
    assert!(run.result.is_err(), "stop ends the shell");
    assert!(run.passes.is_empty(), "no branch runs after a stop");
    assert!(!backend.inner.has(&format!("sleep:{THEN_MS}")));
    assert!(!backend.inner.has(&format!("sleep:{ELSE_MS}")));
}

#[test]
fn wait_while_found_waits_until_gone_then_runs_else() {
    let mut backend = RecordingBackend::default();
    let run = run_shell(
        &mut backend,
        None,
        wait_while_found(5, POLL_MS),
        script(&[1, 1, 0]),
    );
    run.result.unwrap();
    assert_eq!(run.fresh, [false, true, true]);
    assert_eq!(count_sleeps(&backend, ELSE_MS), 1);
    assert_did_not_sleep(&backend, THEN_MS);
}

#[test]
fn repeat_while_found_runs_then_until_a_miss_or_the_cap() {
    let mut backend = RecordingBackend::default();
    let run = run_shell(
        &mut backend,
        None,
        while_found(POLL_MS, 5),
        script(&[1, 1, 0]),
    );
    run.result.unwrap();
    assert_eq!(run.fresh, [false, true, true]);
    assert_eq!(count_sleeps(&backend, THEN_MS), 2);
    assert_eq!(
        count_sleeps(&backend, ELSE_MS),
        1,
        "the miss runs else once"
    );
    assert!(run
        .passes
        .iter()
        .all(|p| matches!(p, DetectionPass::RepeatWhile { .. })));

    let mut backend = RecordingBackend::default();
    let run = run_shell(&mut backend, None, while_found(POLL_MS, 3), script(&[1]));
    run.result.unwrap();
    assert_eq!(count_sleeps(&backend, THEN_MS), 3, "max iterations caps it");
}

#[test]
fn repeat_until_found_runs_else_until_a_hit() {
    let mut backend = RecordingBackend::default();
    let run = run_shell(
        &mut backend,
        None,
        until_found(POLL_MS, 5),
        script(&[0, 0, 1]),
    );
    run.result.unwrap();
    assert_eq!(run.fresh, [false, true, true]);
    assert_eq!(count_sleeps(&backend, ELSE_MS), 2);
    assert_eq!(count_sleeps(&backend, THEN_MS), 1);
    assert!(run
        .passes
        .iter()
        .all(|p| matches!(p, DetectionPass::RepeatUntil { .. })));
}

#[test]
fn run_matches_clears_coords_on_miss() {
    let mut backend = RecordingBackend::default();
    let mut exec = crate::run::Executor::new(&mut backend);
    let mut macro_ = Macro::new("t", 0, vec![]);
    macro_.variables.set("foundX", ScalarValue::Int(9));
    macro_.variables.set("foundY", ScalarValue::Int(8));
    let coords = coords_xy("foundX", "foundY");
    let branch = sqyre_domain::DetectionBranch {
        coords,
        ..Default::default()
    };
    let area = CoordinateRef::default();
    let ctx = DetectionCtx::new(
        ActionId::new(),
        "test",
        &area,
        &[],
        &branch,
        crate::run::run_children,
    );
    run_matches(&mut exec, &ctx, &[], &mut macro_).unwrap();
    assert!(macro_.variables.get("foundX").is_none());
    assert!(macro_.variables.get("foundY").is_none());
}

#[test]
fn run_matches_skips_else_when_folder_hidden() {
    let mut backend = RecordingBackend::default();
    let mut exec = crate::run::Executor::new(&mut backend);
    let mut macro_ = Macro::new("t", 0, vec![]);
    let branch = sqyre_domain::DetectionBranch {
        else_actions: vec![wait_child(9)],
        ..Default::default()
    };
    let area = CoordinateRef::default();
    let mut ctx = DetectionCtx::new(
        ActionId::new(),
        "test",
        &area,
        &[],
        &branch,
        crate::run::run_children,
    );
    assert!(
        ctx.else_enabled,
        "a non-empty else list runs unless the folder is hidden"
    );
    ctx.else_enabled = false;
    run_matches(&mut exec, &ctx, &[], &mut macro_).unwrap();
    assert!(
        !backend.has("sleep:9"),
        "hidden else must not run: {:?}",
        backend.log
    );
}

#[test]
fn set_coord_outputs_writes_variables() {
    let mut macro_ = Macro::new("t", 0, vec![]);
    let coords = coords_xy("fx", "fy");
    set_coord_outputs(&mut macro_, &coords, 11, 22);
    assert_eq!(
        macro_.variables.get("fx").map(|v| v.as_display()),
        Some("11".into())
    );
    assert_eq!(
        macro_.variables.get("fy").map(|v| v.as_display()),
        Some("22".into())
    );
}

#[test]
fn image_search_break_stops_match_loop() {
    // Two synthetic matches via run_matches directly.
    let mut backend = RecordingBackend::default();
    let mut exec = crate::run::Executor::new(&mut backend);
    let mut macro_ = Macro::new("t", 0, vec![]);
    macro_.keyboard_delay = 0;
    macro_.mouse_delay = 0;
    let results = vec![named("a", 1, 1, 0, 0), named("b", 2, 2, 0, 0)];
    let subactions = vec![
        wait_child(4),
        Action::new(ActionKind::LoopJump {
            mode: LoopJumpMode::Break,
        }),
    ];
    let branch = sqyre_domain::DetectionBranch {
        subactions,
        ..Default::default()
    };
    let targets = ["a".into(), "b".into()];
    let area = CoordinateRef::default();
    let ctx = DetectionCtx::new(
        ActionId::new(),
        "test",
        &area,
        &targets,
        &branch,
        crate::run::run_children,
    );
    run_matches(&mut exec, &ctx, &results, &mut macro_).unwrap();
    assert_eq!(
        backend
            .log
            .iter()
            .filter(|e| e.as_str() == "sleep:4")
            .count(),
        1,
        "break should stop after first match: {:?}",
        backend.log
    );
}
