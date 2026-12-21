//! One template-file match: the per-template pipeline Image Search and the
//! Data Editor's Match Check both run, so the two cannot drift.

use crate::VisionError;
use crate::{
    get_cached_blurred_template, get_cached_image_mask, get_cached_prepared_template,
    scale_for_match,
};
use sqyre_match::{
    match_template_with_prepared, prepare_search, prepare_template, ImageBuf, MatchError, MatchMap,
    MatchMethod, SearchPrep,
};
use sqyre_next_domain::{Bounded, PlaneFlip, DEFAULT_MATCH_SCALE_PERCENT};
use std::path::Path;
use std::sync::Arc;

/// What to match: a template file (and optional mask) against a search image
/// already blurred with `blur_kernel`.
#[derive(Clone, Copy)]
pub struct TemplateMatchInput<'a> {
    pub search: &'a ImageBuf,
    /// `search`'s preparation, when the caller shares one across templates.
    /// Used at full scale only.
    pub search_prep: Option<&'a SearchPrep>,
    pub template_path: &'a Path,
    pub mask_path: Option<&'a Path>,
    pub blur_kernel: i32,
    pub plane_flip: PlaneFlip,
    pub method: MatchMethod,
    pub match_scale_percent: i32,
}

/// The loaded template and the match of it.
pub struct TemplateMatch {
    /// The blurred, flipped template at full size.
    pub template: Arc<ImageBuf>,
    pub mask: Option<Arc<Vec<u8>>>,
    /// A mask path was given but could not be read: the match ran unmasked.
    pub mask_missing: bool,
    /// Factor the match ran at; divide map coordinates by it for source pixels.
    pub scale: f32,
    /// Template size at that scale.
    pub match_size: (usize, usize),
    pub map: Result<MatchMap, TemplateMatchError>,
}

/// Why a loaded template could not be matched.
#[derive(Debug, thiserror::Error)]
pub enum TemplateMatchError {
    #[error("prepare template: {0}")]
    Prepare(#[source] MatchError),
    #[error("prepare template: {0}")]
    PrepareCached(#[source] VisionError),
    #[error(transparent)]
    Match(#[from] MatchError),
}

/// Load `input`'s template (and mask) through the caches and match it.
///
/// `Err` only when the template cannot be loaded. At full scale the prepared
/// template comes from the cache and the caller's search prep is reused;
/// below it, search, template and mask are scaled and prepared afresh.
pub fn match_template_file(input: TemplateMatchInput<'_>) -> Result<TemplateMatch, VisionError> {
    let template =
        get_cached_blurred_template(input.template_path, input.blur_kernel, input.plane_flip)?;
    let mask = input
        .mask_path
        .and_then(|p| get_cached_image_mask(p, template.height, template.width, input.plane_flip));
    let mask_missing = input.mask_path.is_some() && mask.is_none();
    let mask_bytes = mask.as_deref().map(Vec::as_slice);

    let percent = Bounded::MATCH_SCALE_PERCENT.clamp(input.match_scale_percent);
    let (scale, match_size, map) = if percent < DEFAULT_MATCH_SCALE_PERCENT {
        let scaled = scale_for_match(input.search, &template, mask_bytes, percent);
        let map = prepare_template(&scaled.template, scaled.mask.as_deref(), input.method)
            .map_err(TemplateMatchError::Prepare)
            .and_then(|prepared| {
                let search_prep = prepare_search(&scaled.search);
                Ok(match_template_with_prepared(
                    &scaled.search,
                    &scaled.template,
                    &prepared,
                    Some(&search_prep),
                )?)
            });
        let size = (scaled.template.width, scaled.template.height);
        (scaled.scale, size, map)
    } else {
        let map = get_cached_prepared_template(
            input.template_path,
            input.blur_kernel,
            input.plane_flip,
            &template,
            input.mask_path,
            mask_bytes,
            input.method,
        )
        .map_err(TemplateMatchError::PrepareCached)
        .and_then(|prepared| {
            Ok(match_template_with_prepared(
                input.search,
                &template,
                &prepared,
                input.search_prep,
            )?)
        });
        (1.0, (template.width, template.height), map)
    };
    Ok(TemplateMatch {
        template,
        mask,
        mask_missing,
        scale,
        match_size,
        map,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{remap_point_to_source, rgba_to_rgb_buf};
    use image::{Rgba, RgbaImage};
    use sqyre_match::find_peaks_for_method;

    /// Deterministic texture so a crop correlates in one place only.
    fn region() -> RgbaImage {
        RgbaImage::from_fn(96, 64, |x, y| {
            let v = ((x * 37 + y * 91 + x * y * 13) % 251) as u8;
            Rgba([v, v.wrapping_mul(3), v.wrapping_add(71), 255])
        })
    }

    fn best_peak(percent: i32) -> (sqyre_match::Point, TemplateMatch) {
        let region = region();
        let template = image::imageops::crop_imm(&region, 40, 18, 16, 12).to_image();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.png");
        template.save(&path).unwrap();
        let search = rgba_to_rgb_buf(&region);
        let matched = match_template_file(TemplateMatchInput {
            search: &search,
            search_prep: None,
            template_path: &path,
            mask_path: None,
            blur_kernel: 0,
            plane_flip: PlaneFlip::default(),
            method: MatchMethod::CcoeffNormed,
            match_scale_percent: percent,
        })
        .unwrap();
        let map = matched.map.as_ref().unwrap();
        let peaks = find_peaks_for_method(map, 0.5, 0, MatchMethod::CcoeffNormed);
        let best = *peaks.first().expect("a peak");
        (remap_point_to_source(best, matched.scale), matched)
    }

    #[test]
    fn full_scale_finds_the_crop_where_it_was_cut() {
        let (p, m) = best_peak(100);
        assert_eq!((p.x, p.y), (40, 18));
        assert_eq!(m.scale, 1.0);
        assert_eq!(m.match_size, (16, 12));
    }

    #[test]
    fn half_scale_finds_the_crop_near_where_it_was_cut() {
        let (p, m) = best_peak(50);
        assert!(m.scale < 1.0);
        assert_eq!((m.template.width, m.template.height), (16, 12));
        assert!((p.x - 40).abs() <= 2 && (p.y - 18).abs() <= 2, "{p:?}");
    }

    #[test]
    fn a_missing_template_is_a_load_error() {
        let search = ImageBuf::new(8, 8, 3, 0);
        let got = match_template_file(TemplateMatchInput {
            search: &search,
            search_prep: None,
            template_path: Path::new("/nonexistent/t.png"),
            mask_path: None,
            blur_kernel: 0,
            plane_flip: PlaneFlip::default(),
            method: MatchMethod::CcoeffNormed,
            match_scale_percent: 100,
        });
        assert!(got.is_err());
    }
}
