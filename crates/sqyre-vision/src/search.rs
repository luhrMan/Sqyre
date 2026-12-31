//! One template search: what the executor's Image Search, Match Check and
//! the overlay gate each compose (blur, scale, cached template, mask,
//! match, peaks), as one call.
//!
//! A [`SearchRegion`] is a captured frame blurred once; every template
//! searched in it is blurred with the same kernel, so the two cannot
//! disagree, and its prepared search is built once for all of them.

use crate::image_util::flip_mask_u8;
use crate::match_scale::{remap_point_to_source, scale_image, scale_mask};
use crate::search_cache::{get_cached_blurred_template, get_cached_prepared_template};
use crate::VisionError;
use parking_lot::Mutex;
use sqyre_domain::{Bounded, Mask, PlaneFlip, DEFAULT_MATCH_SCALE_PERCENT};
use sqyre_match::{
    blur_image_owned, find_peaks_for_method, match_template_with_prepared, prepare_search,
    prepare_template, search_blur_kernel, ImageBuf, MatchError, MatchMap, MatchMethod, Point,
    SearchPrep,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use thiserror::Error;

/// A captured frame, blurred once, that templates are searched in.
pub struct SearchRegion {
    image: ImageBuf,
    kernel: i32,
    prep: OnceLock<SearchPrep>,
    /// The region at each match scale a template was searched for at.
    scaled: Mutex<HashMap<i32, Arc<OnceLock<ScaledRegion>>>>,
}

/// A [`SearchRegion`] at a match scale, ready to search.
struct ScaledRegion {
    image: ImageBuf,
    prep: SearchPrep,
    /// Its width over the region's, which finds are divided by.
    scale: f32,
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
            scaled: Mutex::default(),
        })
    }

    /// The blurred pixels.
    pub fn image(&self) -> &ImageBuf {
        &self.image
    }

    /// Approximate heap bytes kept so far, which grow with what is searched
    /// for; `None` while a part of it is being built.
    pub(crate) fn approx_bytes(&self) -> Option<usize> {
        let mut bytes = self.image.data().len();
        if let Some(prep) = self.prep.get() {
            bytes += prep.approx_bytes()?;
        }
        for slot in self.scaled.lock().values() {
            if let Some(scaled) = slot.get() {
                bytes += scaled.image.data().len() + scaled.prep.approx_bytes()?;
            }
        }
        Some(bytes)
    }

    /// Build what a search at `scale_percent` shares with the others now,
    /// before many need it at once.
    pub(crate) fn prepare(&self, scale_percent: i32) {
        match match_scale(scale_percent) {
            Some(percent) => {
                self.at_scale(percent).get_or_init(|| self.scaled(percent));
            }
            None => {
                self.prep();
            }
        }
    }

    /// Where the region at `percent` is kept once it is built.
    fn at_scale(&self, percent: i32) -> Arc<OnceLock<ScaledRegion>> {
        Arc::clone(self.scaled.lock().entry(percent).or_default())
    }

    fn scaled(&self, percent: i32) -> ScaledRegion {
        let image = scale_image(&self.image, percent);
        ScaledRegion {
            prep: prepare_search(&image),
            scale: image.width() as f32 / self.image.width().max(1) as f32,
            image,
        }
    }

    /// The prepared search, built on first need and shared by every
    /// full-scale template.
    fn prep(&self) -> &SearchPrep {
        self.prep.get_or_init(|| prepare_search(&self.image))
    }
}

/// The percent to scale both images to; `None` to match at full size.
fn match_scale(percent: i32) -> Option<i32> {
    let percent = Bounded::MATCH_SCALE_PERCENT.clamp(percent);
    (percent < DEFAULT_MATCH_SCALE_PERCENT).then_some(percent)
}

/// One template to find in a region, and how.
#[derive(Clone, Copy)]
pub struct SearchInput<'a> {
    pub region: &'a SearchRegion,
    pub template: &'a Path,
    /// The item's mask: only the pixels it keeps are compared.
    pub mask: Option<&'a Mask>,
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
        source: Box<VisionError>,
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
        source: Box<VisionError>,
    },
    /// Nothing of the icon would be compared, so it would match anywhere.
    #[error("the item's mask leaves nothing of the icon {} to look for", path.display())]
    MaskLeavesNothing { path: PathBuf },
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
                source: Box::new(source),
            }
        })?;
    let kept = input
        .mask
        .map(|mask| (mask, kept_pixels(mask, &template, input.flip)));
    // A mask that leaves nothing out is no mask: the search stays the fast one.
    let mask = kept
        .as_ref()
        .map(|(mask, kept)| (*mask, kept.as_slice()))
        .filter(|(_, kept)| kept.contains(&LEFT_OUT));
    let something_kept = |kept: Option<&[u8]>| match kept {
        Some(kept) if !kept.contains(&KEPT) => Err(SearchError::MaskLeavesNothing {
            path: path.to_path_buf(),
        }),
        _ => Ok(()),
    };
    let template_size = (template.width(), template.height());
    let (scale, matched) = if let Some(percent) = match_scale(input.scale_percent) {
        let mask = mask.map(|(_, kept)| scale_mask(kept, &template, percent));
        let template = scale_image(&template, percent);
        something_kept(mask.as_deref())?;
        let prepared =
            prepare_template(&template, mask.as_deref(), input.method).map_err(|source| {
                SearchError::Prepare {
                    path: path.to_path_buf(),
                    source,
                }
            })?;
        let slot = region.at_scale(percent);
        let scaled = slot.get_or_init(|| region.scaled(percent));
        let map =
            match_template_with_prepared(&scaled.image, &template, &prepared, Some(&scaled.prep));
        (scaled.scale, map)
    } else {
        something_kept(mask.map(|(_, kept)| kept))?;
        let prepared = get_cached_prepared_template(
            path,
            region.kernel,
            input.flip,
            &template,
            mask,
            input.method,
        )
        .map_err(|source| SearchError::PrepareCached {
            path: path.to_path_buf(),
            source: Box::new(source),
        })?;
        let prep = region.prep();
        if mask.is_none() {
            prep.warm_fft_for_template(&region.image, template.width(), template.height());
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
        map,
    })
}

/// How [`kept_pixels`] marks a pixel, as the matcher reads a mask.
const KEPT: u8 = 255;
const LEFT_OUT: u8 = 0;

/// The pixels `mask` keeps of `template`, row by row, mirrored with it.
fn kept_pixels(mask: &Mask, template: &ImageBuf, flip: PlaneFlip) -> Vec<u8> {
    let (width, height) = (template.width(), template.height());
    let keeps = mask.keeps(width, height);
    let mark = |x, y| if keeps(x, y) { KEPT } else { LEFT_OUT };
    let marks: Vec<u8> = (0..height)
        .flat_map(|y| (0..width).map(move |x| (x, y)))
        .map(|(x, y)| mark(x, y))
        .collect();
    flip_mask_u8(&marks, width, height, flip)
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
