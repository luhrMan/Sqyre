//! [`MatchEngine`] over `sqyre-match` with `sqyre-vision`'s template / mask
//! caches — the same pipeline Image Search runs.

use sqyre_domain::{MatchMap, MatchMethod};
use sqyre_match::{
    blur_image_owned, find_peaks_for_method, match_template_with_prepared, prepare_search,
    prepare_template, search_blur_kernel,
};
use sqyre_ports::PortError;
use sqyre_ui::host::match_engine::{MatchEngine, MatchOutput, MatchRequest};
use sqyre_vision::{
    get_cached_blurred_template, get_cached_image_mask, rgba_to_rgb_buf, scale_for_match,
};

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct OsMatchEngine;

fn match_err(e: sqyre_match::MatchError) -> PortError {
    PortError::Message(e.to_string())
}

impl MatchEngine for OsMatchEngine {
    fn match_template(&self, req: MatchRequest<'_>) -> Result<MatchOutput, PortError> {
        let search = rgba_to_rgb_buf(req.region);
        let kernel = search_blur_kernel(req.blur);
        let search_blurred = if kernel > 0 {
            blur_image_owned(search, kernel).map_err(match_err)?
        } else {
            search
        };
        let template_full = get_cached_blurred_template(req.template_path, kernel, req.plane_flip)?;
        let mask_full = req.mask_path.and_then(|p| {
            get_cached_image_mask(p, template_full.height, template_full.width, req.plane_flip)
        });
        let mask_missing = req.mask_path.is_some() && mask_full.is_none();
        let scaled = scale_for_match(
            &search_blurred,
            template_full.as_ref(),
            mask_full.as_ref().map(|m| m.as_slice()),
            req.match_scale_percent,
        );
        let prepared = prepare_template(&scaled.template, scaled.mask.as_deref(), req.method)
            .map_err(match_err)?;
        let search_prep = prepare_search(&scaled.search);
        let map = match_template_with_prepared(
            &scaled.search,
            &scaled.template,
            &prepared,
            Some(&search_prep),
        )
        .map_err(match_err)?;
        Ok(MatchOutput {
            map,
            template_w: template_full.width,
            template_h: template_full.height,
            template_match_w: scaled.template.width,
            template_match_h: scaled.template.height,
            match_scale: scaled.scale,
            mask_missing,
        })
    }

    fn peaks(
        &self,
        map: &MatchMap,
        threshold: f32,
        close_matches_distance: i32,
        method: MatchMethod,
    ) -> Vec<(i32, i32)> {
        find_peaks_for_method(map, threshold, close_matches_distance, method)
            .into_iter()
            .map(|p| (p.x, p.y))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgba, RgbaImage};
    use sqyre_domain::PlaneFlip;

    /// Deterministic texture so the crop correlates in one place only.
    fn region() -> RgbaImage {
        RgbaImage::from_fn(48, 32, |x, y| {
            let v = ((x * 37 + y * 91 + x * y * 13) % 251) as u8;
            Rgba([v, v.wrapping_mul(3), v.wrapping_add(71), 255])
        })
    }

    #[test]
    fn finds_a_crop_of_the_region_where_it_was_cut() {
        let region = region();
        let template = image::imageops::crop_imm(&region, 20, 9, 8, 6).to_image();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.png");
        template.save(&path).unwrap();

        let out = OsMatchEngine
            .match_template(MatchRequest {
                region: &region,
                template_path: &path,
                mask_path: None,
                blur: 0,
                match_scale_percent: 100,
                method: MatchMethod::CcoeffNormed,
                plane_flip: PlaneFlip::default(),
            })
            .unwrap();
        assert_eq!((out.template_w, out.template_h), (8, 6));
        assert!(!out.mask_missing);
        let peaks = OsMatchEngine.peaks(&out.map, 0.95, 0, MatchMethod::CcoeffNormed);
        let scale = out.match_scale;
        assert!(
            peaks.iter().any(|&(x, y)| {
                (
                    (x as f32 / scale).round() as i32,
                    (y as f32 / scale).round() as i32,
                ) == (20, 9)
            }),
            "peaks {peaks:?} at scale {scale}"
        );
    }
}
