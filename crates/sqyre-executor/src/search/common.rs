//! Helpers shared across the image search, OCR, and find-pixel implementations.

use crate::backends::{DesktopRect, ItemMeta};
use crate::ctx::{Executor, RunChildrenFn};
use crate::error::Result;
use crate::loop_shell::{run_loop_children, LoopFlow};
use sqyre_domain::{
    Action, ActionId, CellSelection, CoordinateOutputs, CoordinateRef, DetectionBranch,
    HorizontalOrder, Macro, MatchGrouping, MatchOrder, ScalarValue, VerticalOrder,
    WaitTilFoundConfig,
};
use sqyre_match::{ImageBuf, DEFAULT_CLOSE_MATCHES_DISTANCE};
use sqyre_ports::{highlight_clear, highlight_fill};
use sqyre_vision::rgb_capture_to_image_buf;
use std::time::{Duration, Instant};

/// How a sparse collection selection restricts a capture.
pub(super) enum SparseCells {
    /// Desktop region, or one filled block. Search the capture as-is.
    Whole,
    /// Individual cells. Holes inside the bounding box are not targets.
    Selected(sqyre_ports::CollectionArea, CellSelection),
    /// The grid could not be resolved. The miss is already logged.
    Miss,
}

/// Sparse collection cells for this search area.
pub(super) fn sparse_cells(
    exec: &mut Executor<'_>,
    ctx: &DetectionCtx<'_>,
    macro_: &Macro,
) -> SparseCells {
    let Some(sel) = ctx
        .search_area
        .cell_selection()
        .filter(|sel| !sel.is_filled_rect())
    else {
        return SparseCells::Whole;
    };
    let Some(resolver) = exec.deps.resolver else {
        exec.log(
            ctx.action_id,
            format!("{}: missing CoordinateResolver", ctx.label),
        );
        return SparseCells::Miss;
    };
    match resolver.collection_area(ctx.search_area, macro_) {
        Ok(area) => SparseCells::Selected(area, sel),
        Err(e) => {
            exec.log(
                ctx.action_id,
                format!("{}: collection layout: {e}", ctx.label),
            );
            SparseCells::Miss
        }
    }
}

/// Spatial dedup distance for match/pixel peaks, falling back to the library default
/// when the configured value is `0`. Shared by Image Search and Find Pixel.
pub(super) fn close_matches_distance(exec: &Executor<'_>) -> i32 {
    let d = exec.deps.close_matches_distance;
    if d > 0 {
        d
    } else {
        DEFAULT_CLOSE_MATCHES_DISTANCE
    }
}

/// Shared capture / wait / branch wiring for Image Search, OCR, and Find Pixel.
pub(super) struct DetectionCtx<'a> {
    pub action_id: ActionId,
    pub label: &'a str,
    pub search_area: &'a CoordinateRef,
    pub targets: &'a [String],
    pub branch: &'a DetectionBranch,
    /// When false, a miss does not run [`DetectionBranch::else_actions`].
    /// [`Self::new`] turns this on when that list is non-empty; action execution
    /// overwrites it from [`sqyre_domain::Action::else_folder_visible`].
    pub else_enabled: bool,
    pub wait_interval_ms: i32,
    pub repeat_interval_ms: i32,
    pub run_children: RunChildrenFn,
    /// Noun after `until` / `while` in the shared wait-intent log.
    /// `None` → `"found"` (Image Search / Find Pixel); OCR sets
    /// `text contains "…"`.
    pub wait_condition: Option<&'a str>,
}

impl<'a> DetectionCtx<'a> {
    pub(super) fn new(
        action_id: ActionId,
        label: &'a str,
        search_area: &'a CoordinateRef,
        targets: &'a [String],
        branch: &'a DetectionBranch,
        run_children: RunChildrenFn,
    ) -> Self {
        Self {
            action_id,
            label,
            search_area,
            targets,
            branch,
            else_enabled: !branch.else_actions.is_empty(),
            wait_interval_ms: default_poll_interval_ms(),
            repeat_interval_ms: default_poll_interval_ms(),
            run_children,
            wait_condition: None,
        }
    }
}

