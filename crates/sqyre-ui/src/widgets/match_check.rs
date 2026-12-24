//! The Match Check preview (I15's hand-written drawing views):
//! a search's score heat map over its captured region, tolerance
//! match boxes, and the legend — built from the ports search's
//! `MatchMap` and hits. Today's `data_editor/match_check` preview
//! math and paint, rebuilt on the texture store and theme tokens
//! (`viz_*` colours below are visualization-only, never chrome).
//! The live tool that runs searches (debounce, recapture) is
//! the Data Editor page; this view only presents a result.

use sqyre_domain::{MatchMap, MatchMethod};
use sqyre_ports::{Hit, ImageBuf};
use sqyre_theme::Theme;

use super::drawn::{Measured, Pen, Points};
use super::image_view::{full_uv, ImageViewState};
use crate::shell::to_egui_color;
use crate::view::{ShowCx, View};

/// How a raw score is judged: the method's direction plus tolerance.
#[derive(Clone, Copy, Debug)]
pub struct Scoring {
    pub method: MatchMethod,
    pub tolerance: f32,
}

/// Peak match stats shown in the legend and best-match marker.
/// Coordinates are display pixels.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct MatchSummary {
    pub(crate) best_score: f32,
    pub(crate) best_x: i32,
    pub(crate) best_y: i32,
    pub(crate) best_passes: bool,
    pub(crate) peaks_above: usize,
}

/// A spatially clustered template match at or above tolerance, in
/// display pixels.
#[derive(Clone, Debug)]
pub(crate) struct ToleranceMatch {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) score: f32,
}

/// The hover probe result at one display pixel.
#[derive(Clone, Copy, Debug)]
pub struct MatchCheckHover {
    pub x: i32,
    pub y: i32,
    pub score: f32,
    /// 0–100 display closeness for the hovered image pixel.
    pub closeness_pct: f32,
    pub passes: bool,
}

pub(crate) fn score_passes(score: f32, method: MatchMethod, tolerance: f32) -> bool {
    if !score.is_finite() {
        return false;
    }
    if method.higher_is_better() {
        score >= tolerance
    } else {
        score <= tolerance
    }
}

/// 0–1 display strength for a raw score (matches hover closeness).
pub(crate) fn score_norm_for_display(score: f32, method: MatchMethod) -> f32 {
    if !score.is_finite() {
        return 0.0;
    }
    if method.higher_is_better() {
        score.clamp(0.0, 1.0)
    } else {
        1.0 - score.clamp(0.0, 1.0)
    }
}

/// User-facing closeness percentage for a raw match score.
pub(crate) fn closeness_percent(score: f32, method: MatchMethod) -> f32 {
    score_norm_for_display(score, method) * 100.0
}

pub(crate) const HEATMAP_VIZ_MARGIN: f32 = 0.12;

/// Whether a match position contributes to the pooled heatmap.
pub(crate) fn score_pools_in_heatmap(score: f32, method: MatchMethod, tolerance: f32) -> bool {
    if !score.is_finite() {
        return false;
    }
    if score_passes(score, method, tolerance) {
        return true;
    }
    if method.higher_is_better() {
        score >= tolerance - HEATMAP_VIZ_MARGIN
    } else {
        score <= tolerance + HEATMAP_VIZ_MARGIN
    }
}

#[inline]
fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Blue (weak) → yellow (mid) → green (strong) on normalized similarity.
pub(crate) fn similarity_rgb(norm: f32) -> (u8, u8, u8) {
    let t = norm.clamp(0.0, 1.0);
    if t < 0.5 {
        let u = t * 2.0;
        (
            lerp_u8(20, 230, u),
            lerp_u8(40, 210, u),
            lerp_u8(180, 40, u),
        )
    } else {
        let u = (t - 0.5) * 2.0;
        (
            lerp_u8(230, 30, u),
            lerp_u8(210, 230, u),
            lerp_u8(40, 70, u),
        )
    }
}

fn pixel_rgba(score: f32, norm: f32, method: MatchMethod, tolerance: f32) -> [u8; 4] {
    let (r, g, b) = similarity_rgb(norm);
    let mut alpha = (20.0 + norm * norm * 180.0) as u8;
    if score_passes(score, method, tolerance) {
        alpha = alpha.max(150);
    } else {
        // Fade near-misses so the user can see "almost" matches.
        let margin = if method.higher_is_better() {
            (score - (tolerance - 0.15)).max(0.0) / 0.15
        } else {
            ((tolerance + 0.15) - score).max(0.0) / 0.15
        };
        alpha = alpha.max((margin * 90.0) as u8);
    }
    [r, g, b, alpha]
}

