//! Native-runtime MatchCheck tool state and UI wiring.

mod heatmap;
mod paint;
use heatmap::similarity_rgb;
pub(crate) use heatmap::{closeness_percent, scores_to_heatmap_rgba, HeatmapStampMap};
#[cfg(test)]
pub(crate) use heatmap::{heatmap_hover_allowed, hover_at_image};
pub(crate) use paint::paint_heatmap_overlay;

use crate::data_editor::preview::variant_display_label;
use crate::data_editor::EditorTab;
use crate::icons::variants::variant_path;
use crate::match_engine::{MatchEngine, MatchRequest};
use crate::preview_tooltip::{AreaEdges, PanelMatchSource, PreviewTooltipCache};
use crate::theme::tokens;
use egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use sqyre_domain::{MatchMap, MatchMethod, PlaneFlip, DEFAULT_MATCH_SCALE_PERCENT};
use sqyre_persist::{CatalogView, ProgramCatalog};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread;
use web_time::{Duration, Instant};

const DEBOUNCE: Duration = Duration::from_millis(200);
/// Wall-clock gap between live recapture+rematch cycles (~5 Hz).
pub(crate) const LIVE_INTERVAL: Duration = Duration::from_millis(200);

/// Matcher settings: what the template match runs with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MatchParams {
    pub blur: i32,
    pub match_scale_percent: i32,
    pub method: MatchMethod,
    pub plane_flip: PlaneFlip,
}

/// How a raw score is judged: the method's direction plus the tolerance.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Scoring {
    pub method: MatchMethod,
    pub tolerance: f32,
}

/// Everything a match result depends on; [`MatchInputs::key`] decides when to rematch.
pub(crate) struct MatchInputs<'a> {
    pub prog: &'a str,
    pub item: &'a str,
    pub variant: &'a str,
    pub edges: AreaEdges,
    pub params: MatchParams,
    pub tolerance: f64,
    pub(crate) refresh_gen: u64,
    pub(crate) close_matches_distance: i32,
}

impl MatchInputs<'_> {
    /// Fingerprint of these inputs; empty unless every edge is a literal.
    pub(crate) fn key(&self) -> String {
        let Self {
            prog,
            item,
            variant,
            edges,
            params:
                MatchParams {
                    blur,
                    match_scale_percent,
                    method,
                    plane_flip,
                },
            tolerance,
            refresh_gen,
            close_matches_distance,
        } = self;
        let (Some(lx), Some(ty), Some(rx), Some(by)) = edges else {
            return String::new();
        };
        format!(
            "{prog}\0{item}\0{variant}\0{lx},{ty},{rx},{by}\0{blur}\0{match_scale_percent}\0{method:?}\0{plane_flip:?}\0{tolerance}\0{refresh_gen}\0{close_matches_distance}"
        )
    }
}

/// Peak match stats shown in the legend and best-match marker.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MatchSummary {
    pub(crate) best_score: f32,
    pub(crate) best_x: i32,
    pub(crate) best_y: i32,
    pub(crate) best_passes: bool,
    pub(crate) peaks_above: usize,
}

/// Spatially clustered template match at or above tolerance (strict).
#[derive(Clone, Debug)]
pub(crate) struct ToleranceMatch {
    pub x: i32,
    pub y: i32,
    pub(crate) score: f32,
}

/// Shared match output carried by both the worker result and the
/// uploaded-texture cache.
pub(crate) struct MatchCheckData {
    pub(crate) fingerprint: String,
    pub(crate) match_map: MatchMap,
    /// Match map → display underlay mapping (and the display size).
    pub(crate) stamp: HeatmapStampMap,
    /// Template footprint in display pixels (match boxes).
    pub tmpl_w: usize,
    pub tmpl_h: usize,
    /// Template footprint in match-map space (hover pooling).
    pub(crate) tmpl_match_w: usize,
    pub(crate) tmpl_match_h: usize,
    pub summary: MatchSummary,
    pub(crate) tolerance_matches: Vec<ToleranceMatch>,
    /// A mask was configured but unreadable — the preview ran unmasked.
    pub mask_missing: bool,
}

pub(crate) struct MatchCheckCache {
    pub data: MatchCheckData,
    pub(crate) heatmap: TextureHandle,
}

