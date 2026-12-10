//! [`MatchEngine`] over [`sqyre_vision::match_template_file`], the same call
//! Image Search makes per template.

use sqyre_domain::{MatchMap, MatchMethod};
use sqyre_match::{blur_image_owned, find_peaks_for_method, search_blur_kernel};
use sqyre_ports::PortError;
use sqyre_ui::host::match_engine::{MatchEngine, MatchOutput, MatchRequest};
use sqyre_vision::{match_template_file, rgba_to_rgb_buf, TemplateMatchInput};

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct OsMatchEngine;

impl MatchEngine for OsMatchEngine {
    fn match_template(&self, req: MatchRequest<'_>) -> Result<MatchOutput, PortError> {
        let search = rgba_to_rgb_buf(req.region);
        let kernel = search_blur_kernel(req.blur);
        let search = if kernel > 0 {
            blur_image_owned(search, kernel).map_err(|e| PortError::Message(e.to_string()))?
        } else {
            search
        };
        let matched = match_template_file(TemplateMatchInput {
            search: &search,
            search_prep: None,
            template_path: req.template_path,
            mask_path: req.mask_path,
            blur_kernel: kernel,
            plane_flip: req.plane_flip,
            method: req.method,
            match_scale_percent: req.match_scale_percent,
        })?;
        let map = matched.map.map_err(|e| PortError::Message(e.to_string()))?;
        Ok(MatchOutput {
            map,
            template_w: matched.template.width,
            template_h: matched.template.height,
            template_match_w: matched.match_size.0,
            template_match_h: matched.match_size.1,
            match_scale: matched.scale,
            mask_missing: matched.mask_missing,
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