/// Unset `waittilfoundintervalms` poll. Android sits above the screenshot floor.
fn default_poll_interval_ms() -> i32 {
    #[cfg(target_os = "android")]
    {
        sqyre_domain::ANDROID_POLL_INTERVAL_MS
    }
    #[cfg(not(target_os = "android"))]
    {
        100
    }
}

/// Resolve the search area, capture it, and convert to an [`ImageBuf`] — the shared
/// resolve→capture→convert preamble used by Image Search, OCR, and Find Pixel.
///
/// Missing resolver/capturer deps, resolve failures, and capture failures are logged
/// with `label` and treated as a miss (`None`) so the shared wait/repeat shell in
/// [`run_detection_shell`] can retry instead of aborting the macro.
///
/// `fresh` is true on wait/repeat recaptures and when image search was dirtied by
/// input so caching backends (portal) request a newer frame. Clean nested image
/// searches and OCR / find-pixel one-shots crop the cache.
///
/// The returned `u64` is the capture's frame-identity token: equal tokens for the
/// same rect mean byte-identical pixels, so a [`FrameMemo`] can reuse results.
///
/// `on_resolved` runs after a successful resolve but before capture, so callers can
/// log action-specific detail (e.g. targets, dimensions) using the resolved rect.
pub(super) fn capture_search_buf(
    exec: &mut Executor<'_>,
    ctx: &DetectionCtx<'_>,
    macro_: &Macro,
    fresh: bool,
    on_resolved: impl FnOnce(&mut Executor<'_>, i32, i32, i32, i32),
) -> Option<(ImageBuf, DesktopRect, u64)> {
    let action_id = ctx.action_id;
    let label = ctx.label;
    let Some(resolver) = exec.deps.resolver else {
        exec.log(action_id, format!("{label}: missing CoordinateResolver"));
        return None;
    };
    if exec.deps.capturer.is_none() {
        exec.log(action_id, format!("{label}: missing ScreenCapturer"));
        return None;
    }

    let (lx, ty, rx, by) = match resolver.resolve_search_area(ctx.search_area, macro_) {
        Ok(v) => v,
        Err(e) => {
            exec.log(
                action_id,
                format!(
                    "{label}: resolve search area {}: {e}",
                    ctx.search_area.display_label()
                ),
            );
            return None;
        }
    };
    on_resolved(exec, lx, ty, rx, by);

    // Re-check after `on_resolved`: the callback takes `&mut Executor` and could
    // clear the capturer between the early guard above and capture.
    let Some(capturer) = exec.deps.capturer.as_mut() else {
        exec.log(action_id, format!("{label}: missing ScreenCapturer"));
        return None;
    };
    let capture_started = Instant::now();
    let (img, origin, frame_token) = match capturer.capture_search_area_rgb(lx, ty, rx, by, fresh) {
        Ok(v) => v,
        Err(e) => {
            exec.log(action_id, format!("{label}: capture: {e}"));
            return None;
        }
    };
    exec.log_timing(action_id, "capture", capture_started.elapsed());
    let buf = rgb_capture_to_image_buf(img);
    // Checksum hashes the whole frame, so keep it behind the verbose gate.
    exec.log_verbose(action_id, || {
        format!(
            "{label}: capture {}×{} checksum={:#x}",
            buf.width,
            buf.height,
            capture_checksum(&buf.data)
        )
    });
    Some((buf, origin, frame_token))
}

/// Last detection result keyed by the captured frame's identity token + area.
///
/// One entry suffices: the wait/repeat shell retries the same search area, so a
/// repeated capture with the same token for the same rect has byte-identical
/// pixels and re-running a deterministic match cannot produce different hits.
/// The memo lets those retries on a static screen poll cheaply instead of
/// re-matching the whole capture every interval.
pub(super) struct FrameMemo<T> {
    last: Option<(u64, DesktopRect, T)>,
}

impl<T> FrameMemo<T> {
    pub(super) fn new() -> Self {
        Self { last: None }
    }

    /// The stored result when `token` + `rect` match the capture it came from.
    pub(super) fn get(&self, token: u64, rect: DesktopRect) -> Option<&T> {
        self.last
            .as_ref()
            .filter(|(t, r, _)| *t == token && *r == rect)
            .map(|(_, _, v)| v)
    }

    pub(super) fn put(&mut self, token: u64, rect: DesktopRect, value: T) {
        self.last = Some((token, rect, value));
    }
}

fn capture_checksum(bytes: &[u8]) -> u64 {
    const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME: u64 = 0x0100_0000_01b3;
    let mut hash = FNV_OFFSET;
    let (chunks, rem) = bytes.as_chunks::<8>();
    for chunk in chunks {
        hash ^= u64::from_le_bytes(*chunk);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    for &b in rem {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

pub(super) fn run_children_flow(
    exec: &mut Executor<'_>,
    children: &[Action],
    macro_: &mut Macro,
    run_children: RunChildrenFn,
) -> Result<()> {
    run_children(exec, children, macro_)
}

pub(super) fn set_coord_outputs(macro_: &mut Macro, coords: &CoordinateOutputs, x: i32, y: i32) {
    if !coords.output_x_variable.is_empty() {
        macro_
            .variables
            .set(&coords.output_x_variable, ScalarValue::Int(x as i64));
    }
    if !coords.output_y_variable.is_empty() {
        macro_
            .variables
            .set(&coords.output_y_variable, ScalarValue::Int(y as i64));
    }
}

pub(super) fn clear_coord_outputs(macro_: &mut Macro, coords: &CoordinateOutputs) {
    macro_.variables.delete(&coords.output_x_variable);
    macro_.variables.delete(&coords.output_y_variable);
}

/// One detection hit in screen coordinates after kind-specific capture/match.
#[derive(Debug, Clone)]
pub(super) struct DetectionHit {
    pub screen_x: i32,
    pub screen_y: i32,
    pub name: String,
    pub extras: DetectionExtras,
}

#[derive(Debug, Clone, Default)]
pub(super) enum DetectionExtras {
    #[default]
    None,
    Image {
        meta: Option<ItemMeta>,
        tmpl_w: i32,
        tmpl_h: i32,
        variant_name: String,
    },
}

impl DetectionHit {
    pub(super) fn plain(screen_x: i32, screen_y: i32, name: impl Into<String>) -> Self {
        Self {
            screen_x,
            screen_y,
            name: name.into(),
            extras: DetectionExtras::None,
        }
    }
}

const ORDER_BAND_PX: i32 = 5;

/// Quantize a screen axis into ±[`ORDER_BAND_PX`] bands (transitive; safe for `sort_by`).
fn band_axis(v: i32) -> i32 {
    v.saturating_add(ORDER_BAND_PX)
        .div_euclid(ORDER_BAND_PX + 1)
}

/// Sort hits using [`MatchOrder`]. Default grouping is row banding
/// (±5px Y band), left-to-right, top-to-bottom.
pub(super) fn sort_hits(hits: &mut [DetectionHit], order: &MatchOrder) {
    let h_rev = order.horizontal == HorizontalOrder::RightToLeft;
    let v_rev = order.vertical == VerticalOrder::BottomToTop;

    hits.sort_by(|a, b| {
        let cmp_x = if h_rev {
            b.screen_x.cmp(&a.screen_x)
        } else {
            a.screen_x.cmp(&b.screen_x)
        };
        let cmp_y = if v_rev {
            b.screen_y.cmp(&a.screen_y)
        } else {
            a.screen_y.cmp(&b.screen_y)
        };
        let name = a.name.cmp(&b.name);

        match order.grouping {
            MatchGrouping::Column => band_axis(a.screen_x)
                .cmp(&band_axis(b.screen_x))
                .then(cmp_y)
                .then(name),
            MatchGrouping::None => cmp_y.then(cmp_x).then(name),
            MatchGrouping::Row => band_axis(a.screen_y)
                .cmp(&band_axis(b.screen_y))
                .then(cmp_x)
                .then(name),
        }
    });
}

/// Shared per-hit children loop used by Image Search, OCR, and Find Pixel.
pub(super) fn run_matches(
    exec: &mut Executor<'_>,
    ctx: &DetectionCtx<'_>,
    results: &[DetectionHit],
    macro_: &mut Macro,
) -> Result<()> {
    let action_id = ctx.action_id;
    let coords = &ctx.branch.coords;
    let mut found_names: Vec<&str> = results.iter().map(|h| h.name.as_str()).collect();
    found_names.sort_unstable();
    found_names.dedup();
    let not_found: Vec<&str> = ctx
        .targets
        .iter()
        .map(|t| t.as_str())
        .filter(|t| !found_names.iter().any(|f| f == t))
        .collect();
    exec.log(
        action_id,
        format!(
            "Total # found: {} (found: {:?}; not found: {:?})",
            results.len(),
            found_names,
            not_found
        ),
    );

    if results.is_empty() {
        clear_coord_outputs(macro_, coords);
        if ctx.else_enabled && !ctx.branch.else_actions.is_empty() {
            run_children_flow(exec, &ctx.branch.else_actions, macro_, ctx.run_children)?;
        }
        return Ok(());
    }

    let mut first: Option<(i32, i32)> = None;
    let total = results.len();
    for (count, hit) in results.iter().enumerate() {
        if total > 0 {
            highlight_fill(
                exec.deps.highlighter,
                &macro_.name,
                action_id,
                count as f64 / total as f64,
            );
        }
        if first.is_none() {
            first = Some((hit.screen_x, hit.screen_y));
        }
        set_coord_outputs(macro_, coords, hit.screen_x, hit.screen_y);
        if let DetectionExtras::Image {
            meta,
            tmpl_w,
            tmpl_h,
            variant_name,
        } = &hit.extras
        {
            if let Some(meta) = meta {
                macro_
                    .variables
                    .set("StackMax", ScalarValue::Int(meta.stack_max as i64));
                macro_
                    .variables
                    .set("Cols", ScalarValue::Int(meta.cols as i64));
                macro_
                    .variables
                    .set("Rows", ScalarValue::Int(meta.rows as i64));
                macro_
                    .variables
                    .set("ItemName", ScalarValue::String(meta.name.clone()));
            }
            macro_
                .variables
                .set("VariantName", ScalarValue::String(variant_name.clone()));
            macro_
                .variables
                .set("ImagePixelWidth", ScalarValue::Int(*tmpl_w as i64));
            macro_
                .variables
                .set("ImagePixelHeight", ScalarValue::Int(*tmpl_h as i64));
        }
        match run_loop_children(exec, &ctx.branch.subactions, macro_, ctx.run_children) {
            Ok(LoopFlow::Break) => break,
            Ok(LoopFlow::Continue) => continue,
            Ok(LoopFlow::Completed) => {}
            Err(e) => {
                highlight_clear(exec.deps.highlighter, &macro_.name, action_id);
                return Err(e);
            }
        }
    }
    if let Some((x, y)) = first {
        set_coord_outputs(macro_, coords, x, y);
    }
    Ok(())
}

/// Apply hits for a detection pass: repeat-while miss runs else (if any) and stops;
/// otherwise [`run_matches`] runs the then or else branch.
pub(super) fn apply_detection_hits(
    exec: &mut Executor<'_>,
    ctx: &DetectionCtx<'_>,
    hits: &[DetectionHit],
    macro_: &mut Macro,
    pass: DetectionPass,
) -> Result<bool> {
    // Repeat-while-found stops on miss after running the else branch once.
    if matches!(pass, DetectionPass::RepeatWhile { .. }) && hits.is_empty() {
        clear_coord_outputs(macro_, &ctx.branch.coords);
        if ctx.else_enabled && !ctx.branch.else_actions.is_empty() {
            run_children_flow(exec, &ctx.branch.else_actions, macro_, ctx.run_children)?;
        }
        return Ok(false);
    }
    run_matches(exec, ctx, hits, macro_)?;
    // Repeat-until-found continues while missing; other passes continue while found.
    Ok(match pass {
        DetectionPass::RepeatUntil { .. } => hits.is_empty(),
        _ => !hits.is_empty(),
    })
}

/// Shared wait → repeat → single-shot shell for detection actions.
///
/// `try_once(exec, macro_, fresh)` produces the latest attempt. Image search uses
/// `fresh` true when the screen was dirtied by input (or on wait/repeat recaptures);
/// a clean nested search crops the cache. OCR / find-pixel use `fresh` false on the
/// first pass and true on wait/repeat recaptures.
/// `is_hit` decides whether wait/repeat treat it as found. `on_outcome` applies
/// outputs and runs branch children; its returned bool is the continue flag for
/// the repeat loop (typically the hit flag).
///
/// `macro_` is passed into callbacks so try/outcome do not both capture it.
pub(super) fn run_detection_shell<T>(
    exec: &mut Executor<'_>,
    macro_: &mut Macro,
    ctx: &DetectionCtx<'_>,
    mut try_once: impl FnMut(&mut Executor<'_>, &Macro, bool) -> Result<T>,
    is_hit: impl Fn(&T) -> bool,
    mut on_outcome: impl FnMut(&mut Executor<'_>, &mut Macro, &T, DetectionPass) -> Result<bool>,
) -> Result<()> {
    // Every capture→match attempt opens a collapsible log section so long
    // wait/repeat runs don't bury the latest attempt under retries.
    let mut attempt = 0u32;
    let mut try_once = |exec: &mut Executor<'_>, macro_: &Macro, fresh: bool| -> Result<T> {
        attempt += 1;
        exec.log_section(ctx.action_id, format!("Attempt {attempt}"));
        try_once(exec, macro_, fresh)
    };
    let wait = &ctx.branch.wait;
    let wait_interval_ms = ctx.wait_interval_ms;
    let repeat_interval_ms = ctx.repeat_interval_ms;
    exec.check_stopped()?;
    let mut state = try_once(exec, macro_, false)?;

    let wait_started = Instant::now();
    let mut did_wait = false;
    if wait.wait_until_found_active() && !is_hit(&state) {
        log_wait_intent(exec, ctx, true);
        did_wait = true;
        let timeout = wait.timeout().unwrap_or(Duration::ZERO);
        // Short window: one sleep + one fresh search (avoids interval poll + timeout final).
        if timeout <= Duration::from_millis(100) {
            let ms = timeout.as_millis().min(i32::MAX as u128) as i32;
            if ms > 0 {
                exec.interruptible_sleep(ms)?;
            }
            state = try_once(exec, macro_, true)?;
        } else {
            let mut wait_timed_out = false;
            if !maybe_wait_until_found(exec, wait, false, wait_interval_ms, |exec| {
                state = try_once(exec, macro_, true)?;
                Ok(is_hit(&state))
            })? {
                wait_timed_out = true;
            }
            if wait_timed_out {
                state = try_once(exec, macro_, true)?;
            }
        }
    } else if wait.wait_while_found_active() && is_hit(&state) {
        log_wait_intent(exec, ctx, false);
        did_wait = true;
        let mut wait_timed_out = false;
        if !maybe_wait_while_found(exec, wait, true, wait_interval_ms, |exec| {
            state = try_once(exec, macro_, true)?;
            Ok(!is_hit(&state))
        })? {
            wait_timed_out = true;
        }
        if wait_timed_out {
            state = try_once(exec, macro_, true)?;
        }
    }
    if did_wait {
        exec.log_timing(ctx.action_id, "wait", wait_started.elapsed());
    }

    let apply_started = Instant::now();
    if maybe_repeat_while_found(exec, wait, repeat_interval_ms, |exec, refresh| {
        if refresh {
            state = try_once(exec, macro_, true)?;
        }
        on_outcome(exec, macro_, &state, DetectionPass::RepeatWhile { refresh })
    })? {
        exec.log_timing(ctx.action_id, "apply", apply_started.elapsed());
        return Ok(());
    }

    if maybe_repeat_until_found(exec, wait, repeat_interval_ms, |exec, refresh| {
        if refresh {
            state = try_once(exec, macro_, true)?;
        }
        on_outcome(exec, macro_, &state, DetectionPass::RepeatUntil { refresh })
    })? {
        exec.log_timing(ctx.action_id, "apply", apply_started.elapsed());
        return Ok(());
    }

    on_outcome(exec, macro_, &state, DetectionPass::Final)?;
    exec.log_timing(ctx.action_id, "apply", apply_started.elapsed());
    Ok(())
}

/// Whether `on_outcome` is running inside a repeat loop or as the single-shot after wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DetectionPass {
    RepeatWhile { refresh: bool },
    RepeatUntil { refresh: bool },
    Final,
}

/// One wait-intent line when the shell arms until/while retries (kinds must not
/// fork their own pre-shell copies — see `docs/examples/runtime/search-detection.md`).
fn log_wait_intent(exec: &mut Executor<'_>, ctx: &DetectionCtx<'_>, until: bool) {
    let when = if until { "until" } else { "while" };
    let cond = ctx.wait_condition.unwrap_or("found");
    exec.log(
        ctx.action_id,
        format!(
            "{}: waiting up to {}s {when} {cond}",
            ctx.label, ctx.branch.wait.wait_til_found_seconds
        ),
    );
}

/// Poll until `done` returns true or the wait timeout elapses.
///
/// Returns `Ok(true)` when `done` succeeded, `Ok(false)` on timeout.
/// Sleeps are capped to the remaining wait window so a short
/// `waittilfoundseconds` cannot overshoot via a longer default interval.
pub(super) fn retry_until(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    default_interval_ms: i32,
    mut done: impl FnMut(&mut Executor<'_>) -> Result<bool>,
) -> Result<bool> {
    let Some(timeout) = wait.timeout() else {
        return Ok(false);
    };
    let deadline = Instant::now() + timeout;
    let mut interval = wait.effective_interval_ms(default_interval_ms).max(1);
    // Poll at least as often as the wait window (e.g. 50ms wait must not sleep 100ms).
    let timeout_ms = timeout.as_millis().min(i32::MAX as u128) as i32;
    interval = interval.min(timeout_ms.max(1));
    let max_interval = (interval * 5).min(2000).max(interval);
    while Instant::now() < deadline {
        exec.check_stopped()?;
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        let sleep_ms = (interval as u128)
            .min(remaining.as_millis())
            .max(1)
            .min(i32::MAX as u128) as i32;
        exec.interruptible_sleep(sleep_ms)?;
        // After sleeping to/past the deadline, let the shell's final try_once
        // run once — avoid an extra capture here that duplicates it.
        if Instant::now() >= deadline {
            break;
        }
        if done(exec)? {
            return Ok(true);
        }
        if interval < max_interval {
            interval = (interval * 2).min(max_interval);
        }
    }
    Ok(false)
}

/// Returns `Ok(true)` when found (or wait inactive), `Ok(false)` on timeout.
pub(super) fn maybe_wait_until_found(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    hit: bool,
    default_interval_ms: i32,
    retry: impl FnMut(&mut Executor<'_>) -> Result<bool>,
) -> Result<bool> {
    if wait.wait_until_found_active() && !hit {
        retry_until(exec, wait, default_interval_ms, retry)
    } else {
        Ok(true)
    }
}

/// Returns `Ok(true)` when gone (or wait inactive), `Ok(false)` on timeout.
pub(super) fn maybe_wait_while_found(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    hit: bool,
    default_interval_ms: i32,
    // `gone` returns true when the target disappeared (stop waiting).
    gone: impl FnMut(&mut Executor<'_>) -> Result<bool>,
) -> Result<bool> {
    if wait.wait_while_found_active() && hit {
        retry_until(exec, wait, default_interval_ms, gone)
    } else {
        Ok(true)
    }
}

/// Shared repeat loop body for while-found / until-found modes.
///
/// `iteration(exec, refresh)` — `refresh` is false on the first pass (caller already captured)
/// and true after each sleep. If `wait_til_found_seconds > 0`, that value is also used as a
/// wall-clock deadline (image-search behaviour).
///
/// Returns `Ok(true)` when the repeat loop ran, `Ok(false)` when the mode is inactive.
fn maybe_repeat_loop(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    default_interval_ms: i32,
    active: bool,
    mut iteration: impl FnMut(&mut Executor<'_>, bool) -> Result<bool>,
) -> Result<bool> {
    if !active {
        return Ok(false);
    }

    let max_iter = wait.effective_max_iterations();
    let interval = wait.effective_interval_ms(default_interval_ms).max(1);
    let deadline = wait.timeout().map(|d| Instant::now() + d);
    for i in 0..max_iter {
        exec.check_stopped()?;
        let refresh = i > 0;
        if refresh {
            exec.interruptible_sleep(interval)?;
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
        }
        if !iteration(exec, refresh)? {
            break;
        }
    }
    Ok(true)
}

/// When `wait` is repeat-while-found, run `iteration` until it returns false or limits hit.
pub(super) fn maybe_repeat_while_found(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    default_interval_ms: i32,
    iteration: impl FnMut(&mut Executor<'_>, bool) -> Result<bool>,
) -> Result<bool> {
    maybe_repeat_loop(
        exec,
        wait,
        default_interval_ms,
        wait.is_repeat_while_found(),
        iteration,
    )
}

/// When `wait` is repeat-until-found, run `iteration` until it returns false or limits hit.
pub(super) fn maybe_repeat_until_found(
    exec: &mut Executor<'_>,
    wait: &WaitTilFoundConfig,
    default_interval_ms: i32,
    iteration: impl FnMut(&mut Executor<'_>, bool) -> Result<bool>,
) -> Result<bool> {
    maybe_repeat_loop(
        exec,
        wait,
        default_interval_ms,
        wait.is_repeat_until_found(),
        iteration,
    )
}

#[cfg(test)]
mod frame_memo_tests {
    use super::FrameMemo;
    use crate::backends::DesktopRect;

    fn rect() -> DesktopRect {
        DesktopRect {
            x: 10,
            y: 20,
            w: 100,
            h: 80,
        }
    }

    #[test]
    fn reuses_result_when_token_and_rect_match() {
        let mut memo = FrameMemo::new();
        memo.put(0xabc, rect(), 7_u32);
        assert_eq!(memo.get(0xabc, rect()).copied(), Some(7));
    }

    #[test]
    fn misses_when_frame_token_changes() {
        let mut memo = FrameMemo::new();
        memo.put(0xabc, rect(), 7_u32);
        assert!(memo.get(0xabd, rect()).is_none());
    }

    #[test]
    fn misses_when_search_rect_changes() {
        let mut memo = FrameMemo::new();
        memo.put(0xabc, rect(), 7_u32);
        let mut other = rect();
        other.x += 1;
        assert!(memo.get(0xabc, other).is_none());
    }
}
