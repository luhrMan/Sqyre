//! Template and pixel search over this crate.

use super::{cause, match_image};
use crate::{
    find_pixels_clustered, search, ImageBuf as MatchImage, SearchRegion,
    DEFAULT_CLOSE_MATCHES_DISTANCE,
};
use parking_lot::Mutex;
use sqyre_domain::Percent;
use sqyre_ports::{
    Hit, ImageBuf, PixelInput, PixelSearch, PixelsId, SearchError, SearchInput, SearchOutput,
    TemplateSearch,
};
use std::collections::HashMap;
use std::num::NonZeroU32;
use std::sync::Arc;

/// Template and pixel search.
///
/// One capture is searched for many templates in a row (an item's
/// variants, a search's targets), and so is each grid cell cut from it, so
/// their regions are kept: the blur and prepared search of each are built
/// once, as [`SearchRegion`] intends.
/// A region is the same one when it is the same pixels (the capture's or the
/// cell's own shared buffer), not merely equal ones.
#[derive(Default)]
pub struct VisionSearch {
    regions: Mutex<Regions>,
    pixels: Mutex<Option<Held<Arc<MatchImage>>>>,
}

/// The most bytes of regions kept beside the one searched last.
const MAX_REGION_BYTES: usize = 256 * 1024 * 1024;

/// The regions that may be searched again.
#[derive(Default)]
struct Regions {
    held: HashMap<RegionKey, HeldRegion>,
    /// What `held` adds up to.
    bytes: usize,
    /// Counts up with every use.
    clock: u64,
}

/// Which pixels a region was made of, and how. The [`HeldRegion`] keeps the
/// pixels, so no other image can come to have their id.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct RegionKey {
    pixels: PixelsId,
    blur: u32,
}

impl RegionKey {
    fn of(image: &ImageBuf, blur: u32) -> Self {
        Self {
            pixels: image.pixels_id(),
            blur,
        }
    }
}

struct HeldRegion {
    image: ImageBuf,
    region: Arc<SearchRegion>,
    /// Its size when it was last measured.
    bytes: usize,
    last_used: u64,
}

impl Regions {
    fn get(&mut self, key: RegionKey) -> Option<Arc<SearchRegion>> {
        self.clock += 1;
        let held = self.held.get_mut(&key)?;
        held.last_used = self.clock;
        Some(Arc::clone(&held.region))
    }

    /// Keep `region`, made of `image`, or answer with the one another search
    /// kept meanwhile. Regions whose pixels nobody else has any more go, as no
    /// search can ask for them again, and so do the same pixels at another
    /// blur. Those that go are the caller's to drop, once it has let go of the
    /// lock.
    fn keep(
        &mut self,
        key: RegionKey,
        image: &ImageBuf,
        region: SearchRegion,
    ) -> (Arc<SearchRegion>, Vec<HeldRegion>) {
        if let Some(kept) = self.get(key) {
            return (kept, Vec::new());
        }
        let done = self
            .held
            .extract_if(|other, held| other.pixels == key.pixels || !held.image.is_shared());
        let gone: Vec<_> = done.map(|(_, held)| held).collect();
        self.bytes -= gone.iter().map(|held| held.bytes).sum::<usize>();
        let region = Arc::new(region);
        let held = HeldRegion {
            image: image.clone(),
            region: Arc::clone(&region),
            bytes: 0,
            last_used: self.clock,
        };
        self.held.insert(key, held);
        (region, gone)
    }

    /// Take note that the region at `key` has grown to `bytes`, and let go of
    /// the longest unused others while all of them are over `max`: they are
    /// the caller's to drop, as [`Self::keep`]'s are.
    fn measured(&mut self, key: RegionKey, bytes: usize, max: usize) -> Vec<HeldRegion> {
        let mut gone = Vec::new();
        let Some(held) = self.held.get_mut(&key) else {
            return gone;
        };
        self.bytes = self.bytes - held.bytes + bytes;
        held.bytes = bytes;
        while self.bytes > max {
            let others = self.held.iter().filter(|(other, _)| **other != key);
            let oldest = others.min_by_key(|(_, held)| held.last_used);
            let Some(held) = oldest
                .map(|(&oldest, _)| oldest)
                .and_then(|oldest| self.held.remove(&oldest))
            else {
                break;
            };
            self.bytes -= held.bytes;
            gone.push(held);
        }
        gone
    }
}

struct Held<T> {
    image: ImageBuf,
    built: T,
}

impl<T: Clone> Held<T> {
    fn of(slot: &Mutex<Option<Self>>, image: &ImageBuf, same: impl Fn(&T) -> bool) -> Option<T> {
        slot.lock()
            .as_ref()
            .filter(|h| h.image.pixels_id() == image.pixels_id() && same(&h.built))
            .map(|h| h.built.clone())
    }

    fn keep(slot: &Mutex<Option<Self>>, image: &ImageBuf, built: T) {
        *slot.lock() = Some(Self {
            image: image.clone(),
            built,
        });
    }
}

impl VisionSearch {
    pub fn new() -> Self {
        Self::default()
    }

    fn region(&self, image: &ImageBuf, blur: u32) -> Result<Arc<SearchRegion>, SearchError> {
        let key = RegionKey::of(image, blur);
        if let Some(region) = self.regions.lock().get(key) {
            return Ok(region);
        }
        let region = SearchRegion::new(match_image(image), i32::try_from(blur).unwrap_or(i32::MAX))
            .map_err(|e| SearchError::Backend {
                op: "blur the search area",
                source: cause(e),
            })?;
        let (region, gone) = self.regions.lock().keep(key, image, region);
        drop(gone);
        Ok(region)
    }

    /// Count what a search built in `region`, made of `image`. One that
    /// another search is still building in is counted after that one.
    fn measure(&self, image: &ImageBuf, blur: u32, region: &SearchRegion) {
        if let Some(bytes) = region.approx_bytes() {
            let bytes = bytes + image.rgb().len();
            let key = RegionKey::of(image, blur);
            let gone = self.regions.lock().measured(key, bytes, MAX_REGION_BYTES);
            drop(gone);
        }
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
        if let Ok(built) = self.region(region, blur) {
            built.prepare(percent(scale));
            self.measure(region, blur, &built);
        }
    }

    fn forget(&self) {
        let gone = std::mem::take(&mut *self.regions.lock());
        drop(gone);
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
        });
        self.measure(input.region, input.blur, &region);
        let out = out.map_err(search_error)?;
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
