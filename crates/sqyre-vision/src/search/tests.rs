use super::*;
use crate::image_util::{flip_image_buf, rgba_to_rgb_buf};
use crate::search_cache::with_search_cache_test_lock;
use image::{Rgba, RgbaImage};
use sqyre_domain::{MaskShape, Percent};

fn region() -> RgbaImage {
    RgbaImage::from_fn(96, 64, |x, y| {
        let v = ((x * 37 + y * 91 + x * y * 13) % 251) as u8;
        Rgba([v, v.wrapping_mul(3), v.wrapping_add(71), 255])
    })
}

struct Fixture {
    _dir: tempfile::TempDir,
    template: PathBuf,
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
    Fixture {
        search: rgba_to_rgb_buf(&region),
        _dir: dir,
        template,
    }
}

/// A circle over the icon's middle: `inverse` keeps only it.
fn circle(inverse: bool) -> Mask {
    Mask {
        shape: MaskShape::Circle,
        radius: Percent(40),
        inverse,
        ..Mask::default()
    }
}

#[test]
fn an_icon_is_found_where_it_was_cut_for_every_choice() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        for method in MatchMethod::ALL.iter().copied() {
            for percent in [100, 50] {
                for mask in [None, Some(circle(false)), Some(circle(true))] {
                    for blur in [0, 3] {
                        let region = SearchRegion::new(f.search.clone(), blur).expect("region");
                        let out = search(SearchInput {
                            region: &region,
                            template: &f.template,
                            mask: mask.as_ref(),
                            flip: PlaneFlip::default(),
                            method,
                            scale_percent: percent,
                            threshold: if method.higher_is_better() { 0.6 } else { 0.4 },
                            close_distance: 0,
                        })
                        .expect("searches");
                        let case = format!("{method:?} {percent}% {mask:?} blur={blur}");
                        assert_eq!(out.template_size, (16, 12), "{case}");
                        assert!(!out.hits.is_empty(), "{case}");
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

/// The fixture's frame with the icon mirrored by `flip` where it lies, and
/// every pixel of it inverted that `spoil` picks, by its place on the icon
/// as saved.
fn screen_with(flip: PlaneFlip, spoil: impl Fn(usize, usize) -> bool) -> ImageBuf {
    let (w, h) = (16, 12);
    let mut frame = region();
    let mut icon = image::imageops::crop_imm(&frame, 40, 18, w, h).to_image();
    for (x, y, pixel) in icon.enumerate_pixels_mut() {
        if spoil(x as usize, y as usize) {
            pixel.0 = pixel.0.map(|v| 255 - v);
        }
    }
    let seen = flip_image_buf(&rgba_to_rgb_buf(&icon), flip);
    for (i, rgb) in seen.data().as_chunks::<3>().0.iter().enumerate() {
        let (x, y) = (i as u32 % w, i as u32 / w);
        frame.put_pixel(40 + x, 18 + y, Rgba([rgb[0], rgb[1], rgb[2], 255]));
    }
    rgba_to_rgb_buf(&frame)
}

#[test]
fn a_masked_search_compares_only_what_the_mask_keeps() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        // Off centre, so a mask that is not mirrored with its icon misses.
        let shapes = [MaskShape::Circle, MaskShape::Rectangle].map(|shape| Mask {
            shape,
            center_x: Percent(30),
            center_y: Percent(35),
            base: Percent(50),
            height: Percent(60),
            radius: Percent(30),
            inverse: false,
        });
        for shape in shapes {
            for inverse in [false, true] {
                let mask = Mask {
                    inverse,
                    ..shape.clone()
                };
                let keeps = mask.keeps(16, 12);
                for flip in PlaneFlip::ALL.iter().copied() {
                    let score = |spoil: &dyn Fn(usize, usize) -> bool, mask: Option<&Mask>| {
                        let screen = screen_with(flip, spoil);
                        let region = SearchRegion::new(screen, 0).expect("region");
                        let out = search(SearchInput {
                            region: &region,
                            template: &f.template,
                            mask,
                            flip,
                            method: MatchMethod::CcoeffNormed,
                            scale_percent: 100,
                            threshold: 0.99,
                            close_distance: 0,
                        })
                        .expect("searches");
                        out.hits.first().map(|(p, _)| (p.x, p.y))
                    };
                    let case = format!("{mask:?} {flip:?}");
                    let left_out = |x, y| !keeps(x, y);
                    assert_eq!(score(&left_out, Some(&mask)), Some((40, 18)), "{case}");
                    assert_eq!(score(&left_out, None), None, "unmasked: {case}");
                    assert_eq!(score(&&keeps, Some(&mask)), None, "kept part: {case}");
                }
            }
        }
    });
}

#[test]
fn a_mask_that_leaves_nothing_is_an_error_and_one_that_leaves_all_is_none() {
    with_search_cache_test_lock(|| {
        crate::search_cache::clear_search_cache();
        let f = fixture();
        let region = SearchRegion::new(f.search.clone(), 0).expect("region");
        let run = |mask: Option<&Mask>, scale_percent| {
            search(SearchInput {
                region: &region,
                template: &f.template,
                mask,
                flip: PlaneFlip::default(),
                method: MatchMethod::SqdiffNormed,
                scale_percent,
                threshold: 0.1,
                close_distance: 0,
            })
        };
        let empty = |inverse| Mask {
            base: Percent(0),
            height: Percent(0),
            inverse,
            ..Mask::default()
        };
        for percent in [100, 50] {
            match run(Some(&empty(true)), percent) {
                Err(SearchError::MaskLeavesNothing { path }) => assert_eq!(path, f.template),
                other => panic!("{percent}%: {other:?}"),
            }
        }
        let plain = run(None, 100).expect("searches");
        let all = run(Some(&empty(false)), 100).expect("searches");
        assert_eq!(all.map.scores, plain.map.scores);
        let prepared = crate::search_cache::search_cache_stats().prepared;
        assert_eq!(prepared, 1, "both use the one unmasked icon");
    });
}

#[test]
fn an_edited_mask_is_used_by_the_next_search() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        let mask = circle(false);
        let keeps = mask.keeps(16, 12);
        let screen = screen_with(PlaneFlip::None, |x, y| !keeps(x, y));
        let region = SearchRegion::new(screen, 0).expect("region");
        let finds = |mask: &Mask| {
            let out = search(SearchInput {
                region: &region,
                template: &f.template,
                mask: Some(mask),
                flip: PlaneFlip::default(),
                method: MatchMethod::CcoeffNormed,
                scale_percent: 100,
                threshold: 0.99,
                close_distance: 0,
            });
            out.expect("searches").hits.len()
        };
        assert_eq!(finds(&mask), 1);
        assert_eq!(finds(&circle(true)), 0, "nothing was forgotten between");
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

/// A region is scaled once for all that is searched for in it, and finds
/// what a region of its own would.
#[test]
fn a_region_is_scaled_once_for_every_template() {
    with_search_cache_test_lock(|| {
        let f = fixture();
        let shared = SearchRegion::new(f.search.clone(), 0).expect("region");
        shared.prepare(50);
        let built = |percent| shared.at_scale(percent).get().map(std::ptr::from_ref);
        let half = built(50);
        assert!(half.is_some());
        for percent in [50, 75, 50, 100] {
            let look = |region: &SearchRegion| {
                let input = SearchInput {
                    region,
                    template: &f.template,
                    mask: None,
                    flip: PlaneFlip::default(),
                    method: MatchMethod::CcoeffNormed,
                    scale_percent: percent,
                    threshold: 0.6,
                    close_distance: 0,
                };
                search(input).expect("searches").hits
            };
            let own = SearchRegion::new(f.search.clone(), 0).expect("region");
            assert_eq!(look(&shared), look(&own), "{percent}");
        }
        assert_eq!(built(50), half, "not built again");
        assert_eq!(shared.scaled.lock().len(), 2, "50 and 75");
    });
}
