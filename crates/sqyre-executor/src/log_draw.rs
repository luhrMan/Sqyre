//! RGB drawing helpers for executor debug log overlays.

use sqyre_match::ImageBuf;
use sqyre_ports::{ImageAnnotation, LogImage};

/// Default cap on the long edge when storing log images (keeps UI memory bounded).
pub(crate) const DEFAULT_LOG_IMAGE_MAX_EDGE: usize = 640;

/// One image step of an item-pipeline log entry.
pub(crate) struct PipelineStep<'a> {
    pub(crate) label: &'a str,
    pub(crate) image: &'a ImageBuf,
    /// Marks with rects in `image` pixels; scaled with the image when it is
    /// stored downscaled.
    pub(crate) marks: Vec<ImageAnnotation>,
}

impl<'a> PipelineStep<'a> {
    /// An unmarked step.
    pub(crate) fn new(label: &'a str, image: &'a ImageBuf) -> Self {
        Self {
            label,
            image,
            marks: Vec::new(),
        }
    }

    /// The stored log image, its marks scaled to it.
    pub(crate) fn to_log_image(&self, max_edge: usize) -> Option<LogImage> {
        let mut log = image_buf_to_log_image(self.label.to_string(), self.image, max_edge)?;
        log.annotations = self
            .marks
            .iter()
            .map(|m| ImageAnnotation {
                rect: scale_rect_for_log(m.rect, self.image.width, self.image.height, max_edge),
                ..m.clone()
            })
            .collect();
        Some(log)
    }
}

/// Convert a match buffer to RGBA log pixels (downscaled if needed).
pub(crate) fn image_buf_to_log_image(
    label: String,
    image: &ImageBuf,
    max_edge: usize,
) -> Option<LogImage> {
    if image.width == 0 || image.height == 0 {
        return None;
    }
    let scaled = downscale_for_log(image, max_edge);
    let rgba = image_buf_to_rgba(&scaled);
    LogImage::from_rgba(label, scaled.width as u32, scaled.height as u32, rgba)
}

/// Scale applied by [`image_buf_to_log_image`]: `1.0` when the image fits under
/// the log cap, else `max_edge / long_edge`. Multiply source-space
/// rects by this to address pixels inside the stored [`LogImage`].
pub(crate) fn log_image_scale(width: usize, height: usize, max_edge: usize) -> f64 {
    let long = width.max(height).max(1);
    let cap = max_edge.max(1);
    if long <= cap {
        1.0
    } else {
        cap as f64 / long as f64
    }
}

/// Rect `(l, t, r, b)` in source pixels → same rect in the stored log image,
/// clamped to the stored bounds (find markers may extend past the frame).
pub(crate) fn scale_rect_for_log(
    rect: (i32, i32, i32, i32),
    src_w: usize,
    src_h: usize,
    max_edge: usize,
) -> (i32, i32, i32, i32) {
    let s = log_image_scale(src_w, src_h, max_edge);
    let (l, t, r, b) = rect;
    let scaled = if (s - 1.0).abs() < f64::EPSILON {
        (l, t, r, b)
    } else {
        (
            (l as f64 * s).round() as i32,
            (t as f64 * s).round() as i32,
            (r as f64 * s).round() as i32,
            (b as f64 * s).round() as i32,
        )
    };
    let (dl, dt, dr, db) = scaled;
    let w = ((src_w as f64) * s).round().max(1.0) as i32;
    let h = ((src_h as f64) * s).round().max(1.0) as i32;
    (
        dl.clamp(0, w),
        dt.clamp(0, h),
        dr.clamp(0, w),
        db.clamp(0, h),
    )
}

fn downscale_for_log(img: &ImageBuf, max_edge: usize) -> ImageBuf {
    let long = img.width.max(img.height);
    let cap = max_edge.max(1);
    if long <= cap {
        return img.clone();
    }
    let scale = cap as f64 / long as f64;
    let nw = ((img.width as f64) * scale).round().max(1.0) as usize;
    let nh = ((img.height as f64) * scale).round().max(1.0) as usize;
    nearest_resize(img, nw, nh)
}

fn nearest_resize(img: &ImageBuf, nw: usize, nh: usize) -> ImageBuf {
    let ch = img.channels;
    let mut data = vec![0u8; nw * nh * ch];
    for y in 0..nh {
        let sy = (y * img.height / nh).min(img.height - 1);
        for x in 0..nw {
            let sx = (x * img.width / nw).min(img.width - 1);
            let si = img.pixel_offset(sx, sy);
            let di = (y * nw + x) * ch;
            data[di..di + ch].copy_from_slice(&img.data[si..si + ch]);
        }
    }
    ImageBuf::from_raw(nw, nh, ch, data)
}

