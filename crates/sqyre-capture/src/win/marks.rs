//! The Windows [`MarkSurface`]: topmost, click-through popups painted with the
//! stroke color by their class brush.

use std::sync::OnceLock;

use windows::core::w;
use windows::Win32::Foundation::{
    GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, InvalidateRect, UpdateWindow, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, RegisterClassW, SetWindowPos, CS_HREDRAW,
    CS_VREDRAW, HTTRANSPARENT, HWND_TOPMOST, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_SHOWWINDOW, WM_NCHITTEST, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::marks::MarkSurface;
use crate::outline_geometry::{STROKE_B, STROKE_G, STROKE_R};
use crate::CaptureError;
use sqyre_ports::DesktopRect;

const CLASS_NAME: windows::core::PCWSTR = w!("SqyreMark");

pub struct OsMarkSurface {
    windows: Vec<HWND>,
    /// Where each window is, `None` while hidden.
    placed: Vec<Option<DesktopRect>>,
    shown: usize,
}

// SAFETY: HWNDs are opaque handles, never dereferenced; Win32 calls on them from
// a non-owning thread either work (SetWindowPos) or fail (DestroyWindow) rather
// than cause UB, and the wndproc holds no state. Callers keep this on one thread.
unsafe impl Send for OsMarkSurface {}

impl OsMarkSurface {
    /// Register the class and create `count` hidden windows up front.
    pub fn open(count: usize) -> Result<Self, CaptureError> {
        ensure_class()?;
        let mut surface = Self {
            windows: Vec::new(),
            placed: Vec::new(),
            shown: 0,
        };
        surface.grow(count)?;
        Ok(surface)
    }

    /// The same surface: Windows has one kind.
    pub fn open_for_markers() -> Result<Self, CaptureError> {
        Self::open(0)
    }

    fn grow(&mut self, count: usize) -> Result<(), CaptureError> {
        while self.windows.len() < count {
            self.windows.push(create_mark()?);
            self.placed.push(None);
        }
        Ok(())
    }
}

impl MarkSurface for OsMarkSurface {
    fn set_rects(&mut self, rects: &[DesktopRect]) {
        if rects.is_empty() && self.shown == 0 {
            return;
        }
        let _ = self.grow(rects.len());
        let count = rects.len().min(self.windows.len());
        // SAFETY: every HWND in `self.windows` was created by `create_mark`
        // and lives until Drop.
        unsafe {
            for (i, rect) in rects.iter().take(count).enumerate() {
                if self.placed[i] != Some(*rect) {
                    show_at(self.windows[i], *rect);
                    self.placed[i] = Some(*rect);
                }
            }
            for i in count..self.shown {
                hide(self.windows[i]);
                self.placed[i] = None;
            }
        }
        self.shown = count;
    }

    fn backend(&self) -> &'static str {
        "win32"
    }
}

impl Drop for OsMarkSurface {
    fn drop(&mut self) {
        // SAFETY: destroys HWNDs this surface created.
        unsafe {
            for &hwnd in &self.windows {
                let _ = DestroyWindow(hwnd);
            }
        }
    }
}

fn ensure_class() -> Result<(), CaptureError> {
    static CLASS: OnceLock<Result<(), CaptureError>> = OnceLock::new();
    CLASS
        .get_or_init(|| {
            // SAFETY: RegisterClassW with a process-local class; the brush stays
            // the class background for the process lifetime.
            unsafe {
                let module = GetModuleHandleW(None).map_err(|e| CaptureError::Win32 {
                    api: "GetModuleHandleW",
                    detail: e.to_string(),
                })?;
                let brush = CreateSolidBrush(COLORREF(
                    u32::from(STROKE_R) | (u32::from(STROKE_G) << 8) | (u32::from(STROKE_B) << 16),
                ));
                if brush.is_invalid() {
                    return Err(CaptureError::Message(
                        "CreateSolidBrush failed for marks".into(),
                    ));
                }
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(mark_wnd_proc),
                    hInstance: module.into(),
                    hbrBackground: brush,
                    lpszClassName: CLASS_NAME,
                    ..Default::default()
                };
                if RegisterClassW(&wc) == 0 {
                    let err = GetLastError();
                    let _ = DeleteObject(HGDIOBJ::from(brush));
                    if err == ERROR_CLASS_ALREADY_EXISTS {
                        return Ok(());
                    }
                    return Err(CaptureError::Win32 {
                        api: "RegisterClassW",
                        detail: format!("{err:?}"),
                    });
                }
            }
            Ok(())
        })
        .clone()
}

fn create_mark() -> Result<HWND, CaptureError> {
    // SAFETY: the class is registered; creates an unowned, hidden popup HWND.
    unsafe {
        let module = GetModuleHandleW(None).map_err(|e| CaptureError::Win32 {
            api: "GetModuleHandleW",
            detail: e.to_string(),
        })?;
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            CLASS_NAME,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module.into()),
            None,
        )
        .map_err(|e| CaptureError::Win32 {
            api: "CreateWindowExW",
            detail: e.to_string(),
        })?;
        if hwnd.is_invalid() {
            return Err(CaptureError::Message(
                "CreateWindowExW returned null HWND".into(),
            ));
        }
        Ok(hwnd)
    }
}

/// # Safety
/// `hwnd` is a live window created by `create_mark`.
unsafe fn show_at(hwnd: HWND, r: DesktopRect) {
    // SAFETY: the caller's contract; no pointers are passed (null update rect).
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            r.x,
            r.y,
            r.w.max(1),
            r.h.max(1),
            SWP_SHOWWINDOW | SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(Some(hwnd), None, true);
        let _ = UpdateWindow(hwnd);
    }
}

/// # Safety
/// `hwnd` is a live window created by `create_mark`.
unsafe fn hide(hwnd: HWND) {
    // SAFETY: the caller's contract.
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_HIDEWINDOW | SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOMOVE,
        );
    }
}

unsafe extern "system" fn mark_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    sqyre_ports::catch_ffi("win_marks.mark_wnd_proc", None, || {
        Some(if msg == WM_NCHITTEST {
            // Click-through so screen-click recording still receives the clicks.
            LRESULT(HTTRANSPARENT as isize)
        } else {
            // SAFETY: invoked by the system with a valid `hwnd` of our class.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        })
    })
    .unwrap_or_else(|| {
        // SAFETY: panic path — forward to the default procedure outside the catch.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    })
}

#[cfg(test)]
mod tests {
    use super::OsMarkSurface;

    #[test]
    fn open_or_skip() {
        let _ = OsMarkSurface::open(4);
    }
}