const HEATMAP_PEAK_RADIUS: i32 = 4;

fn score_better(a: f32, b: f32, method: MatchMethod) -> bool {
    if method.higher_is_better() {
        a > b
    } else {
        a < b
    }
}

/// Display-sized pooling buffers the heatmap's peak kernels stamp into.
struct PeakCanvas {
    pooled: Vec<f32>,
    weight: Vec<f32>,
    image_w: usize,
    image_h: usize,
}

impl PeakCanvas {
    fn new(image_w: usize, image_h: usize, method: MatchMethod) -> Self {
        let init = if method.higher_is_better() {
            f32::NEG_INFINITY
        } else {
            f32::INFINITY
        };
        Self {
            pooled: vec![init; image_w * image_h],
            weight: vec![0.0; image_w * image_h],
            image_w,
            image_h,
        }
    }

    fn stamp_peak_kernel(&mut self, ox: i32, oy: i32, score: f32, method: MatchMethod) {
        let Self {
            pooled,
            weight,
            image_w,
            image_h,
        } = self;
        let (image_w, image_h) = (*image_w, *image_h);
        let r = HEATMAP_PEAK_RADIUS;
        let r2 = (r * r) as f32;
        for dy in -r..=r {
            for dx in -r..=r {
                let dist2 = (dx * dx + dy * dy) as f32;
                if dist2 > r2 {
                    continue;
                }
                let px = ox + dx;
                let py = oy + dy;
                if px < 0 || py < 0 || px as usize >= image_w || py as usize >= image_h {
                    continue;
                }
                let falloff = 1.0 - (dist2 / r2).sqrt();
                let idx = py as usize * image_w + px as usize;
                let cur = pooled[idx];
                if !cur.is_finite() || score_better(score, cur, method) {
                    pooled[idx] = score;
                    weight[idx] = falloff;
                } else if (score - cur).abs() <= f32::EPSILON {
                    weight[idx] = weight[idx].max(falloff);
                }
            }
        }
    }
}

/// How match-map coordinates map onto the display heatmap canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatmapStampMap {
    /// Factor applied before matching (`1.0` = full-res region).
    pub match_scale: f32,
    /// Search-area origin in source pixels.
    pub area_x0: f32,
    pub area_y0: f32,
    /// Source capture size.
    pub src_w: u32,
    pub src_h: u32,
    /// Display underlay size (heatmap texture / paint space).
    pub display_w: usize,
    pub display_h: usize,
}

impl HeatmapStampMap {
    /// Match map already lives in display pixels (`src` size == canvas).
    pub fn display_space(image_w: usize, image_h: usize) -> Self {
        Self {
            match_scale: 1.0,
            area_x0: 0.0,
            area_y0: 0.0,
            src_w: image_w.max(1) as u32,
            src_h: image_h.max(1) as u32,
            display_w: image_w,
            display_h: image_h,
        }
    }

    /// This map with a display no wider or taller than `side`, the most
    /// the GPU takes: a picture of several monitors can be more.
    fn within(self, side: usize) -> Self {
        let longest = self.display_w.max(self.display_h);
        if longest <= side {
            return self;
        }
        let shrink = |length: usize| (length * side / longest).max(1);
        Self {
            display_w: shrink(self.display_w),
            display_h: shrink(self.display_h),
            ..self
        }
    }

    /// Map a match-space peak into display underlay pixels.
    pub(crate) fn match_to_display(self, mx: i32, my: i32) -> (i32, i32) {
        let Self {
            match_scale,
            area_x0,
            area_y0,
            src_w,
            src_h,
            display_w,
            display_h,
        } = self;
        let (src_x, src_y) = if (match_scale - 1.0).abs() < f32::EPSILON || match_scale <= 0.0 {
            (mx, my)
        } else {
            (
                (mx as f32 / match_scale).round() as i32,
                (my as f32 / match_scale).round() as i32,
            )
        };
        let sx = src_w.max(1) as f32;
        let sy = src_h.max(1) as f32;
        let dx = ((area_x0 + src_x as f32) * display_w as f32 / sx).round() as i32;
        let dy = ((area_y0 + src_y as f32) * display_h as f32 / sy).round() as i32;
        (dx, dy)
    }

