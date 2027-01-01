#![forbid(unsafe_code)]

//! `assets/icons/sqyre.png`, the icon the Linux packages install, is the app
//! icon the program draws from its SVG.

use std::path::{Path, PathBuf};

use image::RgbaImage;

const SIZE: u32 = 256;

/// How far a channel may be off: processors round the edges their own way.
const TOLERANCE: u8 = 2;

fn packaged() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/icons/sqyre.png")
}

fn drawn() -> RgbaImage {
    let (rgba, width, height) = sqyre_theme::app_icon::app_icon_rgba(SIZE, sqyre_theme::BRAND_GOLD)
        .expect("the app icon draws");
    RgbaImage::from_raw(width, height, rgba).expect("four bytes a pixel")
}

/// The most any channel differs, each colour weighed by its opacity.
fn difference(a: &RgbaImage, b: &RgbaImage) -> u8 {
    let weighed = |pixel: &image::Rgba<u8>| {
        let [r, g, b, a] = pixel.0.map(u16::from);
        [r * a / 255, g * a / 255, b * a / 255, a]
    };
    a.pixels()
        .zip(b.pixels())
        .flat_map(|(a, b)| {
            let (a, b) = (weighed(a), weighed(b));
            [0, 1, 2, 3].map(|i| a[i].abs_diff(b[i]))
        })
        .max()
        .map_or(0, |most| u8::try_from(most).unwrap_or(u8::MAX))
}

#[test]
fn the_packaged_icon_is_the_app_icon() {
    let packaged = image::open(packaged()).expect("sqyre.png").to_rgba8();
    assert_eq!(packaged.dimensions(), (SIZE, SIZE));
    let difference = difference(&packaged, &drawn());
    assert!(
        difference <= TOLERANCE,
        "sqyre.png is off by {difference}; draw it again with \
         `cargo test -p sqyre-app --test packaging_icon -- --ignored`"
    );
}

#[test]
#[ignore = "writes assets/icons/sqyre.png; run it after changing the SVG"]
fn draw_the_packaged_icon() {
    drawn().save(packaged()).expect("sqyre.png is written");
}
