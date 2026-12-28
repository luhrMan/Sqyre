//! dma-buf / memfd mapping and PipeWire frame blit into the RGBA cache.

use crate::error::CaptureError;
use crate::pixel_convert::{swizzle_row_to_rgba, RgbaSrcFormat};
use pipewire as pw;
use pw::spa::buffer::DataType;
use pw::spa::param::video::VideoFormat;

/// linux/dma-buf.h `DMA_BUF_IOCTL_SYNC` (`_IOW('b', 0, struct dma_buf_sync)`).
const DMA_BUF_IOCTL_SYNC: libc::c_ulong = 0x4008_6200;
const DMA_BUF_SYNC_READ: u64 = 1 << 0;
const DMA_BUF_SYNC_END: u64 = 1 << 2;

#[repr(C)]
struct DmaBufSync {
    flags: u64,
}

/// CPU-map coherency for GNOME ScreenCast DMA-BUF / memfd. Without START/END
/// the mapping often stays on the first GPU write for the whole wait-until-found.
struct SpaBufSync {
    fd: i32,
    active: bool,
}

impl SpaBufSync {
    fn begin(ty: DataType, fd: i32) -> Self {
        let active = fd >= 0 && matches!(ty, DataType::DmaBuf | DataType::MemFd);
        if active {
            dma_buf_sync(fd, DMA_BUF_SYNC_READ);
        }
        Self { fd, active }
    }
}

impl Drop for SpaBufSync {
    fn drop(&mut self) {
        if self.active {
            dma_buf_sync(self.fd, DMA_BUF_SYNC_READ | DMA_BUF_SYNC_END);
        }
    }
}

fn dma_buf_sync(fd: i32, flags: u64) {
    let mut sync = DmaBufSync { flags };
    // SAFETY: `fd` is the live spa_data fd; `sync` is `struct dma_buf_sync`.
    let _ = unsafe { libc::ioctl(fd, DMA_BUF_IOCTL_SYNC, &mut sync) };
}

struct MappedFd {
    ptr: *mut libc::c_void,
    len: usize,
}

impl MappedFd {
    fn as_slice(&self) -> &[u8] {
        // SAFETY: `ptr`/`len` come from a successful `mmap` of `len` bytes.
        unsafe { std::slice::from_raw_parts(self.ptr.cast(), self.len) }
    }
}

impl Drop for MappedFd {
    fn drop(&mut self) {
        if !self.ptr.is_null() && self.len > 0 {
            // SAFETY: mapping created by `mmap_spa_fd` and not yet unmapped.
            unsafe {
                libc::munmap(self.ptr, self.len);
            }
        }
    }
}

/// Bytes to map. COSMIC's DMA-BUF path sets `maxsize` to 0 and puts the real
/// length in the chunk (`height * stride`). Mapping that length is what makes
/// the frame readable; a zero `maxsize` used to drop the buffer.
fn spa_map_len(maxsize: u32, offset: usize, size: usize) -> usize {
    let need = offset.saturating_add(size);
    (maxsize as usize).max(need)
}

fn mmap_spa_fd(data: &pw::spa::buffer::Data, min_len: usize) -> Option<MappedFd> {
    let raw = data.as_raw();
    let len = (raw.maxsize as usize).max(min_len);
    let fd = data.fd();
    if len == 0 || fd < 0 {
        return None;
    }
    // SAFETY: `fd` is PipeWire's buffer fd; `mapoffset` is spa_data. `len` is
    // `maxsize` or the chunk span, whichever is larger.
    let ptr = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            len,
            libc::PROT_READ,
            libc::MAP_SHARED,
            fd,
            raw.mapoffset as libc::off_t,
        )
    };
    if ptr == libc::MAP_FAILED {
        return None;
    }
    Some(MappedFd { ptr, len })
}

fn chunk_byte_range(
    mapped_len: usize,
    offset: usize,
    size: usize,
) -> Option<std::ops::Range<usize>> {
    let end = offset.checked_add(size)?;
    (end <= mapped_len && size > 0).then_some(offset..end)
}

pub(super) fn with_spa_chunk_bytes<T>(
    data: &mut pw::spa::buffer::Data,
    offset: usize,
    size: usize,
    f: impl FnOnce(&[u8]) -> T,
) -> Option<T> {
    let ty = data.type_();
    let fd = data.fd();
    let _sync = SpaBufSync::begin(ty, fd);
    if let Some(mapped) = data.data() {
        if let Some(range) = chunk_byte_range(mapped.len(), offset, size) {
            return Some(f(&mapped[range]));
        }
    }
    let map = mmap_spa_fd(data, spa_map_len(0, offset, size))?;
    let range = chunk_byte_range(map.as_slice().len(), offset, size)?;
    Some(f(&map.as_slice()[range]))
}