    /// Map a display underlay pixel into match-map space for hover pooling.
    pub(crate) fn display_to_match(self, ix: i32, iy: i32) -> Option<(i32, i32)> {
        let Self {
            match_scale,
            area_x0,
            area_y0,
            src_w,
            src_h,
            display_w,
            display_h,
        } = self;
        if display_w == 0 || display_h == 0 || src_w == 0 || src_h == 0 {
            return None;
        }
        let src_x = ix as f32 * src_w as f32 / display_w as f32;
        let src_y = iy as f32 * src_h as f32 / display_h as f32;
        let region_x = src_x - area_x0;
        let region_y = src_y - area_y0;
        if region_x < 0.0 || region_y < 0.0 {
            return None;
        }
        let mx = (region_x * match_scale).round() as i32;
        let my = (region_y * match_scale).round() as i32;
        Some((mx, my))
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

/// Build an RGBA heatmap the size of `stamp`'s display: compact peak
/// kernels at match origins, graded colormap. The summary's best
/// coordinates are match-space here; the preview maps them.
pub(crate) fn scores_to_heatmap_rgba(
    map: &MatchMap,
    scoring: Scoring,
    stamp: HeatmapStampMap,
) -> (Vec<u8>, MatchSummary) {
    let Scoring { method, tolerance } = scoring;
    let (image_w, image_h) = (stamp.display_w, stamp.display_h);
    let summary = compute_match_summary(map, method, tolerance);
    let mut rgba = vec![0u8; image_w * image_h * 4];
    if map.width == 0 || map.height == 0 || image_w == 0 || image_h == 0 {
        return (rgba, summary);
    }
    let mut canvas = PeakCanvas::new(image_w, image_h, method);
    for y in 0..map.height {
        for x in 0..map.width {
            let score = map.scores[y * map.width + x];
            if !score_pools_in_heatmap(score, method, tolerance) {
                continue;
            }
            let (ox, oy) = stamp.match_to_display(x as i32, y as i32);
            canvas.stamp_peak_kernel(ox, oy, score, method);
        }
    }
    for py in 0..image_h {
        for px in 0..image_w {
            let idx = py * image_w + px;
            let score = canvas.pooled[idx];
            if !score.is_finite() {
                continue;
            }
            let norm = score_norm_for_display(score, method);
            let mut px_rgba = pixel_rgba(score, norm, method, tolerance);
            px_rgba[3] = ((px_rgba[3] as f32) * canvas.weight[idx].clamp(0.0, 1.0)).round() as u8;
            if px_rgba[3] == 0 {
                continue;
            }
            let i = idx * 4;
            rgba[i..i + 4].copy_from_slice(&px_rgba);
        }
    }
    (rgba, summary)
}

/// Best template-match score covering image pixel `(px, py)` among
/// heatmap-pooled hits (strict passes and normed near-misses).
pub(super) fn pooled_score_at(
    map: &MatchMap,
    px: usize,
    py: usize,
    tmpl_w: usize,
    tmpl_h: usize,
    scoring: Scoring,
) -> Option<f32> {
    let Scoring { method, tolerance } = scoring;
    let mut best: Option<f32> = None;
    for my in 0..map.height {
        for mx in 0..map.width {
            if px < mx || py < my || px >= mx + tmpl_w || py >= my + tmpl_h {
                continue;
            }
            let score = map.scores[my * map.width + mx];
            if !score_pools_in_heatmap(score, method, tolerance) {
                continue;
            }
            best = Some(match best {
                None => score,
                Some(b) if method.higher_is_better() => b.max(score),
                Some(b) => b.min(score),
            });
        }
    }
    best
}

/// Hover probe at display pixel `(ix, iy)`.
pub(crate) fn hover_at_image(
    map: &MatchMap,
    (ix, iy): (i32, i32),
    tmpl_match_w: usize,
    tmpl_match_h: usize,
    scoring: Scoring,
    stamp: HeatmapStampMap,
) -> Option<MatchCheckHover> {
    let Scoring { method, tolerance } = scoring;
    if ix < 0 || iy < 0 {
        return None;
    }
    let (mx, my) = stamp.display_to_match(ix, iy)?;
    if mx < 0 || my < 0 {
        return None;
    }
    let score = pooled_score_at(
        map,
        mx as usize,
        my as usize,
        tmpl_match_w,
        tmpl_match_h,
        scoring,
    )?;
    let passes = score_passes(score, method, tolerance);
    Some(MatchCheckHover {
        x: ix,
        y: iy,
        score,
        closeness_pct: closeness_percent(score, method),
        passes,
    })
}

/// Hover inspection must not run while a drag is active (pan or click).
pub(crate) fn heatmap_hover_allowed(pointer_down: bool, pan_dragging: bool) -> bool {
    !pointer_down && !pan_dragging
}

/// Caption for the best-peak box when nothing clears tolerance.
pub(crate) fn no_match_box_caption(closeness_pct: f32) -> String {
    format!("{closeness_pct:.1}% · no match")
}

/// What the preview built from one search result, cached in
/// [`MatchCheckState`] until the inputs move.
#[derive(Clone)]
struct BuiltMatch {
    key: BuiltKey,
    summary: MatchSummary,
    matches: Vec<ToleranceMatch>,
    heatmap: egui::TextureHandle,
    underlay: Option<egui::TextureHandle>,
    scoring: Scoring,
    stamp: HeatmapStampMap,
    template_size: (u32, u32),
}

/// Cheap identity of one build: dims, scoring, stamp, and sampled
/// scores — a rematch that moves any of these rebuilds. (The app
/// replaces the whole result per match; samples catch the change.)
#[derive(Clone, PartialEq)]
struct BuiltKey {
    map_w: usize,
    map_h: usize,
    tolerance: u32,
    method: MatchMethod,
    stamp: HeatmapStampMap,
    first: u32,
    middle: u32,
    last: u32,
    hits: usize,
}

/// What a search found, and the region it looked in.
struct Found<'a> {
    map: &'a MatchMap,
    hits: &'a [Hit],
    template_size: (u32, u32),
    underlay: Option<&'a ImageBuf>,
}

/// The preview's cache and hover: view state owned by the showing
/// view. Call [`MatchCheckState::invalidate`] on a new result.
#[derive(Default)]
pub struct MatchCheckState {
    built: Option<BuiltMatch>,
    hover: Option<MatchCheckHover>,
}

impl MatchCheckState {
    pub fn invalidate(&mut self) {
        self.built = None;
        self.hover = None;
    }

