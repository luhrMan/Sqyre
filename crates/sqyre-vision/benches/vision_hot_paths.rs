//! Find-pixel scan, OCR preprocess and template search benches (no model
//! inference).
//!
//! Run: `cargo bench -p sqyre-vision` or `make bench`.

use criterion::{criterion_group, criterion_main, Criterion};
use sqyre_match::MatchMethod;
use sqyre_match::{
    blur_image_owned, cluster_points, find_peaks_for_method, prepare_search, search_blur_kernel,
    ImageBuf,
};
use sqyre_next_domain::PlaneFlip;
use sqyre_vision::{
    find_pixels, find_pixels_clustered, match_template_file, preprocess_for_ocr, search,
    OcrPreprocessOptions, SearchInput, SearchRegion, TemplateMatchInput,
};
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Duration;

/// Large flat region of the target color: matches nearly every pixel, but
/// collapses to a handful of clusters. This is the case that made the old
/// scan-then-cluster path allocate one `Point` per matching pixel.
fn flat_rgb(w: usize, h: usize, color: [u8; 3]) -> ImageBuf {
    let mut img = ImageBuf::new(w, h, 3, 0);
    for px in img.data.as_chunks_mut::<3>().0 {
        px.copy_from_slice(&color);
    }
    img
}

fn noisy_rgb(w: usize, h: usize, seed: u64) -> ImageBuf {
    let mut seed = seed;
    let mut img = ImageBuf::new(w, h, 3, 0);
    for px in img.data.iter_mut() {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        *px = (seed % 200) as u8;
    }
    // One exact hit near the end so a full scan is required.
    let o = img.pixel_offset(w - 3, h - 2);
    img.data[o] = 0xcc;
    img.data[o + 1] = 0x33;
    img.data[o + 2] = 0x99;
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
                image::Rgb([frame.data[o], frame.data[o + 1], frame.data[o + 2]])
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
    // What the gate and Image Search composed by hand before `search`.
    c.bench_function("compose_8_variants_one_frame_160x120_t16x12", |b| {
        b.iter(|| {
            let kernel = search_blur_kernel(3);
            let blurred = blur_image_owned(frame.clone(), kernel).unwrap();
            let prep = prepare_search(&blurred);
            let mut found = 0;
            for path in &paths {
                let m = match_template_file(TemplateMatchInput {
                    search: &blurred,
                    search_prep: Some(&prep),
                    template_path: path,
                    mask_path: None,
                    blur_kernel: kernel,
                    plane_flip: PlaneFlip::None,
                    method,
                    match_scale_percent: 100,
                })
                .unwrap();
                found += find_peaks_for_method(&m.map.unwrap(), 0.8, 0, method).len();
            }
            black_box(found)
        });
    });
    c.bench_function("search_8_variants_one_region_160x120_t16x12", |b| {
        b.iter(|| {
            let region = SearchRegion::new(frame.clone(), 3).unwrap();
            let mut found = 0;
            for path in &paths {
                found += search(SearchInput {
                    region: &region,
                    template: path,
                    mask: None,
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

criterion_group! {
    name = benches;
    config = Criterion::default()
        .warm_up_time(Duration::from_millis(500))
        .measurement_time(Duration::from_secs(1));
    targets = bench_vision, bench_search
}
criterion_main!(benches);
