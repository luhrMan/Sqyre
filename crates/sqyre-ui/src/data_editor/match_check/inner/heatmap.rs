//! Heatmap score pooling and RGBA conversion for MatchCheck.

use super::{
    compute_match_summary, score_norm_for_display, score_passes, MatchCheckHover, MatchSummary,
    Scoring,
};
use sqyre_domain::MatchMap;
use sqyre_domain::MatchMethod;

pub(super) const HEATMAP_VIZ_MARGIN: f32 = 0.12;

/// Whether a match position should contribute to the pooled heatmap overlay.
pub(super) fn score_pools_in_heatmap(score: f32, method: MatchMethod, tolerance: f32) -> bool {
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
pub(super) fn lerp_u8(a: u8, b: u8, t: f32) -> u8 {
    (a as f32 + (b as f32 - a as f32) * t).round() as u8
}

/// Blue (weak) → yellow (mid) → green (strong) on normalized similarity.
pub(super) fn similarity_rgb(norm: f32) -> (u8, u8, u8) {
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

pub(super) fn pixel_rgba(score: f32, norm: f32, method: MatchMethod, tolerance: f32) -> [u8; 4] {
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

pub(super) const HEATMAP_PEAK_RADIUS: i32 = 4;

/// Whether `a` is a better raw match score than `b` for `method`.
pub(super) fn score_better(a: f32, b: f32, method: MatchMethod) -> bool {
    if method.higher_is_better() {
        a > b
    } else {
        a < b
    }
}

/// Display-sized pooling buffers the heatmap's peak kernels stamp into.
struct PeakCanvas {
    /// Best raw score per display pixel.
    pooled: Vec<f32>,
    /// Max radial falloff for the pooled score.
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

    /// Stamp a compact soft kernel at match origin `(ox, oy)`.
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
#[derive(Clone, Copy, Debug)]
pub(crate) struct HeatmapStampMap {
    /// Factor applied before matching (`1.0` = full-res region).
    pub match_scale: f32,
    /// Search-area origin in source pixels.
    pub(crate) area_x0: f32,
    pub(crate) area_y0: f32,
    /// Source capture size.
    pub(crate) src_w: u32,
    pub(crate) src_h: u32,
    /// Display underlay size (heatmap texture / paint space).
    pub(crate) display_w: usize,
    pub(crate) display_h: usize,
}

impl HeatmapStampMap {
    /// Match map already lives in display pixels (`src` size == canvas).
    #[cfg(test)]
    pub(crate) fn display_space(image_w: usize, image_h: usize) -> Self {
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
        // Match space → source pixels (inverse of the pre-match downscale).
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

/// Build an RGBA heatmap the size of `stamp`'s display: compact peak kernels
/// at match origins, graded colormap.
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

/// User-facing closeness percentage for a raw match score.
pub(crate) fn closeness_percent(score: f32, method: MatchMethod) -> f32 {
    score_norm_for_display(score, method) * 100.0
}

/// Best template-match score covering image pixel `(px, py)` among heatmap-pooled hits
/// (strict passes and normed near-misses within [`HEATMAP_VIZ_MARGIN`]).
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

/// Hover probe at display underlay pixel `(ix, iy)` (anywhere under the cursor);
/// `tmpl_match_w`×`tmpl_match_h` is the template footprint in match-map space.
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