    pub fn hover(&self) -> Option<&MatchCheckHover> {
        self.hover.as_ref()
    }

    fn ensure(
        &mut self,
        ctx: &egui::Context,
        found: &Found<'_>,
        scoring: Scoring,
        stamp: HeatmapStampMap,
    ) -> BuiltMatch {
        let Found {
            map,
            hits,
            template_size,
            underlay,
        } = *found;
        let key = BuiltKey {
            map_w: map.width,
            map_h: map.height,
            tolerance: scoring.tolerance.to_bits(),
            method: scoring.method,
            stamp,
            first: map.scores.first().map_or(0, |s| s.to_bits()),
            middle: map
                .scores
                .get(map.scores.len() / 2)
                .map_or(0, |s| s.to_bits()),
            last: map.scores.last().map_or(0, |s| s.to_bits()),
            hits: hits.len(),
        };
        if let Some(built) = &self.built {
            if built.key == key {
                return built.clone();
            }
        }
        let (rgba, mut summary) = scores_to_heatmap_rgba(map, scoring, stamp);
        let (best_dx, best_dy) = stamp.match_to_display(summary.best_x, summary.best_y);
        summary.best_x = best_dx;
        summary.best_y = best_dy;
        let matches = hits
            .iter()
            .filter(|hit| score_passes(hit.score, scoring.method, scoring.tolerance))
            .map(|hit| {
                let mx = (hit.x as f32 * stamp.match_scale).round() as i32;
                let my = (hit.y as f32 * stamp.match_scale).round() as i32;
                let (x, y) = stamp.match_to_display(mx, my);
                ToleranceMatch {
                    x,
                    y,
                    score: hit.score,
                }
            })
            .collect();
        let size = [stamp.display_w.max(1), stamp.display_h.max(1)];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
        let opts = egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let heatmap = ctx.load_texture("match-check-heatmap", image, opts);
        let built = BuiltMatch {
            key,
            summary,
            matches,
            heatmap,
            underlay: underlay.map(|region| {
                // Built with the match, so a picture looked at again and
                // again leaves no texture behind.
                let shown = (stamp.display_w as u32, stamp.display_h as u32);
                let image = if shown == (region.width(), region.height()) {
                    let size = [stamp.display_w, stamp.display_h];
                    egui::ColorImage::from_rgb(size, region.rgb())
                } else {
                    shrunk(region, shown)
                };
                ctx.load_texture("match-check-underlay", image, egui::TextureOptions::LINEAR)
            }),
            scoring,
            stamp,
            template_size,
        };
        self.built = Some(built.clone());
        built
    }
}

/// `region` at a smaller size.
fn shrunk(region: &ImageBuf, (width, height): (u32, u32)) -> egui::ColorImage {
    let from = image::FlatSamples {
        samples: region.rgb(),
        layout: image::flat::SampleLayout::row_major_packed(3, region.width(), region.height()),
        color_hint: None,
    };
    let from = from
        .as_view::<image::Rgb<u8>>()
        .expect("an image's bytes are its size");
    let to = image::imageops::thumbnail(&from, width, height);
    egui::ColorImage::from_rgb([width as usize, height as usize], to.as_raw())
}

/// The Match Check preview over one search result: captured region
/// (or checkerboard), heat map, tolerance boxes, legend. `hits`
/// are the search's peaks in region pixels; `template_size` is the
/// template at full scale; `stamp` maps match space to the
/// underlay's display pixels.
pub struct MatchCheckView<'a> {
    pub map: &'a MatchMap,
    pub hits: &'a [Hit],
    pub template_size: (u32, u32),
    pub scoring: Scoring,
    pub stamp: HeatmapStampMap,
    /// The region searched.
    pub underlay: Option<&'a ImageBuf>,
    pub zoom: &'a mut ImageViewState,
    pub state: &'a mut MatchCheckState,
}

