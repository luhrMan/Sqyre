//! Optional match-scale percent: shrink search + template before correlating,
//! then remap peaks back to full-resolution coordinates.

use crate::image_util::resize_nearest;
use sqyre_match::{ImageBuf, Point};

/// `size` at `percent`, at least one pixel.
fn scaled(size: usize, percent: i32) -> usize {
    ((size as f32) * (percent as f32 / 100.0)).round().max(1.0) as usize
}

/// `img` at `percent` of its size.
pub(crate) fn scale_image(img: &ImageBuf, percent: i32) -> ImageBuf {
    let (width, height) = (scaled(img.width(), percent), scaled(img.height(), percent));
    resize_nearest(img, width, height)
}

/// A template's `mask`, one byte a pixel, scaled as the template is.
pub(crate) fn scale_mask(mask: &[u8], template: &ImageBuf, percent: i32) -> Vec<u8> {
    let mask = ImageBuf::from_raw(template.width(), template.height(), 1, mask.to_vec());
    scale_image(&mask, percent).into_data()
}

/// Map a peak from match-space back to the pre-scale search image.
pub fn remap_point_to_source(p: Point, scale: f32) -> Point {
    if (scale - 1.0).abs() < f32::EPSILON || scale <= 0.0 {
        return p;
    }
    Point {
        x: ((p.x as f32) / scale).round() as i32,
        y: ((p.y as f32) / scale).round() as i32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_percent_halves_and_remaps() {
        let template = ImageBuf::new(8, 4, 3, 2);
        let half = scale_image(&template, 50);
        assert_eq!((half.width(), half.height()), (4, 2));
        assert_eq!(scale_mask(&[255; 8 * 4], &template, 50), [255; 4 * 2]);
        let dot = scale_image(&ImageBuf::new(3, 3, 3, 1), 10);
        assert_eq!((dot.width(), dot.height()), (1, 1), "never nothing");
        let at = Point { x: 4, y: 2 };
        assert_eq!(remap_point_to_source(at, 0.5), Point { x: 8, y: 4 });
        assert_eq!(remap_point_to_source(at, 1.0), at);
    }
}
