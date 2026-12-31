//! Find-pixel scan, OCR preprocess and template search benches (no model
//! inference).
//!
//! Run: `cargo bench -p sqyre-vision` or `make bench`.

use criterion::{criterion_group, criterion_main, Criterion};
use rayon::prelude::*;
use sqyre_domain::{Mask, MaskShape, Percent, PlaneFlip};
use sqyre_match::MatchMethod;
use sqyre_match::{cluster_points, ImageBuf};
use sqyre_ports::TemplateSearch;
use sqyre_vision::{
    find_pixels, find_pixels_clustered, preprocess_for_ocr, search, OcrPreprocessOptions,
    SearchInput, SearchRegion, VisionSearch,
};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

/// Large flat region of the target color: matches nearly every pixel, but
/// collapses to a handful of clusters. This is the case that made the old
/// scan-then-cluster path allocate one `Point` per matching pixel.
fn flat_rgb(w: usize, h: usize, color: [u8; 3]) -> ImageBuf {
    let mut img = ImageBuf::new(w, h, 3, 0);
    for px in img.data_mut().as_chunks_mut::<3>().0 {
        px.copy_from_slice(&color);
    }
    img
}

fn noisy_rgb(w: usize, h: usize, seed: u64) -> ImageBuf {
    let mut seed = seed;
    let mut img = ImageBuf::new(w, h, 3, 0);
    for px in img.data_mut().iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *px = (seed % 200) as u8;
    }
    // One exact hit near the end so a full scan is required.
    let o = img.pixel_offset(w - 3, h - 2);
    img.data_mut()[o] = 0xcc;
    img.data_mut()[o + 1] = 0x33;
    img.data_mut()[o + 2] = 0x99;
    img
}

fn bench_vision(c: &mut Criterion) {
    let img = noisy_rgb(640, 480, 9);
    c.bench_function("find_pixels_640x480_exact", |b| {
        b.iter(|| find_pixels(black_box(&img), black_box("#cc3399"), black_box(0)));
    });

    // Worst case: every pixel matches. `find_pixels_clustered` streams runs into
    // the clusterer; the two-step form below materializes all 307k points first.
    let flat = flat_rgb(640, 480, [0xcc, 0x33, 0x99]);
    c.bench_function("find_pixels_clustered_640x480_flat", |b| {
        b.iter(|| find_pixels_clustered(black_box(&flat), black_box("#cc3399"), black_box(0), 10));
    });
    let flat_screen = flat_rgb(1920, 1080, [0xcc, 0x33, 0x99]);
    c.bench_function("find_pixels_clustered_1920x1080_flat", |b| {
        b.iter(|| find_pixels_clustered(black_box(&flat_screen), "#cc3399", 0, 10));
    });
    c.bench_function("find_pixels_then_cluster_640x480_flat", |b| {
        b.iter(|| {
            let pts = find_pixels(black_box(&flat), black_box("#cc3399"), black_box(0));
            cluster_points(&pts, 10)
        });
    });

    let ocr_src = noisy_rgb(320, 80, 11);
    let opts = OcrPreprocessOptions {
        grayscale: true,
        blur: true,
        blur_amount: 1,
        threshold: true,
        min_threshold: 0.0,
        threshold_otsu: true,
        threshold_invert: false,
        resize: false,
        resize_scale: 1.0,
    };
    c.bench_function("ocr_preprocess_320x80_gray_blur_otsu", |b| {
        b.iter(|| preprocess_for_ocr(black_box(&ocr_src), black_box(opts)).unwrap());
    });
}

/// Eight 16x12 icon files cut from a 160x120 frame, as one gate tick or
/// one Image Search matches its variants in one capture.
fn icons(frame: &ImageBuf, dir: &std::path::Path) -> Vec<PathBuf> {
    (0..8)
        .map(|i| {
            let (x0, y0) = (8 + i * 17, 10 + (i % 3) * 30);
            let crop = image::RgbImage::from_fn(16, 12, |x, y| {
                let o = frame.pixel_offset(x0 + x as usize, y0 + y as usize);
                image::Rgb([frame.data()[o], frame.data()[o + 1], frame.data()[o + 2]])
            });
            let path = dir.join(format!("icon{i}.png"));
            crop.save(&path).expect("save icon");
            path
        })
        .collect()
}

