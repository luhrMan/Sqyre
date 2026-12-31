use super::*;
use sqyre_domain::{MatchMethod, Percent, PlaneFlip, Rgb};
use std::path::Path;

/// A 64x48 frame with structure everywhere, and a 12x10 icon cut from it
/// at (30, 20).
fn frame_and_icon(dir: &Path) -> (ImageBuf, std::path::PathBuf) {
    let px = |x: u32, y: u32| {
        let v = ((x * 37 + y * 91 + x * y * 13) % 251) as u8;
        [v, v.wrapping_mul(3), v.wrapping_add(71)]
    };
    let (w, h) = (64, 48);
    let rgb: Vec<u8> = (0..h)
        .flat_map(|y| (0..w).flat_map(move |x| px(x, y)))
        .collect();
    let icon = image::RgbImage::from_fn(12, 10, |x, y| image::Rgb(px(30 + x, 20 + y)));
    let path = dir.join("icon.png");
    icon.save(&path).expect("save icon");
    (ImageBuf::new(w, h, rgb).expect("frame"), path)
}

fn input<'a>(region: &'a ImageBuf, template: &'a Path, blur: u32) -> SearchInput<'a> {
    SearchInput {
        region,
        template,
        mask: None,
        blur,
        flip: PlaneFlip::None,
        method: MatchMethod::CcoeffNormed,
        scale: Percent(100),
        threshold: 0.9,
        close_distance: None,
    }
}

#[test]
fn a_search_finds_the_icon_where_it_was_cut_with_its_score_and_size() {
    crate::search_cache::with_search_cache_test_lock(|| {
        let dir = tempfile::tempdir().expect("dir");
        let (frame, icon) = frame_and_icon(dir.path());
        let out = VisionSearch::new()
            .search(&input(&frame, &icon, 0))
            .expect("searches");
        assert_eq!(out.hits.first().map(|h| (h.x, h.y)), Some((30, 20)));
        assert!(out.hits[0].score > 0.99);
        assert_eq!(out.best, Some(out.hits[0].score));
        assert_eq!(out.template_size, (12, 10));
        assert_eq!((out.map.width, out.map.height), (53, 39));
    });
}

#[test]
fn one_capture_is_blurred_once_for_every_icon_and_a_new_capture_is_its_own() {
    crate::search_cache::with_search_cache_test_lock(|| {
        let dir = tempfile::tempdir().expect("dir");
        let (frame, icon) = frame_and_icon(dir.path());
        let search = VisionSearch::new();
        let first = search.region(&frame, 3).expect("region");
        let again = search.region(&frame.clone(), 3).expect("region");
        assert!(Arc::ptr_eq(&first, &again), "a clone shares its pixels");
        let other_blur = search.region(&frame, 5).expect("region");
        assert!(!Arc::ptr_eq(&first, &other_blur));
        let equal_copy =
            ImageBuf::new(frame.width(), frame.height(), frame.rgb().to_vec()).expect("copy");
        let copy = search.region(&equal_copy, 5).expect("region");
        assert!(
            !Arc::ptr_eq(&other_blur, &copy),
            "a new capture is never taken for an old one"
        );
        assert!(search.search(&input(&frame, &icon, 3)).is_ok());
    });
}

#[test]
fn a_missing_icon_is_a_template_error_with_its_path() {
    let frame = ImageBuf::new(8, 8, vec![0; 8 * 8 * 3]).expect("frame");
    let missing = Path::new("/nonexistent/icon.png");
    match VisionSearch::new().search(&input(&frame, missing, 0)) {
        Err(SearchError::Template { path, .. }) => assert_eq!(path, missing),
        other => panic!("{other:?}"),
    }
}

