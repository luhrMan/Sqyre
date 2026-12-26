//! Windows backends: capture, focus, selection grab, marks.

pub(crate) mod capture;
pub(crate) mod console;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod marks;

use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, BI_RGB};

/// The layout of a `width` by `height` bitmap whose rows run down from the
/// top, four bytes a pixel in the order blue, green, red, alpha.
pub fn top_down_bgra(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

/// Each backend opens or returns an error, never panics.
#[cfg(test)]
#[test]
fn backends_open_or_fail_without_panicking() {
    let _ = capture::OsCapturer::open();
    let _ = grab::SelectionGrab::open();
    let _ = marks::OsMarkSurface::open(4);
}
