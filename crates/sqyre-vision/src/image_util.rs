use crate::error::VisionError;
use image::RgbaImage;
use rayon::prelude::*;
use sqyre_domain::PlaneFlip;
use sqyre_match::{map_rgb_to_gray_u8, ImageBuf};
use sqyre_ports::image_limits::{decode_image_bounded, read_file_capped, MAX_IMAGE_FILE_BYTES};

/// Convert RGBA capture to 3-channel RGB `ImageBuf` (R, G, B byte order).
pub fn rgba_to_rgb_buf(img: &RgbaImage) -> ImageBuf {
    let width = img.width() as usize;
    let height = img.height() as usize;
    let mut data = vec![0u8; width * height * 3];
    data.par_chunks_exact_mut(3)
        .zip(img.as_raw().par_chunks_exact(4))
        .for_each(|(dst, src)| dst.copy_from_slice(&src[..3]));
    ImageBuf::from_raw(width, height, 3, data)
}

/// Convert RGB `ImageBuf` to grayscale (Rec.601 luma).
pub fn rgb_to_grayscale(img: &ImageBuf) -> ImageBuf {
    if img.channels() == 1 {
        return ImageBuf::from_raw(img.width(), img.height(), 1, img.data().to_vec());
    }
    let n = img.width() * img.height();
    let mut data = vec![0u8; n];
    let row_bytes = img.width() * 3;
    data.par_chunks_mut(img.width())
        .zip(img.data().par_chunks(row_bytes))
        .for_each(|(dst_row, src_row)| {
            map_rgb_to_gray_u8(src_row, dst_row);
        });
    ImageBuf::from_raw(img.width(), img.height(), 1, data)
}

pub fn load_rgb_image(path: &std::path::Path) -> Result<ImageBuf, VisionError> {
    let bytes =
        read_file_capped(path, MAX_IMAGE_FILE_BYTES).map_err(|source| VisionError::Read {
            path: path.to_path_buf(),
            source,
        })?;
    let img = decode_image_bounded(&bytes)
        .map_err(|source| VisionError::Decode {
            path: path.to_path_buf(),
            source,
        })?
        .to_rgb8();
    let w = img.width() as usize;
    let h = img.height() as usize;
    Ok(ImageBuf::from_raw(w, h, 3, img.into_raw()))
}

/// Nearest-neighbor resize of any channel count to `tw` × `th`.
pub fn resize_nearest(img: &ImageBuf, tw: usize, th: usize) -> ImageBuf {
    if img.width() == tw && img.height() == th {
        return img.clone();
    }
    let ch = img.channels();
    let mut data = vec![0u8; tw * th * ch];
    let data_addr = data.as_mut_ptr() as usize;
    let src = img.data();
    let sw = img.width();
    let sh = img.height();
    let fill_row = |y: usize| {
        let sy = y * sh / th;
        for x in 0..tw {
            let sx = x * sw / tw;
            let s = (sy * sw + sx) * ch;
            let d = (y * tw + x) * ch;
            let dst = data_addr as *mut u8;
            // SAFETY: `sx < sw`, `sy < sh` keep `s + ch <= src.len()`; `d + ch <= data.len()`, `data`
            // outlives the blocking loop, and each row `y` writes a disjoint output range.
            unsafe {
                std::ptr::copy_nonoverlapping(src.as_ptr().add(s), dst.add(d), ch);
            }
        }
    };
    // Serial on a Rayon worker: a scaled region that parallel searches share
    // is built once, while the others wait.
    if rayon::current_thread_index().is_some() {
        (0..th).for_each(fill_row);
    } else {
        (0..th).into_par_iter().for_each(fill_row);
    }
    ImageBuf::from_raw(tw, th, ch, data)
}

/// Mirror `img` across the requested axes. Size is unchanged.
pub fn flip_image_buf(img: &ImageBuf, flip: PlaneFlip) -> ImageBuf {
    if flip.is_none() {
        return img.clone();
    }
    let (w, h, ch) = (img.width(), img.height(), img.channels());
    ImageBuf::from_raw(w, h, ch, flip_pixels(img.data(), w, h, ch, flip))
}

/// `data`, `w * h` pixels of `ch` bytes, mirrored across the requested axes.
fn flip_pixels(data: &[u8], w: usize, h: usize, ch: usize, flip: PlaneFlip) -> Vec<u8> {
    let mut out = vec![0u8; w * h * ch];
    let flip_h = flip.flip_horizontal();
    let flip_v = flip.flip_vertical();
    for y in 0..h {
        let sy = if flip_v { h - 1 - y } else { y };
        for x in 0..w {
            let sx = if flip_h { w - 1 - x } else { x };
            let (from, to) = ((sy * w + sx) * ch, (y * w + x) * ch);
            out[to..to + ch].copy_from_slice(&data[from..from + ch]);
        }
    }
    out
}

/// Mirror a single-channel mask (length `w * h`) with the same geometry as [`flip_image_buf`].
pub fn flip_mask_u8(mask: &[u8], w: usize, h: usize, flip: PlaneFlip) -> Vec<u8> {
    debug_assert_eq!(mask.len(), w.saturating_mul(h));
    if flip.is_none() || w == 0 || h == 0 {
        return mask.to_vec();
    }
    flip_pixels(mask, w, h, 1, flip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_round_trip_dims() {
        let img = RgbaImage::from_pixel(2, 2, image::Rgba([1, 2, 3, 255]));
        let buf = rgba_to_rgb_buf(&img);
        assert_eq!((buf.width(), buf.height(), buf.channels()), (2, 2, 3));
        assert_eq!(&buf.data()[..3], &[1, 2, 3]);
    }

    #[test]
    fn flip_horizontal_swaps_columns() {
        // 2x1 RGB: left=[1,2,3] right=[4,5,6]
        let img = ImageBuf::from_raw(2, 1, 3, vec![1, 2, 3, 4, 5, 6]);
        let flipped = flip_image_buf(&img, PlaneFlip::Horizontal);
        assert_eq!(flipped.data(), vec![4, 5, 6, 1, 2, 3]);
    }

    #[test]
    fn flip_vertical_swaps_rows() {
        // 1x2 RGB
        let img = ImageBuf::from_raw(1, 2, 3, vec![1, 2, 3, 4, 5, 6]);
        let flipped = flip_image_buf(&img, PlaneFlip::Vertical);
        assert_eq!(flipped.data(), vec![4, 5, 6, 1, 2, 3]);
    }

    #[test]
    fn flip_both_mirrors_both_axes() {
        // 2x2 single-channel: [[1,2],[3,4]]
        let img = ImageBuf::from_raw(2, 2, 1, vec![1, 2, 3, 4]);
        let flipped = flip_image_buf(&img, PlaneFlip::Both);
        assert_eq!(flipped.data(), vec![4, 3, 2, 1]);
    }

    #[test]
    fn flip_mask_matches_image_geometry() {
        let mask = vec![1u8, 2, 3, 4];
        assert_eq!(
            flip_mask_u8(&mask, 2, 2, PlaneFlip::Horizontal),
            vec![2, 1, 4, 3]
        );
        assert_eq!(
            flip_mask_u8(&mask, 2, 2, PlaneFlip::Vertical),
            vec![3, 4, 1, 2]
        );
        assert_eq!(flip_mask_u8(&mask, 2, 2, PlaneFlip::Both), vec![4, 3, 2, 1]);
    }
}
