//! Image search and pixel search over captured pixels.
//!
//! Every template search runs one implementation (I8): `sqyre_vision::search`,
//! reached through [`TemplateSearch`], which `sqyre-adapters` implements
//! (owner, 2026-12-12).

use crate::{BackendCause, ImageBuf};
use sqyre_domain::{Mask, MatchMap, MatchMethod, Percent, PlaneFlip, Rgb};
use std::num::NonZeroU32;
use std::path::Path;
use thiserror::Error;

/// One template matched against one captured region.
#[derive(Debug, Clone, Copy)]
pub struct SearchInput<'a> {
    /// The region searched, as captured (not yet blurred).
    pub region: &'a ImageBuf,
    /// The icon file searched for.
    pub template: &'a Path,
    /// The item's mask, when it has one: only the template's pixels it
    /// keeps are compared.
    pub mask: Option<&'a Mask>,
    /// The blur applied to region and template before matching; 0 for none.
    pub blur: u32,
    pub flip: PlaneFlip,
    pub method: MatchMethod,
    /// The scale the match runs at, of full size.
    pub scale: Percent<u32>,
    /// The least score a hit needs (the action's tolerance).
    pub threshold: f64,
    /// Hits within this many pixels of a kept hit are one hit; `None`
    /// for the matcher's own distance.
    pub close_distance: Option<NonZeroU32>,
}

/// One place the template was found, in the region's pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    /// The template's top-left corner.
    pub x: i32,
    pub y: i32,
    pub score: f32,
}

/// What a search found.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchOutput {
    /// Hits at or above the threshold, best first.
    pub hits: Vec<Hit>,
    /// The best score anywhere, hit or not; `None` when nothing could match.
    pub best: Option<f32>,
    /// The template's size at full scale.
    pub template_size: (u32, u32),
    /// Every score, at the scale the match ran at (Match Check's heat map).
    pub map: MatchMap,
}

/// Why a search could not run. A search that finds nothing is not an error.
#[derive(Debug, Clone, Error)]
pub enum SearchError {
    /// The template file could not be read.
    #[error("cannot read the icon {}", path.display())]
    Template {
        path: std::path::PathBuf,
        #[source]
        source: BackendCause,
    },
    /// The mask keeps no pixel of the template, so there is nothing to
    /// look for.
    #[error("the item's mask leaves nothing of the icon {} to look for", path.display())]
    MaskLeavesNothing { path: std::path::PathBuf },
    /// The matcher failed; `op` names the step.
    #[error("image search failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Matches templates against captured regions.
pub trait TemplateSearch: Send + Sync {
    fn search(&self, input: &SearchInput<'_>) -> Result<SearchOutput, SearchError>;

    /// Make `region`, blurred by `blur` and at `scale`, ready once for the
    /// many searches about to look in it at the same time.
    fn prepare(&self, region: &ImageBuf, blur: u32, scale: Percent<u32>);

    /// Forget every template kept from earlier searches: their
    /// files may have changed, or no search is coming.
    fn forget(&self);
}

/// A colour looked for in a captured region.
#[derive(Debug, Clone, Copy)]
pub struct PixelInput<'a> {
    pub region: &'a ImageBuf,
    pub color: Rgb,
    /// How far a pixel may differ and still count.
    pub tolerance: Percent<u32>,
    /// Matching pixels within this many pixels of a kept pixel are one
    /// find; `None` for the matcher's own distance.
    pub close_distance: Option<NonZeroU32>,
}

/// Finds a colour's pixels, one find per cluster.
pub trait PixelSearch: Send + Sync {
    /// Each cluster's first pixel, in the region's pixels, in row order.
    fn find(&self, input: &PixelInput<'_>) -> Vec<(i32, i32)>;
}
