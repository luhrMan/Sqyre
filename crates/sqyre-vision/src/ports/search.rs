//! Template and pixel search over this crate.

use super::{cause, match_image};
use crate::{
    find_pixels_clustered, search, ImageBuf as MatchImage, SearchRegion,
    DEFAULT_CLOSE_MATCHES_DISTANCE,
};
use parking_lot::Mutex;
use sqyre_domain::Percent;
use sqyre_ports::{
    Hit, ImageBuf, PixelInput, PixelSearch, SearchError, SearchInput, SearchOutput, TemplateSearch,
};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

/// Template and pixel search.
///
/// One capture is searched for many templates in a row (an item's
/// variants, a search's targets), so the last region is kept: its blur and
/// prepared search are built once, as [`SearchRegion`] intends. Each Rayon
/// worker keeps one of its own beside it, for the grid cells that an Image
/// Search looks in at the same time.
/// A region is the same one when it is the same pixels (the capture's own
/// shared buffer), not merely equal ones.
#[derive(Default)]
pub struct VisionSearch {
    /// By the Rayon worker that built it; `None` for any other thread.
    regions: Mutex<HashMap<Option<usize>, HeldRegion>>,
    pixels: Mutex<Option<Held<Arc<MatchImage>>>>,
}

struct HeldRegion {
    image: ImageBuf,
    blur: u32,
    region: Arc<SearchRegion>,
}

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
        let worker = rayon::current_thread_index();
        let held = {
            let regions = self.regions.lock();
            let kept = [regions.get(&None), regions.get(&worker)];
            let mut same = kept.into_iter().flatten();
            same.find(|h| h.blur == blur && same_pixels(&h.image, image))
                .map(|h| Arc::clone(&h.region))
        };
        if let Some(region) = held {
            return Ok(region);
        }
        let region = SearchRegion::new(match_image(image), i32::try_from(blur).unwrap_or(i32::MAX))
            .map_err(|e| SearchError::Backend {
                op: "blur the search area",
                source: cause(e),
            })?;
        let region = Arc::new(region);
        let built = HeldRegion {
            image: image.clone(),
            blur,
            region: Arc::clone(&region),
        };
        self.regions.lock().insert(worker, built);
        Ok(region)
    }

    fn pixels(&self, image: &ImageBuf) -> Arc<MatchImage> {
        if let Some(pixels) = Held::of(&self.pixels, image, |_| true) {
            return pixels;
        }
        let pixels = Arc::new(match_image(image));
        Held::keep(&self.pixels, image, Arc::clone(&pixels));
        pixels
    }
}

fn close_distance(d: Option<NonZeroU32>) -> i32 {
    match d {
        Some(d) => i32::try_from(d.get()).unwrap_or(i32::MAX),
        None => DEFAULT_CLOSE_MATCHES_DISTANCE,
    }
}

fn percent(scale: Percent<u32>) -> i32 {
    i32::try_from(scale.0).unwrap_or(i32::MAX)
}

impl TemplateSearch for VisionSearch {
    fn prepare(&self, region: &ImageBuf, blur: u32, scale: Percent<u32>) {
        // One that cannot be blurred fails each search in it, with the reason.
        if let Ok(region) = self.region(region, blur) {
            region.prepare(percent(scale));
        }
    }

    fn forget(&self) {
        self.regions.lock().clear();
        *self.pixels.lock() = None;
        crate::clear_search_cache();
    }

    fn search(&self, input: &SearchInput<'_>) -> Result<SearchOutput, SearchError> {
        let region = self.region(input.region, input.blur)?;
        let out = search(crate::SearchInput {
            region: &region,
            template: input.template,
            mask: input.mask,
            flip: input.flip,
            method: input.method,
            scale_percent: percent(input.scale),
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
            map: out.map,
        })
    }
}

fn search_error(e: crate::SearchError) -> SearchError {
    match e {
        crate::SearchError::Template { path, source } => SearchError::Template {
            path,
            source: cause(*source),
        },
        crate::SearchError::MaskLeavesNothing { path } => SearchError::MaskLeavesNothing { path },
        other => SearchError::Backend {
            op: "match the icon",
            source: cause(other),
        },
    }
}

impl PixelSearch for VisionSearch {
    fn find(&self, input: &PixelInput<'_>) -> Vec<(i32, i32)> {
        let pixels = self.pixels(input.region);
        find_pixels_clustered(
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
#[path = "search_tests.rs"]
mod search_tests;
