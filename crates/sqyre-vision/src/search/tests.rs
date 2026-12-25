use super::*;
use crate::{
    match_template_file, rgba_to_rgb_buf, with_search_cache_test_lock, TemplateMatchInput,
};
use image::{Rgba, RgbaImage};

fn region() -> RgbaImage {
    RgbaImage::from_fn(96, 64, |x, y| {
        let v = ((x * 37 + y * 91 + x * y * 13) % 251) as u8;
        Rgba([v, v.wrapping_mul(3), v.wrapping_add(71), 255])
    })
}

struct Fixture {
    _dir: tempfile::TempDir,
    template: PathBuf,
    mask: PathBuf,
    search: ImageBuf,
}

fn fixture() -> Fixture {
    let region = region();
    let dir = tempfile::tempdir().expect("dir");
    let template = dir.path().join("t.png");
    image::imageops::crop_imm(&region, 40, 18, 16, 12)
        .to_image()
        .save(&template)
        .expect("save template");
    let mask = dir.path().join("m.png");
    RgbaImage::from_fn(16, 12, |x, y| {
        if (x + y) % 5 == 0 {
            Rgba([0, 0, 0, 255])
        } else {
            Rgba([255, 255, 255, 255])
        }
    })
    .save(&mask)
    .expect("save mask");
    Fixture {
        search: rgba_to_rgb_buf(&region),
        _dir: dir,
        template,
        mask,
    }
}

/// What the executor composed before `search`: blur the frame, match the
/// file, find the peaks, map them back to full size.
fn old_composition(
    f: &Fixture,
    blur: i32,
    mask: Option<&Path>,
    method: MatchMethod,
    percent: i32,
    threshold: f32,
) -> (Vec<Point>, Vec<f32>) {
    let kernel = search_blur_kernel(blur);
    let blurred = blur_image_owned(f.search.clone(), kernel).expect("blur");
    let prep = (percent >= DEFAULT_MATCH_SCALE_PERCENT).then(|| prepare_search(&blurred));
    let matched = match_template_file(TemplateMatchInput {
        search: &blurred,
        search_prep: prep.as_ref(),
        template_path: &f.template,
        mask_path: mask,
        blur_kernel: kernel,
        plane_flip: PlaneFlip::default(),
        method,
        match_scale_percent: percent,
    })
    .expect("loads");
    let map = matched.map.expect("matches");
    let peaks = find_peaks_for_method(&map, threshold, 0, method)
        .into_iter()
        .map(|p| remap_point_to_source(p, matched.scale))
        .collect();
    (peaks, map.scores)
}

#[test]
fn search_finds_what_the_old_composition_found_for_every_choice() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        for method in MatchMethod::ALL.iter().copied() {
            let threshold = if method.higher_is_better() { 0.6 } else { 0.4 };
            for percent in [100, 50] {
                for masked in [false, true] {
                    for blur in [0, 3] {
                        let mask = masked.then_some(f.mask.as_path());
                        let (old_peaks, old_scores) =
                            old_composition(&f, blur, mask, method, percent, threshold);
                        let region = SearchRegion::new(f.search.clone(), blur).expect("region");
                        let out = search(SearchInput {
                            region: &region,
                            template: &f.template,
                            mask,
                            flip: PlaneFlip::default(),
                            method,
                            scale_percent: percent,
                            threshold,
                            close_distance: 0,
                        })
                        .expect("searches");
                        let case = format!("{method:?} {percent}% mask={masked} blur={blur}");
                        let mut peaks: Vec<Point> = out.hits.iter().map(|(p, _)| *p).collect();
                        let mut old_peaks = old_peaks;
                        let by_place = |p: &Point| (p.y, p.x);
                        // `search` orders hits by score; the set is the same.
                        peaks.sort_by_key(by_place);
                        old_peaks.sort_by_key(by_place);
                        assert_eq!(peaks, old_peaks, "{case}");
                        assert_eq!(out.map.scores, old_scores, "{case}");
                        assert_eq!(out.template_size, (16, 12), "{case}");
                        assert!(!out.mask_missing, "{case}");
                        if method == MatchMethod::CcoeffNormed && percent == 100 && blur == 0 {
                            let first = out.hits.first().map(|(p, _)| (p.x, p.y));
                            assert_eq!(first, Some((40, 18)), "{case}");
                        }
                    }
                }
            }
        }
    });
}

#[test]
fn hits_come_best_first_and_the_best_score_is_reported_hit_or_miss() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        let region = SearchRegion::new(f.search.clone(), 0).expect("region");
        let input = |threshold| SearchInput {
            region: &region,
            template: &f.template,
            mask: None,
            flip: PlaneFlip::default(),
            method: MatchMethod::CcoeffNormed,
            scale_percent: 100,
            threshold,
            close_distance: 0,
        };
        let hit = search(input(0.3)).expect("searches");
        assert!(hit.hits.len() > 1, "{:?}", hit.hits);
        assert!(hit.hits.windows(2).all(|w| w[0].1 >= w[1].1), "best first");
        assert_eq!(hit.best, Some(hit.hits[0].1));
        assert!(hit.hits[0].1 > 0.99, "{:?}", hit.hits[0]);
        assert_eq!((hit.hits[0].0.x, hit.hits[0].0.y), (40, 18));
        let miss = search(input(1.5)).expect("searches");
        assert!(miss.hits.is_empty());
        assert!(miss.best.is_some_and(|b| b > 0.99));
    });
}

#[test]
fn a_template_larger_than_the_region_is_a_miss_and_a_missing_one_an_error() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        let tiny = SearchRegion::new(ImageBuf::new(8, 8, 3, 0), 0).expect("region");
        let input = |template: &'static Path, region| SearchInput {
            region,
            template,
            mask: None,
            flip: PlaneFlip::default(),
            method: MatchMethod::CcoeffNormed,
            scale_percent: 100,
            threshold: 0.5,
            close_distance: 0,
        };
        let template: &'static Path = Box::leak(f.template.clone().into_boxed_path());
        let out = search(input(template, &tiny)).expect("a miss");
        assert!(out.hits.is_empty() && out.best.is_none());
        let err = search(input(Path::new("/nonexistent/t.png"), &tiny)).expect_err("missing");
        assert!(matches!(err, SearchError::Template { .. }), "{err}");
        assert!(std::error::Error::source(&err).is_some());
    });
}

#[test]
fn an_unreadable_mask_searches_unmasked_and_says_so() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        let region = SearchRegion::new(f.search.clone(), 0).expect("region");
        assert_eq!(region.image().width, 96);
        let out = search(SearchInput {
            region: &region,
            template: &f.template,
            mask: Some(Path::new("/nonexistent/m.png")),
            flip: PlaneFlip::default(),
            method: MatchMethod::CcoeffNormed,
            scale_percent: 100,
            threshold: 0.9,
            close_distance: 0,
        })
        .expect("searches");
        assert!(out.mask_missing);
        assert_eq!(out.hits.first().map(|(p, _)| (p.x, p.y)), Some((40, 18)));
    });
}