impl View for MatchCheckView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let theme: &Theme = cx.theme();
        let (ui, _view_cx, _intents, _theme, _place, textures) = cx.parts();
        self.stamp = self.stamp.within(ui.ctx().input(|i| i.max_texture_side));
        let built = self.state.ensure(
            ui.ctx(),
            &Found {
                map: self.map,
                hits: self.hits,
                template_size: self.template_size,
                underlay: self.underlay,
            },
            self.scoring,
            self.stamp,
        );
        let available = ui.available_width();
        let box_size = egui::vec2(available, (available * 0.75).clamp(80.0, 240.0));
        let (rect, response) = ui.allocate_exact_size(box_size, egui::Sense::click_and_drag());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, "Match check"));
        let underlay = built.underlay.clone();
        let content = super::image_view::paint_image(
            ui.painter(),
            textures,
            theme,
            rect,
            underlay.as_ref(),
            self.zoom,
        );
        let pen = Pen::new(ui.painter());
        pen.image(built.heatmap.id(), content, full_uv(), egui::Color32::WHITE);
        let image_size = egui::vec2(
            self.stamp.display_w.max(1) as f32,
            self.stamp.display_h.max(1) as f32,
        );
        paint_tolerance_match_boxes(&pen, theme, content, image_size, &built);
        // Hover probe (never while a drag owns the pointer).
        let pointer_down = ui.input(|i| i.pointer.any_down());
        let hover_pos = heatmap_hover_allowed(pointer_down, self.zoom.is_pan_dragging())
            .then(|| ui.input(|i| i.pointer.hover_pos()))
            .flatten()
            .filter(|p| content.contains(*p));
        self.state.hover = None;
        if let Some(pos) = hover_pos {
            let at = super::image_view::image_to_screen(image_size, content).inverse() * pos;
            let (ix, iy) = (at.x.floor() as i32, at.y.floor() as i32);
            let tmpl_match_w = (self.template_size.0 as f32 * self.stamp.match_scale)
                .round()
                .max(1.0) as usize;
            let tmpl_match_h = (self.template_size.1 as f32 * self.stamp.match_scale)
                .round()
                .max(1.0) as usize;
            self.state.hover = hover_at_image(
                self.map,
                (ix, iy),
                tmpl_match_w,
                tmpl_match_h,
                self.scoring,
                self.stamp,
            );
        }
        if underlay.is_some() {
            super::image_view::handle_scroll_zoom(
                ui,
                rect,
                image_size,
                self.zoom,
                response.hovered(),
            );
            super::image_view::handle_pan_drag(&response, rect, image_size, self.zoom);
            super::image_view::handle_middle_pan(ui, &response, rect, image_size, self.zoom);
        }
        paint_legend(
            ui,
            theme,
            &built,
            self.state.hover.as_ref(),
            self.scoring,
            self.template_size,
            self.stamp,
        );
    }
}

