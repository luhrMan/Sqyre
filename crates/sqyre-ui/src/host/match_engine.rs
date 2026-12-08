//! Template matching for the Data Editor's match check, implemented by the
//! shell (the matcher and its template / mask caches stay out of the UI).

use std::path::Path;

use image::RgbaImage;
use sqyre_domain::{MatchMap, MatchMethod, PlaneFlip};
use sqyre_ports::PortError;

/// One match-check run: a template file against a captured search region.
pub struct MatchRequest<'a> {
    /// Exclusive search-area crop at capture resolution.
    pub region: &'a RgbaImage,
    pub template_path: &'a Path,
    pub mask_path: Option<&'a Path>,
    pub blur: i32,
    pub match_scale_percent: i32,
    pub method: MatchMethod,
    pub plane_flip: PlaneFlip,
}

/// Score map plus the geometry needed to draw it over the region.
pub struct MatchOutput {
    pub map: MatchMap,
    /// Template size at full (source) resolution.
    pub template_w: usize,
    pub template_h: usize,
    /// Template size in match-map space (after `match_scale`).
    pub template_match_w: usize,
    pub template_match_h: usize,
    /// Factor applied before matching (`1.0` = full resolution).
    pub match_scale: f32,
    /// A mask was configured but unreadable — matched unmasked.
    pub mask_missing: bool,
}

/// Template matching backend.
pub trait MatchEngine: Send + Sync {
    /// Blur, scale, and correlate the template (with optional mask) over the region.
    fn match_template(&self, req: MatchRequest<'_>) -> Result<MatchOutput, PortError>;

    /// Spatially clustered peaks at or past `threshold` in match-map space.
    fn peaks(
        &self,
        map: &MatchMap,
        threshold: f32,
        close_matches_distance: i32,
        method: MatchMethod,
    ) -> Vec<(i32, i32)>;
}