fn image_buf_to_rgba(img: &ImageBuf) -> Vec<u8> {
    let n = img.width * img.height;
    let mut out = Vec::with_capacity(n * 4);
    match img.channels {
        1 => {
            for &v in &img.data {
                out.extend_from_slice(&[v, v, v, 255]);
            }
        }
        3 => {
            for i in 0..n {
                let o = i * 3;
                out.extend_from_slice(&[img.data[o], img.data[o + 1], img.data[o + 2], 255]);
            }
        }
        _ => {
            for _ in 0..n {
                out.extend_from_slice(&[0, 0, 0, 255]);
            }
        }
    }
    out
}

/// Draw axis-aligned rectangles on a 3-channel RGB buffer (clips to bounds).
pub fn draw_rect_rgb(img: &mut ImageBuf, x0: i32, y0: i32, x1: i32, y1: i32, rgb: [u8; 3]) {
    if img.channels != 3 {
        return;
    }
    let w = img.width as i32;
    let h = img.height as i32;
    let left = x0.min(x1).clamp(0, w - 1);
    let right = x0.max(x1).clamp(0, w - 1);
    let top = y0.min(y1).clamp(0, h - 1);
    let bottom = y0.max(y1).clamp(0, h - 1);
    for x in left..=right {
        put_rgb(img, x, top, rgb);
        put_rgb(img, x, bottom, rgb);
    }
    for y in top..=bottom {
        put_rgb(img, left, y, rgb);
        put_rgb(img, right, y, rgb);
    }
}

fn put_rgb(img: &mut ImageBuf, x: i32, y: i32, rgb: [u8; 3]) {
    if x < 0 || y < 0 || x as usize >= img.width || y as usize >= img.height {
        return;
    }
    let i = img.pixel_offset(x as usize, y as usize);
    img.data[i] = rgb[0];
    img.data[i + 1] = rgb[1];
    img.data[i + 2] = rgb[2];
}

/// Crop a padded region around a template match (for logs); returns the crop
/// and the match rect `(l, t, r, b)` (half-open) in crop pixels.
pub(crate) fn crop_match_preview(
    search: &ImageBuf,
    x: i32,
    y: i32,
    tw: i32,
    th: i32,
    pad: i32,
) -> Option<(ImageBuf, (i32, i32, i32, i32))> {
    if search.channels != 3 || tw <= 0 || th <= 0 {
        return None;
    }
    let w = search.width as i32;
    let h = search.height as i32;
    let x0 = (x - pad).max(0);
    let y0 = (y - pad).max(0);
    let x1 = (x + tw + pad).min(w);
    let y1 = (y + th + pad).min(h);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let cw = (x1 - x0) as usize;
    let ch = (y1 - y0) as usize;
    let mut out = ImageBuf::new(cw, ch, 3, 0);
    for py in 0..ch {
        for px in 0..cw {
            let si = search.pixel_offset((x0 as usize) + px, (y0 as usize) + py);
            let di = out.pixel_offset(px, py);
            out.data[di..di + 3].copy_from_slice(&search.data[si..si + 3]);
        }
    }
    Some((out, (x - x0, y - y0, x - x0 + tw, y - y0 + th)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crop_match_preview_is_unmarked_and_returns_the_match_rect() {
        let search = ImageBuf::new(40, 30, 3, 80);
        let (crop, rect) = crop_match_preview(&search, 10, 8, 6, 4, 4).unwrap();
        assert_eq!((crop.width, crop.height), (14, 12));
        assert_eq!(rect, (4, 4, 10, 8));
        assert!(
            crop.data.iter().all(|&v| v == 80),
            "no box drawn into the crop"
        );
    }

    #[test]
    fn pipeline_step_scales_its_marks_with_the_stored_image() {
        let image = ImageBuf::new(200, 100, 3, 0);
        let mut step = PipelineStep::new("crop", &image);
        step.marks.push(ImageAnnotation {
            rect: (20, 10, 60, 50),
            label: "hit".into(),
            screen: (1, 2, 3, 4),
        });
        let log = step.to_log_image(100).unwrap();
        assert_eq!((log.width, log.height), (100, 50));
        assert_eq!(log.annotations[0].rect, (10, 5, 30, 25));
        assert_eq!(log.annotations[0].screen, (1, 2, 3, 4));
    }
}