fn paint_tolerance_match_boxes(
    pen: &Pen<'_>,
    theme: &Theme,
    content: egui::Rect,
    image_size: egui::Vec2,
    built: &BuiltMatch,
) {
    let scoring = built.scoring;
    let summary = &built.summary;
    let (tmpl_w, tmpl_h) = template_display_size(built.template_size, built.stamp);
    if tmpl_w == 0 || tmpl_h == 0 || !summary.best_score.is_finite() {
        return;
    }
    let to_screen = super::image_view::image_to_screen(image_size, content);
    let tmpl_size = egui::vec2(tmpl_w as f32, tmpl_h as f32);
    let match_rect = |x: f32, y: f32| {
        to_screen.transform_rect(egui::Rect::from_min_size(egui::pos2(x, y), tmpl_size))
    };
    let palette = theme.palette();
    if built.matches.is_empty() {
        if score_passes(summary.best_score, scoring.method, scoring.tolerance) {
            return;
        }
        let rect = match_rect(summary.best_x as f32, summary.best_y as f32);
        let color = to_egui_color(palette.viz_fail);
        pen.rect_stroke(
            rect,
            Points::measured(0.0),
            pen.stroke(Points::from(sqyre_theme::Line::Focus), color),
            egui::StrokeKind::Outside,
        );
        let pct = closeness_percent(summary.best_score, scoring.method);
        paint_match_box_caption(pen, theme, content, rect, &no_match_box_caption(pct), color);
        return;
    }
    for m in &built.matches {
        let is_best = m.x == summary.best_x && m.y == summary.best_y;
        let rect = match_rect(m.x as f32, m.y as f32);
        let color = to_egui_color(if is_best {
            palette.viz_pass
        } else {
            palette.viz_within
        });
        pen.rect_stroke(
            rect,
            Points::measured(0.0),
            pen.stroke(Points::measured(if is_best { 2.0 } else { 1.5 }), color),
            egui::StrokeKind::Outside,
        );
        if is_best {
            let pct = closeness_percent(m.score, scoring.method);
            paint_match_box_caption(pen, theme, content, rect, &format!("{pct:.1}%"), color);
        }
    }
}

fn template_display_size(template_size: (u32, u32), stamp: HeatmapStampMap) -> (usize, usize) {
    let sx = stamp.src_w.max(1) as f32;
    let sy = stamp.src_h.max(1) as f32;
    let w = ((template_size.0 as f32) * stamp.display_w as f32 / sx)
        .round()
        .max(1.0) as usize;
    let h = ((template_size.1 as f32) * stamp.display_h as f32 / sy)
        .round()
        .max(1.0) as usize;
    (w, h)
}

fn paint_match_box_caption(
    pen: &Pen<'_>,
    theme: &Theme,
    content: egui::Rect,
    box_rect: egui::Rect,
    text: &str,
    color: egui::Color32,
) {
    let font = egui::TextStyle::Small.resolve(&pen.ctx().global_style());
    let galley = pen.layout_no_wrap(text.to_owned(), font, color);
    let size = super::pill::pill_size(Measured::from_size(galley.size()), theme);
    let mut origin = egui::pos2(
        box_rect.center().x - size.x * 0.5,
        box_rect.min.y - size.y - 4.0,
    );
    if origin.y < content.min.y {
        origin.y = box_rect.min.y + 2.0;
    }
    origin.x = origin
        .x
        .clamp(content.min.x, (content.max.x - size.x).max(content.min.x));
    let badge = egui::Rect::from_min_size(origin, size);
    super::pill::paint_pill_galley(
        pen,
        badge,
        to_egui_color(theme.palette().scrim),
        galley,
        color,
        theme,
    );
}