fn video_format_to_src(format: VideoFormat) -> Result<RgbaSrcFormat, CaptureError> {
    match format {
        VideoFormat::RGBA => Ok(RgbaSrcFormat::Rgba),
        VideoFormat::BGRA => Ok(RgbaSrcFormat::Bgra),
        VideoFormat::RGBx => Ok(RgbaSrcFormat::Rgbx),
        VideoFormat::BGRx => Ok(RgbaSrcFormat::Bgrx),
        VideoFormat::RGB => Ok(RgbaSrcFormat::Rgb),
        VideoFormat::BGR => Ok(RgbaSrcFormat::Bgr),
        other => Err(CaptureError::Message(format!(
            "portal capture: unsupported PipeWire format {other:?}"
        ))),
    }
}

/// Whether the desktop sent a buffer it never drew in. COSMIC does so for
/// the first frame after a pause of some seconds. A screen is opaque, so
/// one that is black still has its alpha; without alpha there is no telling.
pub(super) fn is_unwritten(bytes: &[u8], format: VideoFormat) -> bool {
    matches!(format, VideoFormat::RGBA | VideoFormat::BGRA) && bytes.iter().all(|b| *b == 0)
}

#[expect(
    clippy::too_many_arguments,
    reason = "src frame + dest rect in one blit"
)]
pub(super) fn copy_pw_frame_into_rect(
    src: &[u8],
    size: usize,
    src_stride: usize,
    src_w: u32,
    src_h: u32,
    format: VideoFormat,
    dst: &mut [u8],
    dst_stride: usize,
    dst_x: usize,
    dst_y: usize,
    dst_w: u32,
    dst_h: u32,
) -> Result<(), CaptureError> {
    if src_w == dst_w && src_h == dst_h {
        return copy_pw_frame_to_rgba_at(
            src, size, src_stride, src_w, src_h, format, dst, dst_stride, dst_x, dst_y,
        );
    }
    let mut tmp = vec![0u8; src_w as usize * src_h as usize * 4];
    copy_pw_frame_to_rgba_at(
        src,
        size,
        src_stride,
        src_w,
        src_h,
        format,
        &mut tmp,
        src_w as usize * 4,
        0,
        0,
    )?;
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    for y in 0..dh {
        let sy = y * sh / dh;
        for x in 0..dw {
            let sx = x * sw / dw;
            let src_off = (sy * sw + sx) * 4;
            let dst_off = (dst_y + y) * dst_stride + (dst_x + x) * 4;
            if src_off + 4 > tmp.len() || dst_off + 4 > dst.len() {
                return Err(CaptureError::Message(
                    "portal capture: RGBA buffer too small".into(),
                ));
            }
            dst[dst_off..dst_off + 4].copy_from_slice(&tmp[src_off..src_off + 4]);
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_arguments,
    reason = "row copy needs src/dst geometry in one pass"
)]
fn copy_pw_frame_to_rgba_at(
    src: &[u8],
    size: usize,
    src_stride: usize,
    width: u32,
    height: u32,
    format: VideoFormat,
    dst: &mut [u8],
    dst_stride: usize,
    dst_x: usize,
    dst_y: usize,
) -> Result<(), CaptureError> {
    let w = width as usize;
    let h = height as usize;
    let fmt = video_format_to_src(format)?;
    let src_cap = size.min(src.len());

    // Validate all rows first, so that a frame is copied whole or not at all.
    for y in 0..h {
        let src_off = y * src_stride;
        if src_off >= src_cap {
            break;
        }
        let dst_row_off = (dst_y + y) * dst_stride + dst_x * 4;
        if dst_row_off + w * 4 > dst.len() {
            return Err(CaptureError::Message(
                "portal capture: RGBA buffer too small".into(),
            ));
        }
    }

    // Not on Rayon: the caller holds the frame slot's lock, and a search that
    // keeps the pool busy would keep every capture waiting for this copy.
    for y in 0..h {
        let src_off = y * src_stride;
        if src_off >= src_cap {
            break;
        }
        let row_len = src_stride.min(src_cap.saturating_sub(src_off));
        let row = &src[src_off..src_off + row_len];
        let dst_row_off = (dst_y + y) * dst_stride + dst_x * 4;
        swizzle_row_to_rgba(row, w, fmt, &mut dst[dst_row_off..dst_row_off + w * 4]);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgrx_row_to_rgba() {
        let row = [0u8, 1, 2, 0, 10, 11, 12, 0];
        let mut out = [0u8; 8];
        swizzle_row_to_rgba(&row, 2, RgbaSrcFormat::Bgrx, &mut out);
        assert_eq!(out, [2, 1, 0, 255, 12, 11, 10, 255]);
    }

    #[test]
    fn bgra_and_rgba_rows() {
        let mut out = [0u8; 8];
        swizzle_row_to_rgba(
            &[0, 1, 2, 9, 10, 11, 12, 8],
            2,
            RgbaSrcFormat::Bgra,
            &mut out,
        );
        assert_eq!(out, [2, 1, 0, 9, 12, 11, 10, 8]);
        swizzle_row_to_rgba(&[1, 2, 3, 4, 5, 6, 7, 8], 2, RgbaSrcFormat::Rgba, &mut out);
        assert_eq!(out, [1, 2, 3, 4, 5, 6, 7, 8]);
    }

    #[test]
    fn a_frame_nobody_drew_is_told_from_a_black_screen() {
        assert!(is_unwritten(&[0; 8], VideoFormat::BGRA));
        assert!(is_unwritten(&[0; 8], VideoFormat::RGBA));
        assert!(!is_unwritten(&[0, 0, 0, 255], VideoFormat::BGRA));
        assert!(!is_unwritten(&[0; 8], VideoFormat::BGRx));
    }

    #[test]
    fn spa_map_len_uses_chunk_when_maxsize_is_zero() {
        // COSMIC DMA-BUF: maxsize 0, payload described only by the chunk.
        assert_eq!(spa_map_len(0, 0, 64), 64);
        assert_eq!(spa_map_len(0, 16, 64), 80);
        // A real maxsize still wins when it already covers the chunk.
        assert_eq!(spa_map_len(128, 0, 64), 128);
    }

    #[test]
    fn chunk_byte_range_skips_prefix_offset() {
        assert_eq!(chunk_byte_range(12, 4, 4), Some(4..8));
        assert_eq!(chunk_byte_range(8, 0, 8), Some(0..8));
        assert_eq!(chunk_byte_range(8, 6, 4), None);
        assert_eq!(chunk_byte_range(8, 0, 0), None);
    }

    #[test]
    fn composite_frame_at_offset() {
        let row = [0u8, 1, 2, 255, 10, 11, 12, 255];
        let mut dst = vec![0u8; 16];
        copy_pw_frame_to_rgba_at(
            &row,
            row.len(),
            8,
            2,
            1,
            VideoFormat::RGBA,
            &mut dst,
            8,
            1,
            0,
        )
        .unwrap();
        assert_eq!(&dst[4..8], &[0, 1, 2, 255]);
        assert_eq!(&dst[0..4], &[0, 0, 0, 0]);
    }

    #[test]
    fn scale_frame_into_smaller_rect() {
        let mut src = vec![0u8; 8];
        src[0..4].copy_from_slice(&[10, 20, 30, 255]);
        src[4..8].copy_from_slice(&[40, 50, 60, 255]);
        let mut dst = vec![0u8; 4];
        copy_pw_frame_into_rect(
            &src,
            src.len(),
            8,
            2,
            1,
            VideoFormat::RGBA,
            &mut dst,
            4,
            0,
            0,
            1,
            1,
        )
        .unwrap();
        assert_eq!(&dst, &[10, 20, 30, 255]);
    }

    #[test]
    fn tall_bgrx_frame() {
        let h = 36;
        let w = 8usize;
        let mut src = vec![0u8; h * w * 4];
        for y in 0..h {
            for x in 0..w {
                let o = (y * w + x) * 4;
                src[o] = x as u8;
                src[o + 1] = y as u8;
                src[o + 2] = 3;
                src[o + 3] = 0;
            }
        }
        let mut dst = vec![0u8; h * w * 4];
        copy_pw_frame_to_rgba_at(
            &src,
            src.len(),
            w * 4,
            w as u32,
            h as u32,
            VideoFormat::BGRx,
            &mut dst,
            w * 4,
            0,
            0,
        )
        .unwrap();
        assert_eq!(&dst[0..4], &[3, 0, 0, 255]);
        let last = ((h - 1) * w + (w - 1)) * 4;
        assert_eq!(
            &dst[last..last + 4],
            &[3, (h - 1) as u8, (w - 1) as u8, 255]
        );
    }
}