pub(crate) struct MatchCheckResult {
    pub data: MatchCheckData,
    pub(crate) heatmap_rgba: Vec<u8>,
}

pub(crate) struct MatchCheckHover {
    pub x: i32,
    pub y: i32,
    pub(crate) score: f32,
    /// 0–100 display closeness for the hovered image pixel.
    pub(crate) closeness_pct: f32,
    pub passes: bool,
}

/// Session-local match settings for MatchCheck (not persisted).
pub(crate) struct MatchCheckSettings {
    pub tolerance: f64,
    pub blur: i32,
    pub match_scale_percent: i32,
    pub match_method: MatchMethod,
    pub plane_flip: sqyre_domain::PlaneFlip,
    pub variant: String,
    pub(crate) refresh_gen: u64,
    pub(crate) last_inputs: String,
    pub(crate) last_request: Option<Instant>,
    /// When true, live recapture/rematch and debounced retries are suppressed until ↻ or unpause.
    pub paused: bool,
    /// When the last live cycle was armed (gates [`LIVE_INTERVAL`]).
    pub(crate) last_live_at: Option<Instant>,
    /// One-shot soft panel recapture (keeps the last frame visible).
    pub(crate) capture_once: bool,
    /// Wait for the soft panel capture to finish before rematching.
    pub(crate) awaiting_panel: bool,
    /// Keep retrying a forced rematch until a worker is spawned.
    pub(crate) rematch_once: bool,
}

impl MatchCheckSettings {
    pub(crate) fn params(&self) -> MatchParams {
        MatchParams {
            blur: self.blur,
            match_scale_percent: self.match_scale_percent,
            method: self.match_method,
            plane_flip: self.plane_flip,
        }
    }

    pub(crate) fn scoring(&self) -> Scoring {
        Scoring {
            method: self.match_method,
            tolerance: self.tolerance as f32,
        }
    }

    /// This tool's inputs for `prog`/`item` over `edges` at `refresh_gen`.
    pub(crate) fn inputs<'a>(
        &'a self,
        prog: &'a str,
        item: &'a str,
        edges: AreaEdges,
        refresh_gen: u64,
        close_matches_distance: i32,
    ) -> MatchInputs<'a> {
        MatchInputs {
            prog,
            item,
            variant: &self.variant,
            edges,
            params: self.params(),
            tolerance: self.tolerance,
            refresh_gen,
            close_matches_distance,
        }
    }
}

impl Default for MatchCheckSettings {
    fn default() -> Self {
        Self {
            tolerance: 0.95,
            blur: 0,
            match_scale_percent: DEFAULT_MATCH_SCALE_PERCENT,
            match_method: MatchMethod::CcoeffNormed,
            plane_flip: sqyre_domain::PlaneFlip::None,
            variant: String::new(),
            refresh_gen: 0,
            last_inputs: String::new(),
            last_request: None,
            paused: false,
            last_live_at: None,
            capture_once: false,
            awaiting_panel: false,
            rematch_once: false,
        }
    }
}

/// MatchCheck tool state: settings, background match job, uploaded heatmap.
#[derive(Default)]
pub(crate) struct MatchCheckTool {
    pub settings: MatchCheckSettings,
    pub pending: Option<mpsc::Receiver<Result<MatchCheckResult, MatchCheckError>>>,
    pub cache: Option<MatchCheckCache>,
}

impl MatchCheckTool {
    /// Drop the current result so the next frame rematches.
    pub fn invalidate(&mut self) {
        self.cache = None;
        self.pending = None;
    }

    /// Stop live matching and pause until the user resumes.
    pub(crate) fn stop_compute(&mut self) {
        self.pending = None;
        self.cache = None;
        self.settings.last_inputs.clear();
        self.settings.paused = true;
        self.settings.capture_once = false;
        self.settings.awaiting_panel = false;
        self.settings.rematch_once = false;
    }
}

/// Whether a live recapture+rematch should start now.
pub(crate) fn live_refresh_due(settings: &MatchCheckSettings, pending: bool, now: Instant) -> bool {
    if settings.paused
        || pending
        || settings.rematch_once
        || settings.capture_once
        || settings.awaiting_panel
    {
        return false;
    }
    settings
        .last_live_at
        .is_none_or(|t| now.duration_since(t) >= LIVE_INTERVAL)
}