fn paint_legend(
    ui: &mut egui::Ui,
    theme: &Theme,
    built: &BuiltMatch,
    hover: Option<&MatchCheckHover>,
    scoring: Scoring,
    template_size: (u32, u32),
    stamp: HeatmapStampMap,
) {
    let summary = &built.summary;
    let palette = theme.palette();
    crate::layout::centred_row(ui, |ui| {
        let (bar, _) = ui.allocate_exact_size(egui::vec2(120.0, 10.0), egui::Sense::hover());
        if ui.is_rect_visible(bar) {
            let n = 24usize;
            let w = bar.width() / n as f32;
            let pen = Pen::new(ui.painter());
            for i in 0..n {
                let t = i as f32 / (n - 1) as f32;
                let (r, g, b) = similarity_rgb(t);
                let seg = egui::Rect::from_min_size(
                    egui::pos2(bar.min.x + w * i as f32, bar.min.y),
                    egui::vec2(w.ceil(), bar.height()),
                );
                pen.rect_filled(seg, Points::measured(0.0), egui::Color32::from_rgb(r, g, b));
            }
        }
        ui.weak("weak → strong");
    });
    crate::layout::wrapped_row(ui, |ui| {
        if summary.best_score.is_finite() {
            let label = if summary.best_passes { "pass" } else { "fail" };
            let best_pct = closeness_percent(summary.best_score, scoring.method);
            ui.label(format!(
                "Best {best_pct:.1}% @ ({}, {}) ({label})",
                summary.best_x, summary.best_y
            ));
            ui.weak(format!("raw {:.4}", summary.best_score));
            ui.weak(format!("tolerance {:.0}%", scoring.tolerance * 100.0));
            if !built.matches.is_empty() {
                ui.weak(format!("{} match(es)", built.matches.len()));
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
        let (tmpl_w, tmpl_h) = template_display_size(template_size, stamp);
        ui.weak(format!("template {tmpl_w}×{tmpl_h}"));
        if summary.best_passes {
            ui.colored_label(to_egui_color(palette.viz_pass), "■ best match");
        } else if summary.best_score.is_finite() {
            ui.colored_label(to_egui_color(palette.viz_fail), "■ best (below tolerance)");
        }
        ui.colored_label(to_egui_color(palette.viz_within), "□ within tolerance");
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scoring(method: MatchMethod, tolerance: f32) -> Scoring {
        Scoring { method, tolerance }
    }

    fn map(w: usize, h: usize, scores: &[f32]) -> MatchMap {
        MatchMap {
            width: w,
            height: h,
            scores: scores.to_vec(),
        }
    }

    #[test]
    fn a_picture_wider_than_the_gpu_takes_is_shown_smaller_and_still_lines_up() {
        let wide = HeatmapStampMap::display_space(4000, 1000).within(2000);
        assert_eq!((wide.display_w, wide.display_h), (2000, 500));
        assert_eq!(wide.match_to_display(1000, 500), (500, 250));
        assert_eq!(wide.display_to_match(500, 250), Some((1000, 500)));
        let region = ImageBuf::new(4, 2, vec![90u8; 24]).expect("image");
        assert_eq!(shrunk(&region, (2, 1)).resolution(), [2, 1]);
    }

    #[test]
    fn heatmap_normed_higher_is_better() {
        let mut scores = vec![0.0f32; 11];
        scores[0] = 0.5;
        scores[10] = 1.0;
        let map = map(11, 1, &scores);
        let (rgba, summary) = scores_to_heatmap_rgba(
            &map,
            scoring(MatchMethod::CcoeffNormed, 0.9),
            HeatmapStampMap::display_space(11, 1),
        );
        assert_eq!(rgba.len(), 11 * 4);
        assert_eq!(rgba[3], 0, "weak origin should not paint");
        assert!(rgba[10 * 4 + 3] > 0, "strong peak should paint");
        assert!(summary.best_score > 0.99);
        assert_eq!(summary.best_x, 10);
    }

    #[test]
    fn heatmap_sqdiff_lower_is_better() {
        let mut scores = vec![1.0f32; 11];
        scores[0] = 0.1;
        scores[10] = 0.9;
        let map = map(11, 1, &scores);
        let (rgba, summary) = scores_to_heatmap_rgba(
            &map,
            scoring(MatchMethod::SqdiffNormed, 0.5),
            HeatmapStampMap::display_space(11, 1),
        );
        assert!(summary.best_score < 0.2);
        assert_eq!(summary.best_x, 0);
        assert!(rgba[3] > 0, "better match peak should paint");
        assert_eq!(
            rgba[10 * 4 + 3],
            0,
            "worse score outside tolerance should not paint"
        );
    }

    #[test]
    fn match_xy_maps_through_area_and_display_scale() {
        let stamp = HeatmapStampMap {
            match_scale: 1.0,
            area_x0: 10.0,
            area_y0: 20.0,
            src_w: 100,
            src_h: 100,
            display_w: 50,
            display_h: 50,
        };
        let (dx, dy) = stamp.match_to_display(4, 2);
        assert_eq!((dx, dy), (7, 11));
        let back = stamp.display_to_match(dx, dy).unwrap();
        assert_eq!(back, (4, 2));
    }

    #[test]
    fn match_xy_remaps_half_scale_peaks() {
        let stamp = HeatmapStampMap {
            match_scale: 0.5,
            area_x0: 0.0,
            area_y0: 0.0,
            src_w: 40,
            src_h: 20,
            display_w: 40,
            display_h: 20,
        };
        let (dx, dy) = stamp.match_to_display(4, 2);
        assert_eq!((dx, dy), (8, 4));
    }

    #[test]
    fn heatmap_peak_kernel_stays_compact() {
        let map = map(1, 1, &[1.0]);
        let (rgba, _) = scores_to_heatmap_rgba(
            &map,
            scoring(MatchMethod::CcoeffNormed, 0.9),
            HeatmapStampMap::display_space(20, 20),
        );
        let painted = rgba.chunks(4).filter(|p| p[3] > 0).count();
        assert!(painted > 0 && painted <= 81, "painted={painted}");
    }

    #[test]
    fn heatmap_fades_weak_scores() {
        let map = map(1, 1, &[0.1]);
        let (rgba, _) = scores_to_heatmap_rgba(
            &map,
            scoring(MatchMethod::CcoeffNormed, 0.95),
            HeatmapStampMap::display_space(4, 4),
        );
        assert_eq!(rgba[3], 0, "far below tolerance does not paint");
    }

    #[test]
    fn closeness_normed_is_absolute_percent() {
        assert_eq!(closeness_percent(0.5, MatchMethod::CcoeffNormed), 50.0);
        assert_eq!(closeness_percent(0.5, MatchMethod::SqdiffNormed), 50.0);
        assert_eq!(closeness_percent(0.0, MatchMethod::SqdiffNormed), 100.0);
    }

    #[test]
    fn no_match_box_caption_includes_percent_and_status() {
        assert_eq!(no_match_box_caption(42.0), "42.0% · no match");
    }

    #[test]
    fn heatmap_hover_skips_while_pointer_or_pan_drag_active() {
        assert!(heatmap_hover_allowed(false, false));
        assert!(!heatmap_hover_allowed(true, false));
        assert!(!heatmap_hover_allowed(false, true));
    }

    #[test]
    fn hover_pooled_across_template_footprint() {
        // Peak at (2,2) with a 3x3 template: pixels (2..5, 2..5) pool it.
        let mut scores = vec![0.0f32; 36];
        scores[2 * 6 + 2] = 0.99;
        let map = map(6, 6, &scores);
        let stamp = HeatmapStampMap::display_space(6, 6);
        let hit = hover_at_image(
            &map,
            (4, 4),
            3,
            3,
            scoring(MatchMethod::CcoeffNormed, 0.9),
            stamp,
        )
        .expect("pools the peak");
        assert!(hit.passes);
        assert_eq!(hit.score, 0.99);
        assert!(
            hover_at_image(
                &map,
                (0, 0),
                3,
                3,
                scoring(MatchMethod::CcoeffNormed, 0.9),
                stamp
            )
            .is_none(),
            "outside every footprint"
        );
    }

    #[test]
    fn hover_includes_heatmap_near_miss() {
        let mut scores = vec![0.0f32; 36];
        scores[3 * 6 + 3] = 0.85;
        let map = map(6, 6, &scores);
        let stamp = HeatmapStampMap::display_space(6, 6);
        let hit = hover_at_image(
            &map,
            (3, 3),
            1,
            1,
            scoring(MatchMethod::CcoeffNormed, 0.9),
            stamp,
        )
        .expect("near miss within viz margin pools");
        assert!(!hit.passes);
    }

    #[test]
    fn hover_skips_far_below_heatmap_margin() {
        let mut scores = vec![0.0f32; 36];
        scores[3 * 6 + 3] = 0.5;
        let map = map(6, 6, &scores);
        let stamp = HeatmapStampMap::display_space(6, 6);
        assert!(hover_at_image(
            &map,
            (3, 3),
            1,
            1,
            scoring(MatchMethod::CcoeffNormed, 0.9),
            stamp
        )
        .is_none());
    }
}