#[test]
fn pixels_of_the_colour_are_found_and_clustered() {
    let mut rgb = vec![0u8; 10 * 10 * 3];
    for (x, y) in [(2usize, 3usize), (3, 3), (8, 8)] {
        let at = (y * 10 + x) * 3;
        rgb[at..at + 3].copy_from_slice(&[0xcc, 0x33, 0x99]);
    }
    let region = ImageBuf::new(10, 10, rgb).expect("region");
    let pixels = VisionSearch::new();
    let find = |close| {
        pixels.find(&PixelInput {
            region: &region,
            color: Rgb::new(0xcc, 0x33, 0x99),
            tolerance: Percent(0),
            close_distance: NonZeroU32::new(close),
        })
    };
    assert_eq!(find(1), vec![(2, 3), (8, 8)], "{:?}", find(1));
    assert_eq!(find(5).len(), 2, "{:?}", find(5));
    assert_eq!(find(6), vec![(2, 3)], "{:?}", find(6));
    assert_eq!(find(0), vec![(2, 3)], "{:?}", find(0));
    assert!(pixels
        .find(&PixelInput {
            region: &region,
            color: Rgb::new(1, 2, 3),
            tolerance: Percent(0),
            close_distance: None,
        })
        .is_empty());
}

#[test]
fn a_replaced_icon_is_searched_for_once_the_old_one_is_forgotten() {
    crate::search_cache::with_search_cache_test_lock(|| {
        let dir = tempfile::tempdir().expect("dir");
        let (frame, icon) = frame_and_icon(dir.path());
        let search = VisionSearch::new();
        let at = |search: &VisionSearch| {
            let out = search.search(&input(&frame, &icon, 0)).expect("searches");
            out.hits.first().map(|h| (h.x, h.y))
        };
        assert_eq!(at(&search), Some((30, 20)));
        // Another cut of the frame, saved over the icon.
        let other = image::RgbImage::from_fn(12, 10, |x, y| {
            let i = ((5 + y) * frame.width() + 8 + x) as usize * 3;
            image::Rgb([frame.rgb()[i], frame.rgb()[i + 1], frame.rgb()[i + 2]])
        });
        other.save(&icon).expect("save over");
        search.forget();
        assert_eq!(at(&search), Some((8, 5)));
    });
}

/// Every cell of a cold search builds the same icon, mask and cell preps on
/// the pool, whose workers take up other cells while they wait: none may
/// wait for a build its own thread is in the middle of.
#[test]
fn cells_searched_at_once_find_what_one_after_another_does() {
    use rayon::prelude::*;
    crate::search_cache::with_search_cache_test_lock(|| {
        let dir = tempfile::tempdir().expect("dir");
        let (frame, icon) = frame_and_icon(dir.path());
        let mask = sqyre_domain::Mask {
            shape: sqyre_domain::MaskShape::Circle,
            radius: Percent(20),
            ..Default::default()
        };
        let cells: Vec<sqyre_ports::DesktopRect> = (0..64)
            .map(|n| sqyre_ports::DesktopRect::new(n % 32, n % 24, 32, 24))
            .collect();
        let search = VisionSearch::new();
        let look = |cell: &sqyre_ports::DesktopRect| {
            let region = frame.crop(*cell).expect("inside");
            let input = SearchInput {
                mask: Some(&mask),
                ..input(&region, &icon, 3)
            };
            search.search(&input).expect("searches").hits
        };
        let one_by_one: Vec<_> = cells.iter().map(look).collect();
        assert!(one_by_one.iter().any(|hits| !hits.is_empty()));
        for _ in 0..20 {
            search.forget();
            let at_once: Vec<_> = cells.par_iter().map(look).collect();
            assert_eq!(at_once, one_by_one);
        }
    });
}

#[test]
fn a_prepared_region_is_the_one_every_worker_searches() {
    let dir = tempfile::tempdir().expect("dir");
    let (frame, _) = frame_and_icon(dir.path());
    let search = VisionSearch::new();
    search.prepare(&frame, 3, Percent(75));
    let prepared = search.region(&frame, 3).expect("region");
    let seen = rayon::broadcast(|_| search.region(&frame, 3).expect("region"));
    assert!(seen.iter().all(|region| Arc::ptr_eq(region, &prepared)));
}
