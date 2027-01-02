//! Windows backends: capture, focus, selection grab, marks.

pub(crate) mod capture;
pub(crate) mod console;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod marks;

use windows::Win32::Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE};
use windows::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, BI_RGB};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{RegisterClassW, WNDCLASSW};

use crate::CaptureError;

/// This program's module, which its window classes and windows belong to.
fn module() -> Result<HINSTANCE, CaptureError> {
    // SAFETY: asks for the calling program's own handle.
    let module = unsafe { GetModuleHandleW(None) };
    module.map(Into::into).map_err(|e| CaptureError::Win32 {
        api: "GetModuleHandleW",
        detail: e.to_string(),
    })
}

/// Registers `class`. Whether it did: `false` when its name already was.
///
/// # Safety
/// The class's window procedure, handles and strings outlive the class.
unsafe fn register_class(class: &WNDCLASSW) -> Result<bool, CaptureError> {
    // SAFETY: the caller's contract.
    unsafe {
        if RegisterClassW(class) != 0 {
            return Ok(true);
        }
        let err = GetLastError();
        if err == ERROR_CLASS_ALREADY_EXISTS {
            return Ok(false);
        }
        Err(CaptureError::Win32 {
            api: "RegisterClassW",
            detail: format!("{err:?}"),
        })
    }
}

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
    use sqyre_ports::outline_geometry::MarkFill;
    let _ = capture::OsCapturer::open();
    let _ = grab::SelectionGrab::open();
    for fill in [MarkFill::Solid, MarkFill::Wash] {
        let _ = crate::OsMarkSurface::open(4, fill, sqyre_domain::Rgb::new(255, 200, 0));
    }
}
