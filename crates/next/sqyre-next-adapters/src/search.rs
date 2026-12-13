//! Image Search and Find Pixel, over `sqyre_vision`.

use crate::map;
use parking_lot::Mutex;
use sqyre_next_domain::MatchMap;
use sqyre_next_ports::{
    Hit, ImageBuf, PixelInput, PixelSearch, SearchError, SearchInput, SearchOutput, TemplateSearch,
};
use sqyre_vision::SearchRegion;
use std::num::NonZeroU32;
use std::sync::Arc;

/// Template and pixel search.
///
/// One capture is searched for many templates in a row (an item's
/// variants, a search's targets), so the last region is kept: its blur and
/// prepared search are built once, as `sqyre_vision::SearchRegion` intends.
/// A region is the same one when it is the same pixels (the capture's own
/// shared buffer), not merely equal ones.
#[derive(Default)]
pub struct VisionSearch {
    region: Mutex<Option<HeldRegion>>,
    pixels: Mutex<Option<Held<Arc<sqyre_vision::ImageBuf>>>>,
}

/// A built region and the capture and blur it was built from.
struct HeldRegion {
    image: ImageBuf,
    blur: u32,
    region: Arc<SearchRegion>,
}

/// What was built from `image`. Holding `image` keeps its buffer alive, so
/// no later capture can reuse its address.
struct Held<T> {
    image: ImageBuf,
    built: T,
}

impl<T: Clone> Held<T> {
    fn of(slot: &Mutex<Option<Self>>, image: &ImageBuf, same: impl Fn(&T) -> bool) -> Option<T> {
        slot.lock()
            .as_ref()
            .filter(|h| same_pixels(&h.image, image) && same(&h.built))
            .map(|h| h.built.clone())
    }

    fn keep(slot: &Mutex<Option<Self>>, image: &ImageBuf, built: T) {
        *slot.lock() = Some(Self {
            image: image.clone(),
            built,
        });
    }
}

fn same_pixels(a: &ImageBuf, b: &ImageBuf) -> bool {
    a.width() == b.width() && a.height() == b.height() && std::ptr::eq(a.rgb(), b.rgb())
}

impl VisionSearch {
    pub fn new() -> Self {
        Self::default()
    }

    fn region(&self, image: &ImageBuf, blur: u32) -> Result<Arc<SearchRegion>, SearchError> {
        if let Some(held) = self
            .region
            .lock()
            .as_ref()
            .filter(|h| h.blur == blur && same_pixels(&h.image, image))
        {
            return Ok(Arc::clone(&held.region));
        }
        let region = SearchRegion::new(old_image(image), i32::try_from(blur).unwrap_or(i32::MAX))
            .map_err(|e| SearchError::Backend {
            op: "blur the search area",
            source: map::cause(e),
        })?;
        let region = Arc::new(region);
        *self.region.lock() = Some(HeldRegion {
            image: image.clone(),
            blur,
            region: Arc::clone(&region),
        });
        Ok(region)
    }

    fn pixels(&self, image: &ImageBuf) -> Arc<sqyre_vision::ImageBuf> {
        if let Some(pixels) = Held::of(&self.pixels, image, |_| true) {
            return pixels;
        }
        let pixels = Arc::new(old_image(image));
        Held::keep(&self.pixels, image, Arc::clone(&pixels));
        pixels
    }
}

/// The kept crate's image: interleaved RGB, copied once per region.
fn old_image(image: &ImageBuf) -> sqyre_vision::ImageBuf {
    let size = |n: u32| usize::try_from(n).unwrap_or(0);
    sqyre_vision::ImageBuf::from_raw(
        size(image.width()),
        size(image.height()),
        3,
        image.rgb().to_vec(),
    )
}

/// The ports name a distance in pixels: finds within it of a kept find
/// are one find. The matcher's clusterer drops points within its radius,
/// the same measure, so a named distance passes through unchanged (as
/// the old executor handed the setting to it); unset is the matcher's
/// own default, which the old executor substituted for its unset value.
fn close_distance(d: Option<NonZeroU32>) -> i32 {
    match d {
        Some(d) => i32::try_from(d.get()).unwrap_or(i32::MAX),
        None => sqyre_vision::DEFAULT_CLOSE_MATCHES_DISTANCE,
    }
}

impl TemplateSearch for VisionSearch {
    fn search(&self, input: &SearchInput<'_>) -> Result<SearchOutput, SearchError> {
        let region = self.region(input.region, input.blur)?;
        let out = sqyre_vision::search(sqyre_vision::SearchInput {
            region: &region,
            template: input.template,
            mask: input.mask,
            flip: map::flip::to_old(input.flip),
            method: map::method::to_old(input.method),
            scale_percent: i32::try_from(input.scale.0).unwrap_or(i32::MAX),
            // Scores are f32 in the matcher; a tolerance in 0..=1 fits.
            threshold: input.threshold as f32,
            close_distance: close_distance(input.close_distance),
        })
        .map_err(search_error)?;
        let size = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
        Ok(SearchOutput {
            hits: out
                .hits
                .iter()
                .map(|(p, score)| Hit {
                    x: p.x,
                    y: p.y,
                    score: *score,
                })
                .collect(),
            best: out.best,
            template_size: (size(out.template_size.0), size(out.template_size.1)),
            mask_missing: out.mask_missing,
            map: MatchMap {
                width: out.map.width,
                height: out.map.height,
                scores: out.map.scores,
            },
        })
    }
}

fn search_error(e: sqyre_vision::SearchError) -> SearchError {
    match e {
        sqyre_vision::SearchError::Template { path, source } => SearchError::Template {
            path,
            source: map::cause(source),
        },
        other => SearchError::Backend {
            op: "match the icon",
            source: map::cause(other),
        },
    }
}

impl PixelSearch for VisionSearch {
    fn find(&self, input: &PixelInput<'_>) -> Vec<(i32, i32)> {
        let pixels = self.pixels(input.region);
        sqyre_vision::find_pixels_clustered(
            &pixels,
            &format!("#{}", input.color.to_wire()),
            i32::try_from(input.tolerance.0).unwrap_or(i32::MAX),
            close_distance(input.close_distance),
        )
        .into_iter()
        .map(|p| (p.x, p.y))
        .collect()
    }
}

#[cfg(test)]
mod tests;