fn bench_search(c: &mut Criterion) {
    let frame = noisy_rgb(160, 120, 5);
    let dir = tempfile::tempdir().expect("dir");
    let paths = icons(&frame, dir.path());
    let method = MatchMethod::CcoeffNormed;
    let circle = Mask {
        shape: MaskShape::Circle,
        radius: Percent(40),
        inverse: true,
        ..Mask::default()
    };
    for (name, mask) in [
        ("search_8_variants_one_region_160x120_t16x12", None),
        (
            "search_8_masked_variants_one_region_160x120_t16x12",
            Some(&circle),
        ),
    ] {
        c.bench_function(name, |b| {
            b.iter(|| {
                let region = SearchRegion::new(frame.clone(), 3).unwrap();
                let mut found = 0;
                for path in &paths {
                    found += search(SearchInput {
                        region: &region,
                        template: path,
                        mask,
                        flip: PlaneFlip::None,
                        method,
                        scale_percent: 100,
                        threshold: 0.8,
                        close_distance: 0,
                    })
                    .unwrap()
                    .hits
                    .len();
                }
                black_box(found)
            });
        });
    }
}

/// Match scale is there to make a search of a whole screen faster.
fn bench_scaled_search(c: &mut Criterion) {
    let frame = noisy_rgb(1280, 720, 5);
    let dir = tempfile::tempdir().expect("dir");
    let paths = icons(&frame, dir.path());
    for scale_percent in [100, 75, 50] {
        c.bench_function(
            &format!("search_8_variants_1280x720_t16x12_scale_{scale_percent}"),
            |b| {
                b.iter(|| {
                    let region = SearchRegion::new(frame.clone(), 0).unwrap();
                    for path in &paths {
                        let input = SearchInput {
                            region: &region,
                            template: path,
                            mask: None,
                            flip: PlaneFlip::None,
                            method: MatchMethod::CcoeffNormed,
                            scale_percent,
                            threshold: 0.8,
                            close_distance: 0,
                        };
                        black_box(search(input).unwrap());
                    }
                });
            },
        );
    }
}

/// Items looked for in 10x6 cells of 64 pixels, as an Image Search over a
/// range of cells does it: one item after another, each in every cell at once.
/// Nothing is found, so no item takes a cell from the next.
fn bench_cells(c: &mut Criterion) {
    const CELL: u32 = 64;
    const GRID: (u32, u32) = (10, 6);
    let frame = noisy_rgb((CELL * GRID.0) as usize, (CELL * GRID.1) as usize, 5);
    let capture =
        sqyre_ports::ImageBuf::new(CELL * GRID.0, CELL * GRID.1, frame.data()).expect("capture");
    let dir = tempfile::tempdir().expect("dir");
    let paths = icons(&noisy_rgb(160, 120, 77), dir.path());
    let side = CELL as i32;
    let cells: Vec<_> = (0..GRID.0 * GRID.1)
        .map(|n| ((n % GRID.0) as i32, (n / GRID.0) as i32))
        .map(|(x, y)| sqyre_ports::DesktopRect::new(x * side, y * side, side, side))
        .collect();
    let search = VisionSearch::new();
    for items in [1, 4, 16] {
        c.bench_function(
            &format!("search_{items}_items_60_cells_64x64_t16x12"),
            |b| {
                b.iter(|| {
                    let crops: Vec<_> = cells.iter().filter_map(|&r| capture.crop(r)).collect();
                    for path in paths.iter().cycle().take(items) {
                        crops.par_iter().for_each(|region| {
                            let input = sqyre_ports::SearchInput {
                                region,
                                template: path,
                                mask: None,
                                blur: 5,
                                flip: PlaneFlip::None,
                                method: MatchMethod::CcoeffNormed,
                                scale: Percent(100),
                                threshold: 0.95,
                                close_distance: None,
                            };
                            black_box(search.search(&input).unwrap());
                        });
                    }
                });
            },
        );
    }
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1));
    targets = bench_vision, bench_search, bench_scaled_search, bench_cells
}
criterion_main!(benches);
