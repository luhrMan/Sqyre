//! Template matching via OpenCV-compatible path:
//! normalized `TM_*_NORMED` methods, optional CV_8U binary mask, peak scan + spatial dedup.
//!
//! Blur uses PureCV (`gaussian_blur`, σ=0 → OpenCV ksize formula, `BORDER_REFLECT_101`).
//! `blur <= 0` means no blur — [`search_blur_kernel`] returns `0` and blurring is skipped.

mod blur;
mod corr_simd;
mod image;
mod peaks;
mod template;

pub use blur::{blur_image_owned, search_blur_kernel};
pub use corr_simd::{
    accumulate_corr_row, map_rgb_to_gray_u8, threshold_gray_in_place, PlanarF32, SparseTemplate,
};
pub use image::{ImageBuf, Point};
pub use peaks::{cluster_runs, find_peaks_for_method, Run, DEFAULT_CLOSE_MATCHES_DISTANCE};
pub use template::{
    clear_match_scratch, match_template, match_template_with_prepared, prepare_search,
    prepare_template, MatchError, PreparedTemplate, SearchPrep,
};

pub use sqyre_domain::{MatchMap, MatchMethod};

#[cfg(test)]
mod tests {
    use super::*;

    fn patterned_imagebuf(w: usize, h: usize) -> ImageBuf {
        let mut img = ImageBuf::new(w, h, 3, 40);
        for y in 0..h {
            for x in 0..w {
                let o = img.pixel_offset(x, y);
                img.data_mut()[o] = (x * 17 + y * 9) as u8;
                img.data_mut()[o + 1] = (x * 3 + y * 29) as u8;
                img.data_mut()[o + 2] = (255 - x * 11) as u8;
            }
        }
        img
    }

    fn matches(
        search: &ImageBuf,
        tmpl: &ImageBuf,
        threshold: f32,
        method: MatchMethod,
    ) -> Vec<Point> {
        let map = match_template(search, tmpl, None, method).unwrap();
        find_peaks_for_method(&map, threshold, DEFAULT_CLOSE_MATCHES_DISTANCE, method)
    }

    #[test]
    fn find_template_matches_exact_peak() {
        let tmpl = patterned_imagebuf(10, 10);
        let mut search = ImageBuf::new(50, 50, 3, 30);
        search.stamp(&tmpl, 15, 18);
        let hits = matches(&search, &tmpl, 0.7, MatchMethod::CcoeffNormed);
        assert!(
            hits.iter()
                .any(|p| (p.x - 15).abs() <= 2 && (p.y - 18).abs() <= 2),
            "expected peak near (15,18), got {hits:?}"
        );
    }

    #[test]
    fn find_template_matches_sqdiff_normed_peak() {
        let tmpl = patterned_imagebuf(10, 10);
        let mut search = ImageBuf::new(50, 50, 3, 30);
        search.stamp(&tmpl, 15, 18);
        let hits = matches(&search, &tmpl, 0.1, MatchMethod::SqdiffNormed);
        assert!(
            hits.iter()
                .any(|p| (p.x - 15).abs() <= 1 && (p.y - 18).abs() <= 1),
            "expected SQDIFF_NORMED peak near (15,18), got {hits:?}"
        );
    }
}