/// Arm a single live cycle: rate-limit, soft-recapture, rematch after the new frame.
pub(crate) fn arm_live_cycle(settings: &mut MatchCheckSettings, now: Instant) {
    settings.last_live_at = Some(now);
    settings.capture_once = true;
    settings.awaiting_panel = true;
    settings.rematch_once = false;
}

/// All bounds are literal integers forming a non-empty rectangle.
pub(crate) fn coords_displayable(edges: AreaEdges) -> bool {
    match edges {
        (Some(lx), Some(ty), Some(rx), Some(by)) => rx > lx && by > ty,
        _ => false,
    }
}

pub(crate) fn can_compute_match_check(
    catalog: CatalogView<'_>,
    prog: &str,
    item: &str,
    variant: &str,
    edges: AreaEdges,
) -> bool {
    if !coords_displayable(edges) {
        return false;
    }
    resolve_template(catalog, prog, item, variant)
        .map(|p| p.is_file())
        .unwrap_or(false)
}

struct ComputeMatchOut {
    map: MatchMap,
    display_w: usize,
    display_h: usize,
    tmpl_display_w: usize,
    tmpl_display_h: usize,
    tmpl_match_w: usize,
    tmpl_match_h: usize,
    match_scale: f32,
    mask_missing: bool,
}

