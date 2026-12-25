//! One template search: what the executor's Image Search, Match Check and
//! the overlay gate each compose (blur, scale, cached template and mask,
//! match, peaks), as one call.
//!
//! A [`SearchRegion`] is a captured frame blurred once; every template
//! searched in it is blurred with the same kernel, so the two cannot
//! disagree, and its prepared search is built once for all of them.

use crate::VisionError;
use crate::{
    get_cached_blurred_template, get_cached_image_mask, get_cached_prepared_template,
    remap_point_to_source, scale_for_match,
};
use sqyre_domain::{Bounded, PlaneFlip, DEFAULT_MATCH_SCALE_PERCENT};
use sqyre_match::{
    blur_image_owned, find_peaks_for_method, match_template_with_prepared, prepare_search,
    prepare_template, search_blur_kernel, ImageBuf, MatchError, MatchMap, MatchMethod, Point,
    SearchPrep,
};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use thiserror::Error;

/// A captured frame, blurred once, that templates are searched in.
pub struct SearchRegion {
    image: ImageBuf,
    kernel: i32,
    prep: OnceLock<SearchPrep>,
}

impl SearchRegion {
    /// `image` blurred by `blur` (0 for none; an even amount rounds up).
    pub fn new(image: ImageBuf, blur: i32) -> Result<Self, SearchError> {
        let kernel = search_blur_kernel(blur);
        let image = blur_image_owned(image, kernel).map_err(SearchError::Match)?;
        Ok(Self {
            image,
            kernel,
            prep: OnceLock::new(),
        })
    }

    /// The blurred pixels.
    pub fn image(&self) -> &ImageBuf {
        &self.image
    }

    /// Build the prepared search now, before many searches need it at once.
    pub(crate) fn prepare(&self) {
        self.prep();
    }

    /// The prepared search, built on first need and shared by every
    /// full-scale template.
    fn prep(&self) -> &SearchPrep {
        self.prep.get_or_init(|| prepare_search(&self.image))
    }
}

/// One template to find in a region, and how.
#[derive(Clone, Copy)]
pub struct SearchInput<'a> {
    pub region: &'a SearchRegion,
    pub template: &'a Path,
    /// The item's mask; a mask that cannot be read searches unmasked and
    /// says so in [`SearchOutput::mask_missing`].
    pub mask: Option<&'a Path>,
    pub flip: PlaneFlip,
    pub method: MatchMethod,
    /// Scale both images to this percent before matching (clamped to its
    /// bounds); 100 matches at full size.
    pub scale_percent: i32,
    /// The score a find must reach (or, for a difference method, stay
    /// under).
    pub threshold: f32,
    /// Finds closer than this are one; 0 for the matcher's own.
    pub close_distance: i32,
}

/// What a search found.
#[derive(Debug, Clone)]
pub struct SearchOutput {
    /// Each find's top-left, in the region's pixels at full size, best
    /// first.
    pub hits: Vec<(Point, f32)>,
    /// The best score in the map, hit or not (on a hit, the first hit's);
    /// `None` when no score is finite.
    pub best: Option<f32>,
    /// The template's size, in the region's pixels.
    pub template_size: (usize, usize),
    pub mask_missing: bool,
    /// The score map, at the matched scale.
    pub map: MatchMap,
}

/// Why a search could not run. A template larger than the region is a
/// miss, not an error.
#[derive(Debug, Error)]
pub enum SearchError {
    #[error("cannot read the icon {}", path.display())]
    Template {
        path: PathBuf,
        #[source]
        source: VisionError,
    },
    #[error("cannot prepare the icon {}", path.display())]
    Prepare {
        path: PathBuf,
        #[source]
        source: MatchError,
    },
    #[error("cannot prepare the icon {}", path.display())]
    PrepareCached {
        path: PathBuf,
        #[source]
        source: VisionError,
    },
    #[error(transparent)]
    Match(MatchError),
}

/// Find `input.template` in `input.region`.
pub fn search(input: SearchInput<'_>) -> Result<SearchOutput, SearchError> {
    let path = input.template;
    let region = input.region;
    let template =
        get_cached_blurred_template(path, region.kernel, input.flip).map_err(|source| {
            SearchError::Template {
                path: path.to_path_buf(),
                source,
            }
        })?;
    let mask = input
        .mask
        .and_then(|p| get_cached_image_mask(p, template.height, template.width, input.flip));
    let mask_missing = input.mask.is_some() && mask.is_none();
    let mask_bytes = mask.as_deref().map(Vec::as_slice);
    let template_size = (template.width, template.height);
    let percent = Bounded::MATCH_SCALE_PERCENT.clamp(input.scale_percent);
    let (scale, matched) = if percent < DEFAULT_MATCH_SCALE_PERCENT {
        let scaled = scale_for_match(&region.image, &template, mask_bytes, percent);
        let prepared = prepare_template(&scaled.template, scaled.mask.as_deref(), input.method)
            .map_err(|source| SearchError::Prepare {
                path: path.to_path_buf(),
                source,
            })?;
        let search_prep = prepare_search(&scaled.search);
        let map = match_template_with_prepared(
            &scaled.search,
            &scaled.template,
            &prepared,
            Some(&search_prep),
        );
        (scaled.scale, map)
    } else {
        let prepared = get_cached_prepared_template(
            path,
            region.kernel,
            input.flip,
            &template,
            input.mask,
            mask_bytes,
            input.method,
        )
        .map_err(|source| SearchError::PrepareCached {
            path: path.to_path_buf(),
            source,
        })?;
        let prep = region.prep();
        if mask_bytes.is_none() {
            prep.warm_fft_for_template(&region.image, template.width, template.height);
        }
        let map = match_template_with_prepared(&region.image, &template, &prepared, Some(prep));
        (1.0, map)
    };
    let map = match matched {
        Ok(map) => map,
        Err(MatchError::TemplateTooLarge { .. }) => {
            return Ok(SearchOutput {
                hits: Vec::new(),
                best: None,
                template_size,
                mask_missing,
                map: MatchMap {
                    width: 0,
                    height: 0,
                    scores: Vec::new(),
                },
            })
        }
        Err(e) => return Err(SearchError::Match(e)),
    };
    let peaks = find_peaks_for_method(&map, input.threshold, input.close_distance, input.method);
    let mut hits: Vec<(Point, f32)> = peaks
        .into_iter()
        .map(|p| {
            let at = p.y.max(0) as usize * map.width + p.x.max(0) as usize;
            let score = map.scores.get(at).copied().unwrap_or(f32::NAN);
            (remap_point_to_source(p, scale), score)
        })
        .collect();
    if input.method.higher_is_better() {
        hits.sort_by(|a, b| b.1.total_cmp(&a.1));
    } else {
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
    }
    // The best score anywhere is a peak whenever anything passed, so a hit
    // needs no second scan of the map.
    let best = match hits.first() {
        Some(&(_, score)) => Some(score),
        None => best_score(&map, input.method),
    };
    Ok(SearchOutput {
        hits,
        best,
        template_size,
        mask_missing,
        map,
    })
}

/// The map's best score by the method's polarity.
fn best_score(map: &MatchMap, method: MatchMethod) -> Option<f32> {
    let finite = map.scores.iter().copied().filter(|s| s.is_finite());
    if method.higher_is_better() {
        finite.reduce(f32::max)
    } else {
        finite.reduce(f32::min)
    }
}

#[cfg(test)]
mod tests;
