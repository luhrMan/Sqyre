//! The Windows [`Marks`]: topmost, click-through popups each painted in
//! the color it keeps as its user data, layered when see-through.

use std::sync::OnceLock;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, FillRect, InvalidateRect, UpdateWindow, HDC, HGDIOBJ,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, CS_HREDRAW, CS_VREDRAW,
    GWLP_USERDATA, HTTRANSPARENT, HWND_TOPMOST, LWA_ALPHA, SWP_HIDEWINDOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, WM_ERASEBKGND, WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use super::register_class;
use crate::marks::{alpha, Marks};
use crate::CaptureError;
use sqyre_domain::Rgb;
use sqyre_ports::outline_geometry::MarkFill;
use sqyre_ports::DesktopRect;

const CLASS_NAME: windows::core::PCWSTR = w!("SqyreMark");

struct WinMarks {
    fill: MarkFill,
    color: COLORREF,
    windows: Vec<HWND>,
}

// SAFETY: HWNDs are opaque handles, never dereferenced; Win32 calls on them from
// a non-owning thread either work (SetWindowPos) or fail (DestroyWindow) rather
// than cause UB, and the wndproc holds no state. Callers keep this on one thread.
unsafe impl Send for WinMarks {}

/// Register the class; no windows yet.
pub(crate) fn open(fill: MarkFill, color: Rgb) -> Result<Box<dyn Marks>, CaptureError> {
    ensure_class()?;
    Ok(Box::new(WinMarks {
        fill,
        color: COLORREF(
            u32::from(color.r) | (u32::from(color.g) << 8) | (u32::from(color.b) << 16),
        ),
        windows: Vec::new(),
    }))
}

impl Marks for WinMarks {
    fn add(&mut self) -> Result<(), CaptureError> {
        self.windows.push(create_mark(self.fill, self.color)?);
        Ok(())
    }

    fn place(&mut self, index: usize, rect: DesktopRect) -> Result<(), CaptureError> {
        // SAFETY: `create_mark` made the HWND, which lives until Drop.
        unsafe { show_at(self.windows[index], rect) };
        Ok(())
    }

    fn park(&mut self, index: usize) -> Result<(), CaptureError> {
        // SAFETY: `create_mark` made the HWND, which lives until Drop.
        unsafe { hide(self.windows[index]) };
        Ok(())
    }

    fn backend(&self) -> &'static str {
        "win32"
    }
}

impl Drop for WinMarks {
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
            // SAFETY: RegisterClassW with a process-local class.
            unsafe {
                let module = super::module()?;
                let wc = WNDCLASSW {
                    style: CS_HREDRAW | CS_VREDRAW,
                    lpfnWndProc: Some(mark_wnd_proc),
                    hInstance: module,
                    lpszClassName: CLASS_NAME,
                    ..Default::default()
                };
                register_class(&wc).map(|_| ())
            }
        })
        .clone()
}

fn create_mark(fill: MarkFill, color: COLORREF) -> Result<HWND, CaptureError> {
    // SAFETY: the class is registered; creates an unowned, hidden popup HWND.
    unsafe {
        let module = super::module()?;
        let mut style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
        if fill == MarkFill::Wash {
            style |= WS_EX_LAYERED;
        }
        let hwnd = CreateWindowExW(
            style,
            CLASS_NAME,
            w!(""),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(module),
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
        // Before the window first shows; 0 is what it was.
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, color.0 as isize);
        if fill == MarkFill::Wash {
            // A layered window is not drawn until its opacity is set.
            SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha(fill), LWA_ALPHA).map_err(|e| {
                let _ = DestroyWindow(hwnd);
                CaptureError::Win32 {
                    api: "SetLayeredWindowAttributes",
                    detail: e.to_string(),
                }
            })?;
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

/// Fill `hwnd` with the color it keeps; `false` when it cannot be.
///
/// # Safety
/// `hwnd` is a live window of our class and `dc` its device context.
unsafe fn paint(hwnd: HWND, dc: HDC) -> bool {
    // SAFETY: the caller's contract; the brush is freed once used.
    unsafe {
        let brush = CreateSolidBrush(COLORREF(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as u32));
        let mut area = RECT::default();
        let filled =
            GetClientRect(hwnd, &mut area).is_ok() && FillRect(dc, &raw const area, brush) != 0;
        let _ = DeleteObject(HGDIOBJ::from(brush));
        filled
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
        } else if msg == WM_ERASEBKGND {
            // SAFETY: the system passes the window's device context in `wparam`.
            let filled = unsafe { paint(hwnd, HDC(wparam.0 as *mut _)) };
            LRESULT(isize::from(filled))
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