/// Match the template against the full-res exclusive search-area crop.
/// Why match-check computation failed.
#[derive(Debug, thiserror::Error)]
pub(crate) enum MatchCheckError {
    /// Empty display image.
    #[error("empty display image")]
    EmptyDisplay,
    /// Empty search region.
    #[error("empty search region")]
    EmptySearchRegion,
    /// Catalog / variant resolution failed.
    #[error(transparent)]
    Persist(#[from] sqyre_persist::PersistError),
    /// Matcher failure (template load, blur, correlation) or no matcher in this build.
    #[error(transparent)]
    Port(#[from] sqyre_ports::PortError),
}

fn compute_match(
    engine: &dyn MatchEngine,
    source: &PanelMatchSource,
    template_path: &Path,
    mask_path: Option<&Path>,
    params: MatchParams,
) -> Result<ComputeMatchOut, MatchCheckError> {
    let MatchParams {
        blur,
        match_scale_percent,
        method,
        plane_flip,
    } = params;
    let display_w = source.display.width() as usize;
    let display_h = source.display.height() as usize;
    if display_w == 0 || display_h == 0 {
        return Err(MatchCheckError::EmptyDisplay);
    }
    if source.region.width() == 0 || source.region.height() == 0 {
        return Err(MatchCheckError::EmptySearchRegion);
    }
    let out = engine.match_template(MatchRequest {
        region: &source.region,
        template_path,
        mask_path,
        blur,
        match_scale_percent,
        method,
        plane_flip,
    })?;
    let sx = source.src_w.max(1) as f32;
    let sy = source.src_h.max(1) as f32;
    let tmpl_display_w = ((out.template_w as f32) * display_w as f32 / sx)
        .round()
        .max(1.0) as usize;
    let tmpl_display_h = ((out.template_h as f32) * display_h as f32 / sy)
        .round()
        .max(1.0) as usize;
    Ok(ComputeMatchOut {
        map: out.map,
        display_w,
        display_h,
        tmpl_display_w,
        tmpl_display_h,
        tmpl_match_w: out.template_match_w,
        tmpl_match_h: out.template_match_h,
        match_scale: out.match_scale,
        mask_missing: out.mask_missing,
    })
}

fn score_passes(score: f32, method: MatchMethod, tolerance: f32) -> bool {
    if !score.is_finite() {
        return false;
    }
    if method.higher_is_better() {
        score >= tolerance
    } else {
        score <= tolerance
    }
}

fn match_score_at(map: &MatchMap, x: i32, y: i32) -> Option<f32> {
    if x < 0 || y < 0 {
        return None;
    }
    let (x, y) = (x as usize, y as usize);
    if x >= map.width || y >= map.height {
        return None;
    }
    let score = map.scores[y * map.width + x];
    score.is_finite().then_some(score)
}

pub(crate) fn collect_tolerance_matches(
    engine: &dyn MatchEngine,
    map: &MatchMap,
    scoring: Scoring,
    close_matches_distance: i32,
) -> Vec<ToleranceMatch> {
    let Scoring { method, tolerance } = scoring;
    engine
        .peaks(map, tolerance, close_matches_distance, method)
        .into_iter()
        .filter_map(|(x, y)| {
            let score = match_score_at(map, x, y)?;
            if score_passes(score, method, tolerance) {
                Some(ToleranceMatch { x, y, score })
            } else {
                None
            }
        })
        .collect()
}

/// 0–1 display strength for a raw score (matches hover closeness semantics).
fn score_norm_for_display(score: f32, method: MatchMethod) -> f32 {
    if !score.is_finite() {
        return 0.0;
    }
    if method.higher_is_better() {
        score.clamp(0.0, 1.0)
    } else {
        1.0 - score.clamp(0.0, 1.0)
    }
}

fn compute_match_summary(map: &MatchMap, method: MatchMethod, tolerance: f32) -> MatchSummary {
    let mut summary = MatchSummary::default();
    if map.width == 0 || map.height == 0 {
        return summary;
    }
    let mut best_score = if method.higher_is_better() {
        f32::NEG_INFINITY
    } else {
        f32::INFINITY
    };
    let mut saw_finite = false;
    for y in 0..map.height {
        for x in 0..map.width {
            let score = map.scores[y * map.width + x];
            if !score.is_finite() {
                continue;
            }
            saw_finite = true;
            let better = if method.higher_is_better() {
                score > best_score
            } else {
                score < best_score
            };
            if better {
                best_score = score;
                summary.best_x = x as i32;
                summary.best_y = y as i32;
            }
            if score_passes(score, method, tolerance) {
                summary.peaks_above += 1;
            }
        }
    }
    if saw_finite {
        summary.best_score = best_score;
        summary.best_passes = score_passes(best_score, method, tolerance);
    }
    summary
}

pub(crate) fn spawn_compute(
    fingerprint: String,
    source: PanelMatchSource,
    template_path: PathBuf,
    mask_path: Option<PathBuf>,
    params: MatchParams,
    tolerance: f32,
    close_matches_distance: i32,
) -> mpsc::Receiver<Result<MatchCheckResult, MatchCheckError>> {
    let scoring = Scoring {
        method: params.method,
        tolerance,
    };
    let (tx, job_rx) = mpsc::channel();
    thread::spawn(move || {
        let result = (|| {
            let engine = crate::host::get().match_engine().ok_or_else(|| {
                MatchCheckError::Port(sqyre_ports::PortError::not_configured("template matching"))
            })?;
            let out = compute_match(
                engine,
                &source,
                &template_path,
                mask_path.as_deref(),
                params,
            )?;
            let stamp = HeatmapStampMap {
                match_scale: out.match_scale,
                area_x0: source.area_x0,
                area_y0: source.area_y0,
                src_w: source.src_w,
                src_h: source.src_h,
                display_w: out.display_w,
                display_h: out.display_h,
            };
            let (heatmap_rgba, mut summary) = scores_to_heatmap_rgba(&out.map, scoring, stamp);
            let (best_dx, best_dy) = stamp.match_to_display(summary.best_x, summary.best_y);
            summary.best_x = best_dx;
            summary.best_y = best_dy;
            let tolerance_matches =
                collect_tolerance_matches(engine, &out.map, scoring, close_matches_distance)
                    .into_iter()
                    .map(|m| {
                        let (x, y) = stamp.match_to_display(m.x, m.y);
                        ToleranceMatch {
                            x,
                            y,
                            score: m.score,
                        }
                    })
                    .collect();
            Ok(MatchCheckResult {
                data: MatchCheckData {
                    fingerprint,
                    match_map: out.map,
                    stamp,
                    tmpl_w: out.tmpl_display_w,
                    tmpl_h: out.tmpl_display_h,
                    tmpl_match_w: out.tmpl_match_w,
                    tmpl_match_h: out.tmpl_match_h,
                    summary,
                    tolerance_matches,
                    mask_missing: out.mask_missing,
                },
                heatmap_rgba,
            })
        })();
        let _ = tx.send(result);
    });
    job_rx
}

pub(crate) fn finish_cache(ctx: &egui::Context, result: MatchCheckResult) -> MatchCheckCache {
    let size = [result.data.stamp.display_w, result.data.stamp.display_h];
    let color = ColorImage::from_rgba_unmultiplied(size, &result.heatmap_rgba);
    let opts = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    let heatmap = ctx.load_texture(
        format!("match_check_heatmap_{}", result.data.fingerprint),
        color,
        opts,
    );
    MatchCheckCache {
        data: result.data,
        heatmap,
    }
}

fn image_to_content(pos: egui::Pos2, content: egui::Rect, image_size: egui::Vec2) -> egui::Pos2 {
    let scale_x = content.width() / image_size.x.max(1.0);
    let scale_y = content.height() / image_size.y.max(1.0);
    egui::pos2(
        content.min.x + pos.x * scale_x,
        content.min.y + pos.y * scale_y,
    )
}

/// Caption for the best-peak box when nothing clears tolerance.
pub(crate) fn no_match_box_caption(closeness_pct: f32) -> String {
    format!("{closeness_pct:.1}% · no match")
}

fn paint_mouse_follow_tooltip(
    ctx: &egui::Context,
    pointer: egui::Pos2,
    viewport: egui::Rect,
    h: &MatchCheckHover,
    tol_pct: Option<f32>,
) {
    const OFFSET: egui::Vec2 = egui::vec2(20.0, 20.0);
    const EST_W: f32 = 200.0;
    const EST_H: f32 = 88.0;
    let flip_x = pointer.x + OFFSET.x + EST_W > viewport.max.x;
    let flip_y = pointer.y + OFFSET.y + EST_H > viewport.max.y;
    let offset = egui::vec2(
        if flip_x { -EST_W - 12.0 } else { OFFSET.x },
        if flip_y { -EST_H - 12.0 } else { OFFSET.y },
    );
    let mut pos = pointer + offset;
    pos.x = pos.x.clamp(
        viewport.min.x + 4.0,
        (viewport.max.x - EST_W - 4.0).max(viewport.min.x),
    );
    pos.y = pos.y.clamp(
        viewport.min.y + 4.0,
        (viewport.max.y - EST_H - 4.0).max(viewport.min.y),
    );

    let pct_color = if h.passes {
        tokens().viz_pass
    } else {
        tokens().viz_fail
    };
    let status = if h.passes { "pass" } else { "below tolerance" };

    egui::Area::new(egui::Id::new("match_check_mouse_tooltip"))
        .fixed_pos(pos)
        .interactable(false)
        .show(ctx, |ui| {
            crate::theme::popup_frame(ui).show(ui, |ui| {
                ui.label(
                    egui::RichText::new(format!("{:.1}% match", h.closeness_pct))
                        .size(24.0)
                        .strong()
                        .color(pct_color),
                );
                ui.label(
                    egui::RichText::new(format!("@ ({}, {}) — {status}", h.x, h.y)).size(15.0),
                );
                if let Some(tol) = tol_pct {
                    ui.label(
                        egui::RichText::new(format!("tolerance {:.0}%", tol))
                            .size(14.0)
                            .weak(),
                    );
                } else {
                    ui.label(
                        egui::RichText::new(format!("raw score {:.4}", h.score))
                            .size(14.0)
                            .weak(),
                    );
                }
            });
        });
}

pub(crate) fn paint_legend(
    ui: &mut egui::Ui,
    data: &MatchCheckData,
    hover: Option<&MatchCheckHover>,
    scoring: Scoring,
) {
    let Scoring { method, tolerance } = scoring;
    let summary = &data.summary;
    let tolerance_match_count = data.tolerance_matches.len();
    let (tmpl_w, tmpl_h) = (data.tmpl_w, data.tmpl_h);
    ui.horizontal(|ui| {
        // Color scale bar
        let (bar, _) = ui.allocate_exact_size(egui::vec2(120.0, 10.0), egui::Sense::hover());
        if ui.is_rect_visible(bar) {
            let n = 24usize;
            let w = bar.width() / n as f32;
            for i in 0..n {
                let t = i as f32 / (n - 1) as f32;
                let (r, g, b) = similarity_rgb(t);
                let seg = egui::Rect::from_min_size(
                    egui::pos2(bar.min.x + w * i as f32, bar.min.y),
                    egui::vec2(w.ceil(), bar.height()),
                );
                ui.painter()
                    .rect_filled(seg, 0.0, Color32::from_rgb(r, g, b));
            }
        }
        ui.weak("weak → strong");
    });
    ui.horizontal_wrapped(|ui| {
        if summary.best_score.is_finite() {
            let label = if summary.best_passes { "pass" } else { "fail" };
            let best_pct = closeness_percent(summary.best_score, method);
            ui.label(format!(
                "Best {best_pct:.1}% @ ({}, {}) ({label})",
                summary.best_x, summary.best_y
            ));
            ui.weak(format!("raw {:.4}", summary.best_score));
            ui.weak(format!("tolerance {:.0}%", tolerance * 100.0));
            if tolerance_match_count > 0 {
                ui.weak(format!("{tolerance_match_count} match(es)"));
            } else {
                ui.weak("0 matches");
                if summary.peaks_above > 0 {
                    ui.weak(format!("{} ≥ tolerance (cells)", summary.peaks_above));
                }
            }
        }
        if let Some(h) = hover {
            let label = if h.passes { "pass" } else { "fail" };
            ui.label(format!(
                "Hover ({},{}) {:.1}% ({label})",
                h.x, h.y, h.closeness_pct
            ));
        }
        if tmpl_w > 0 && tmpl_h > 0 {
            ui.weak(format!("template {tmpl_w}×{tmpl_h}"));
        }
        if summary.best_passes {
            ui.colored_label(tokens().viz_pass, "■ best match");
        } else if summary.best_score.is_finite() {
            ui.colored_label(tokens().viz_fail, "■ best (below tolerance)");
        }
        ui.colored_label(tokens().viz_within, "□ within tolerance");
    });
}

pub(crate) fn resolve_template(
    catalog: CatalogView<'_>,
    prog: &str,
    item: &str,
    variant: &str,
) -> Result<PathBuf, MatchCheckError> {
    variant_path(catalog, prog, item, variant).map_err(MatchCheckError::Persist)
}

pub(crate) fn default_variant(catalog: CatalogView<'_>, prog: &str, item: &str) -> String {
    crate::icons::variants::variant_names(catalog, prog, item)
        .into_iter()
        .next()
        .unwrap_or_default()
}

pub(crate) fn variant_options(
    catalog: CatalogView<'_>,
    prog: &str,
    item: &str,
) -> Vec<(String, String)> {
    crate::icons::variants::variant_names(catalog, prog, item)
        .into_iter()
        .map(|name| {
            let label = variant_display_label(&name).to_string();
            (name, label)
        })
        .collect()
}

pub(crate) fn should_request(
    settings: &MatchCheckSettings,
    inputs: &str,
    pending: bool,
    now: Instant,
) -> bool {
    if inputs.is_empty() || pending || settings.paused {
        return false;
    }
    if inputs != settings.last_inputs {
        return true;
    }
    settings
        .last_request
        .is_none_or(|t| now.duration_since(t) >= DEBOUNCE)
}

impl crate::data_editor::DataEditor {
    pub(crate) fn request_match_check(
        &mut self,
        catalog: CatalogView<'_>,
        edges: AreaEdges,
        force: bool,
        close_matches_distance: i32,
        source: Option<PanelMatchSource>,
    ) {
        if force {
            // Unpause and prepare a new fingerprint, but keep the prior heatmap
            // until spawn succeeds so live refresh does not flicker.
            self.match_check.settings.paused = false;
        }
        let (Some(prog), Some(item)) = (
            self.nav.selected_program.as_deref(),
            self.nav.selected_entity.as_deref(),
        ) else {
            self.match_check.stop_compute();
            return;
        };
        if !can_compute_match_check(
            catalog,
            prog,
            item,
            &self.match_check.settings.variant,
            edges,
        ) {
            self.match_check.stop_compute();
            return;
        }
        let refresh_gen = if force {
            self.match_check.settings.refresh_gen.wrapping_add(1)
        } else {
            self.match_check.settings.refresh_gen
        };
        let inputs = self
            .match_check
            .settings
            .inputs(prog, item, edges, refresh_gen, close_matches_distance)
            .key();
        if inputs.is_empty() {
            self.match_check.stop_compute();
            return;
        }
        if inputs != self.match_check.settings.last_inputs {
            self.match_check.settings.paused = false;
        }
        if self.match_check.settings.paused {
            return;
        }
        if !force
            && self
                .match_check
                .cache
                .as_ref()
                .is_some_and(|c| c.data.fingerprint == inputs)
        {
            return;
        }
        let now = Instant::now();
        if !force
            && !should_request(
                &self.match_check.settings,
                &inputs,
                self.match_check.pending.is_some(),
                now,
            )
        {
            return;
        }
        let Ok(template_path) =
            resolve_template(catalog, prog, item, &self.match_check.settings.variant)
        else {
            self.match_check.stop_compute();
            return;
        };
        if !template_path.is_file() {
            self.match_check.stop_compute();
            return;
        }
        let Some(source) = source else {
            // Panel capture not ready yet — retry next frame once underlay lands.
            return;
        };
        // Commit the forced fingerprint only once capture is ready to spawn.
        if force {
            self.match_check.settings.refresh_gen = refresh_gen;
        }
        let mask_path =
            catalog.mask_path(&format!("{prog}{}{item}", sqyre_domain::PROGRAM_DELIMITER));
        let tolerance = self.match_check.settings.tolerance as f32;
        let job_rx = spawn_compute(
            inputs.clone(),
            source,
            template_path,
            mask_path,
            self.match_check.settings.params(),
            tolerance,
            close_matches_distance,
        );
        self.match_check.settings.last_inputs = inputs;
        self.match_check.settings.last_request = Some(now);
        self.match_check.pending = Some(job_rx);
    }

    pub(crate) fn poll_match_check(
        &mut self,
        ctx: &egui::Context,
        catalog: &ProgramCatalog,
        previews: &mut PreviewTooltipCache,
    ) {
        if !matches!(self.nav.tab, EditorTab::MatchCheck) {
            if self.match_check.pending.is_some() {
                self.match_check.stop_compute();
            }
            return;
        }
        use crate::data_editor::helpers::form_desktop_area;
        let edges = form_desktop_area(
            CatalogView::from(catalog),
            self.drafts.monitor,
            &self.drafts.rect.left,
            &self.drafts.rect.top,
            &self.drafts.rect.right,
            &self.drafts.rect.bottom,
        );
        let coords_ok = match (
            self.nav.selected_program.as_deref(),
            self.nav.selected_entity.as_deref(),
        ) {
            (Some(prog), Some(item)) => can_compute_match_check(
                CatalogView::from(catalog),
                prog,
                item,
                &self.match_check.settings.variant,
                edges,
            ),
            _ => false,
        };
        if !coords_ok && self.match_check.pending.is_some() {
            self.match_check.stop_compute();
        }
        // Applying a rematch mid-drag swaps the heatmap/legend and can end the
        // user's gesture early across the whole window.
        let hold_result = self.previews.coord_panning() || ctx.input(|i| i.pointer.any_down());
        if let Some(rx) = self.match_check.pending.as_ref() {
            if hold_result {
                ctx.request_repaint();
            } else {
                match rx.try_recv() {
                    Ok(Ok(result)) => {
                        self.match_check.pending = None;
                        if result.data.fingerprint == self.match_check.settings.last_inputs {
                            self.match_check.cache = Some(finish_cache(ctx, result));
                            self.match_check.settings.last_live_at = Some(web_time::Instant::now());
                            if !self.match_check.settings.paused {
                                ctx.request_repaint_after(LIVE_INTERVAL);
                            }
                        }
                    }
                    Ok(Err(e)) => {
                        self.match_check.pending = None;
                        self.match_check.settings.paused = true;
                        self.status_banner.set_err(format!(
                            "{}: {}",
                            EditorTab::MatchCheck.label(),
                            crate::widgets::status_banner::user_error_detail(&e)
                        ));
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ctx.request_repaint();
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.match_check.pending = None;
                        self.match_check.settings.paused = true;
                        self.status_banner
                            .set_err(format!("{}: match failed", EditorTab::MatchCheck.label()));
                    }
                }
            }
        }
        let _ = previews;
        let _ = catalog;
    }
}
