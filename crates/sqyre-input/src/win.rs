//! Windows input: keys by `SendInput` with the VK table, the
//! cursor by `SetCursorPos` over the virtual desktop, and `SendInput` mouse and
//! Unicode events for clicks, scrolls and text.
//!
//! `SendInput` / `WH_KEYBOARD_LL` cannot reach a higher-integrity process
//! (UIPI). Sqyre must run at the same elevation as the target app.

use crate::desktop;
use crate::held::{release_held_into, HeldReleaseSink, Leftover};
use crate::plan::{backend, MovePlan};
use arboard::Clipboard;
use sqyre_domain::LogType;
use sqyre_domain::{Key, MouseButton};
use sqyre_ports::{diag::note, InputError};
use std::collections::HashSet;
use std::time::Duration;

/// Send `inputs` in one `SendInput` call; `what` names them in the error.
fn send_inputs(
    inputs: &[windows::Win32::UI::Input::KeyboardAndMouse::INPUT],
    what: &str,
) -> Result<(), InputError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{SendInput, INPUT};
    // SAFETY: `inputs` is a live slice of fully initialized INPUT values.
    let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        Err(backend(
            "send input",
            std::io::Error::other(format!(
                "SendInput {what}: {}",
                std::io::Error::last_os_error()
            )),
        ))
    }
}

/// One mouse event with `flags` and `data`, at the cursor.
fn mouse_input(flags: u32, data: i32) -> windows::Win32::UI::Input::KeyboardAndMouse::INPUT {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT, MOUSE_EVENT_FLAGS,
    };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: 0,
                dy: 0,
                mouseData: data as u32,
                dwFlags: MOUSE_EVENT_FLAGS(flags),
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Press or release `button` with `SendInput`.
fn send_button(button: MouseButton, down: bool) -> Result<(), InputError> {
    let flags = desktop::win_button_flags(button, down);
    let data = desktop::win_button_data(button);
    send_inputs(&[mouse_input(flags, data)], &format!("button {button:?}"))
}

/// Turn the wheel one Scroll action's worth with `SendInput`.
fn send_scroll(up: bool) -> Result<(), InputError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::MOUSEEVENTF_WHEEL;
    let input = mouse_input(MOUSEEVENTF_WHEEL.0, desktop::win_wheel_data(up));
    send_inputs(&[input], "wheel")
}

/// Type `ch` as Unicode with `SendInput`, whatever the keyboard layout.
fn send_char(ch: char) -> Result<(), InputError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, VIRTUAL_KEY,
    };
    let inputs: Vec<INPUT> = desktop::win_unicode_events(ch)
        .into_iter()
        .map(|(unit, up)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(0),
                    wScan: unit,
                    dwFlags: if up {
                        KEYEVENTF_UNICODE | KEYEVENTF_KEYUP
                    } else {
                        KEYEVENTF_UNICODE
                    },
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        })
        .collect();
    send_inputs(&inputs, &format!("type {ch:?}"))
}

/// Press or release `key` with one `SendInput`: the VK table's code, its scan
/// code (games often read only that) and the extended bit, so the right-hand
/// modifiers, arrows and the navigation block are not taken for numpad keys.
fn send_key(key: Key, down: bool) -> Result<(), InputError> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
        KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    let vk = sqyre_domain::windows_vk(key);
    // SAFETY: a pure keyboard-layout lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if sqyre_domain::windows_is_extended(key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send_inputs(&[input], &key.to_string())
}

/// Release what is still held, by `SendInput`.
pub(crate) fn release_held(
    keys: HashSet<Key>,
    buttons: HashSet<MouseButton>,
) -> (Leftover, Result<(), InputError>) {
    let mut sink = NativeHeldSink;
    release_held_into(keys, buttons, Some(&mut sink as &mut dyn HeldReleaseSink))
}

struct NativeHeldSink;

impl HeldReleaseSink for NativeHeldSink {
    fn key_up(&mut self, key: Key) -> Result<(), InputError> {
        send_key(key, false)
    }

    fn button_up(&mut self, button: MouseButton) -> Result<(), InputError> {
        send_button(button, false)
    }
}

/// Clear OS mouse-capture / stuck button state before a macro run.
///
/// Call from the **UI thread** (e.g. inside the Start click handler). winit's
/// `SetCapture` / `ReleaseCapture` are thread-affine — calling this on the run
/// worker never clears capture taken by the Start button. It never waits:
/// the run worker does, in [`settle_for_automation`].
pub fn prepare_for_automation() {
    use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;

    // Warm the unlock HWND on the UI thread so Move workers never pay CreateWindow.
    if win_cursor::ensure_unlock_hwnd().is_none() {
        note(
            LogType::SentInput,
            "input: no cursor-unlock window; a game holding the cursor may refuse moves",
        );
    }
    // SAFETY: releases this thread's own mouse capture; no handles involved.
    if let Err(error) = unsafe { ReleaseCapture() } {
        note(
            LogType::SentInput.failed(),
            &format!("input: mouse capture not released: {error}"),
        );
    }
    // MSDN: SendInput does not clear already-pressed buttons — correct them
    // first. Only those: an up without a down opens a context menu in some apps.
    for button in buttons_down() {
        if let Err(error) = send_button(button, false) {
            note(
                LogType::SentInput.failed(),
                &format!("input: {button:?} not released: {error:?}"),
            );
        }
    }
}

/// Wait on the run worker until the buttons [`prepare_for_automation`] let go
/// of read as up.
pub fn settle_for_automation() {
    let up = desktop::poll_until(|| buttons_down().is_empty(), std::thread::sleep);
    if !up {
        note(
            LogType::SentInput,
            "input: a mouse button is still down as the run starts",
        );
    }
    // Let the Start-button mouse-up / capture release fully settle.
    std::thread::sleep(Duration::from_millis(50));
}

/// The mouse buttons Windows reads as held right now.
fn buttons_down() -> Vec<MouseButton> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
    };
    [
        (MouseButton::Left, VK_LBUTTON),
        (MouseButton::Right, VK_RBUTTON),
        (MouseButton::Middle, VK_MBUTTON),
        (MouseButton::Mouse4, VK_XBUTTON1),
        (MouseButton::Mouse5, VK_XBUTTON2),
    ]
    .into_iter()
    // SAFETY: reads process-global key state by code; the sign bit means down.
    .filter(|(_, vk)| unsafe { GetAsyncKeyState(i32::from(vk.0)) } < 0)
    .map(|(button, _)| button)
    .collect()
}

/// Windows cursor unlock + absolute move helpers.
///
/// Relative-mouse games reject `SetCursorPos` until another window takes
/// activation. A process-lifetime 1×1 tool HWND (created on the UI thread in
/// [`prepare_for_automation`]) is shown briefly to break that lock.
mod win_cursor {
    use std::sync::{Mutex, OnceLock};
    use windows::core::w;
    use windows::Win32::Foundation::{
        GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, WPARAM,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
        MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, VIRTUAL_KEY,
        VK_MENU,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, ClipCursor, CreateWindowExW, DefWindowProcW, GetForegroundWindow,
        GetSystemMetrics, GetWindowLongPtrW, GetWindowThreadProcessId, IsWindow, RegisterClassW,
        SetCursorPos, SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW,
        SetWindowPos, ShowCursor, ShowWindow, ASFW_ANY, CS_HREDRAW, CS_VREDRAW, GWL_EXSTYLE,
        HWND_TOPMOST, LWA_ALPHA, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNA, WM_DESTROY, WNDCLASSW,
        WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    use crate::desktop::virtual_desk_normalized;

    const UNLOCK_CLASS: windows::core::PCWSTR = w!("SqyreCursorUnlock");

    unsafe extern "system" fn unlock_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if msg == WM_DESTROY {
            return LRESULT(0);
        }
        // SAFETY: standard DefWindowProc forwarding for unused messages.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    /// Process-lifetime unlock HWND (prefer create on UI thread via prepare).
    pub(super) fn ensure_unlock_hwnd() -> Option<HWND> {
        static HWND_CELL: OnceLock<Mutex<isize>> = OnceLock::new();
        let cell = HWND_CELL.get_or_init(|| Mutex::new(0));
        let mut guard = cell.lock().ok()?;
        if *guard != 0 {
            let hwnd = HWND(*guard as *mut _);
            // SAFETY: IsWindow on a cached HWND.
            if unsafe { IsWindow(Some(hwnd)).as_bool() } {
                apply_click_through(hwnd);
                return Some(hwnd);
            }
            *guard = 0;
        }
        // SAFETY: register class once; CreateWindowEx for a process-owned tool popup.
        unsafe {
            let module = GetModuleHandleW(None).ok()?;
            let class = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(unlock_wnd_proc),
                hInstance: module.into(),
                lpszClassName: UNLOCK_CLASS,
                ..Default::default()
            };
            let atom = RegisterClassW(&class);
            if atom == 0 {
                let err = GetLastError();
                if err != ERROR_CLASS_ALREADY_EXISTS {
                    return None;
                }
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                UNLOCK_CLASS,
                w!("Sqyre cursor unlock"),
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
            .ok()?;
            if hwnd.is_invalid() {
                return None;
            }
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA);
            apply_click_through(hwnd);
            *guard = hwnd.0 as isize;
            Some(hwnd)
        }
    }

    /// Clicks must hit-test the game, not our 1×1 unlock popup.
    fn apply_click_through(hwnd: HWND) {
        // SAFETY: process-owned HWND; GWL_EXSTYLE read/write is the usual layered-window pattern.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let add = WS_EX_TRANSPARENT.0 as isize;
            if ex & add == 0 {
                let _ = SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex | add);
            }
        }
    }

    fn key_input(vk: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: windows::Win32::UI::Input::KeyboardAndMouse::KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }
    }

    /// Steal activation long enough for `SetCursorPos` to succeed.
    ///
    /// Returns the previous foreground HWND so the caller can restore it after
    /// moving. Click needs the game as foreground; a hidden Sqyre popup as FG
    /// also leaves focused Esc (egui) inactive.
    pub(super) fn unlock_cursor() -> Option<HWND> {
        let hwnd = ensure_unlock_hwnd()?;
        // SAFETY: focus/capture APIs; AttachThreadInput pairs always detached below.
        unsafe {
            let previous = GetForegroundWindow();
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            let _ = ClipCursor(None);
            // Bound the ShowCursor loop — games can drive the display count very negative.
            for _ in 0..32 {
                if ShowCursor(true) >= 0 {
                    break;
                }
            }

            let fg_tid = if previous.is_invalid() {
                0
            } else {
                GetWindowThreadProcessId(previous, None)
            };
            let cur = GetCurrentThreadId();
            let attached =
                fg_tid != 0 && fg_tid != cur && AttachThreadInput(cur, fg_tid, true).as_bool();

            // Momentary Alt lets a background thread call SetForegroundWindow repeatedly.
            let alt = [
                key_input(VK_MENU, KEYBD_EVENT_FLAGS(0)),
                key_input(VK_MENU, KEYEVENTF_KEYUP),
            ];
            let _ = SendInput(&alt, std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
            // Do not SetCapture — capture is thread-affine and routes every later
            // SendInput click to this 1×1 window (clicks look dead).

            if attached {
                let _ = AttachThreadInput(cur, fg_tid, false);
            }

            if previous.is_invalid() || previous == hwnd {
                None
            } else {
                Some(previous)
            }
        }
    }

    fn restore_foreground(hwnd: HWND) {
        // SAFETY: same AttachThreadInput pattern as unlock / sqyre-capture win::focus.
        unsafe {
            let foreground = GetForegroundWindow();
            if foreground == hwnd {
                return;
            }
            let fg_tid = if foreground.is_invalid() {
                0
            } else {
                GetWindowThreadProcessId(foreground, None)
            };
            let target_tid = GetWindowThreadProcessId(hwnd, None);
            let cur = GetCurrentThreadId();
            let mut attached_fg = false;
            let mut attached_target = false;
            if fg_tid != 0 && fg_tid != cur {
                attached_fg = AttachThreadInput(cur, fg_tid, true).as_bool();
            }
            if target_tid != 0 && target_tid != cur && target_tid != fg_tid {
                attached_target = AttachThreadInput(cur, target_tid, true).as_bool();
            }
            // We briefly own foreground via the unlock HWND — allow restoring any PID.
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let alt = [
                key_input(VK_MENU, KEYBD_EVENT_FLAGS(0)),
                key_input(VK_MENU, KEYEVENTF_KEYUP),
            ];
            let _ = SendInput(&alt, std::mem::size_of::<INPUT>() as i32);
            let _ = SetForegroundWindow(hwnd);
            if attached_target {
                let _ = AttachThreadInput(cur, target_tid, false);
            }
            if attached_fg {
                let _ = AttachThreadInput(cur, fg_tid, false);
            }
        }
    }

    pub(super) fn hide_unlock(restore: Option<HWND>) {
        let Some(hwnd) = ensure_unlock_hwnd() else {
            return;
        };
        // SAFETY: hide without activating; restore FG while we can still AllowSetForeground.
        unsafe {
            if let Some(prev) = restore {
                restore_foreground(prev);
            }
            let _ = ShowWindow(hwnd, SW_HIDE);
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 1, 1, SWP_NOACTIVATE);
            // If restore failed, we may still be FG on a hidden tool window — try once more.
            if let Some(prev) = restore {
                let fg = GetForegroundWindow();
                if fg == hwnd || fg.is_invalid() {
                    restore_foreground(prev);
                }
            }
        }
    }

    /// Returns whether `SetCursorPos` accepted the request (cursor is movable).
    pub(super) fn set_pos(px: i32, py: i32) -> bool {
        // SAFETY: SetCursorPos is process-global.
        unsafe { SetCursorPos(px, py).is_ok() }
    }

    /// Absolute SendInput backup (used after unlock when SetCursorPos alone is flaky).
    pub(super) fn set_pos_absolute_inject(px: i32, py: i32) {
        // SAFETY: GetSystemMetrics desktop extents are process-global.
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        let Some((nx, ny)) = virtual_desk_normalized(px, py, vx, vy, vw, vh) else {
            let _ = set_pos(px, py);
            return;
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: nx,
                    dy: ny,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // SAFETY: stack-local INPUT.
        unsafe {
            let _ = SendInput(&[input], std::mem::size_of::<INPUT>() as i32);
            let _ = SetCursorPos(px, py);
        }
    }
}

/// Absolute move with signed virtual-desktop coords (Windows origin may be negative).
///
/// Fast path is a single `SetCursorPos`. Only if that fails (exclusive/relative mouse
/// lock) do we briefly activate the unlock popup — that path is ~tens of ms, so it
/// must not run when the cursor is already free.
fn move_mouse_windows(x: i32, y: i32, moving_time: f32) {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    fn move_instant(px: i32, py: i32) {
        // Trust SetCursorPos's BOOL — do not also require GetCursorPos match.
        // Games often warp the cursor after a successful set; re-checking would
        // falsely trigger the expensive unlock path every Move (~60–70ms).
        if win_cursor::set_pos(px, py) {
            return;
        }
        let previous = win_cursor::unlock_cursor();
        win_cursor::set_pos_absolute_inject(px, py);
        win_cursor::hide_unlock(previous);
        // Restoring the game's FG often recenters relative-mouse locks — put the
        // cursor back so the following Click lands on the Image Search target.
        if !win_cursor::set_pos(px, py) {
            win_cursor::set_pos_absolute_inject(px, py);
        }
    }

    if moving_time <= 0.0 {
        move_instant(x, y);
        return;
    }

    let mut start = POINT::default();
    // SAFETY: GetCursorPos writes into stack-local POINT.
    let start = unsafe {
        if GetCursorPos(&mut start).is_err() {
            move_instant(x, y);
            return;
        }
        start
    };
    let start_t = std::time::Instant::now();
    let dx = x - start.x;
    let dy = y - start.y;
    let step = Duration::from_millis(10);
    loop {
        let t = start_t.elapsed().as_secs_f32() / moving_time;
        if t >= 1.0 {
            move_instant(x, y);
            break;
        }
        let nx = start.x as f32 + t * dx as f32;
        let ny = start.y as f32 + t * dy as f32;
        let _ = win_cursor::set_pos(nx as i32, ny as i32);
        std::thread::sleep(step);
    }
}

pub struct OsAutomation {
    clipboard: Option<Clipboard>,
}

impl OsAutomation {
    pub fn new() -> Self {
        Self {
            clipboard: Clipboard::new().ok(),
        }
    }

    /// One Scroll action: one wheel event carrying three notches (see
    /// `desktop::win_wheel_data`).
    pub fn scroll_action(&mut self, up: bool) -> Result<(), InputError> {
        send_scroll(up)
    }

    pub(crate) fn move_to(&mut self, x: i32, y: i32, opts: MovePlan) {
        move_mouse_windows(x, y, desktop::smooth_moving_time_secs(opts));
    }

    pub(crate) fn cursor_position(&mut self) -> Option<(i32, i32)> {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT::default();
        // SAFETY: writes into a stack-local POINT.
        unsafe { GetCursorPos(&mut pt) }.ok().map(|_| (pt.x, pt.y))
    }

    pub(crate) fn click(&mut self, button: MouseButton, down: bool) -> Result<(), InputError> {
        send_button(button, down)?;
        desktop::note_button(button, down);
        Ok(())
    }

    pub(crate) fn key_down(&mut self, key: Key) -> Result<(), InputError> {
        desktop::key_down(key, || send_key(key, true))
    }

    pub(crate) fn key_up(&mut self, key: Key) -> Result<(), InputError> {
        desktop::key_up(key, || send_key(key, false))
    }

    pub(crate) fn type_char(&mut self, ch: char) -> Result<(), InputError> {
        send_char(ch)
    }

    pub(crate) fn write_clipboard(&mut self, s: &str) -> Result<(), InputError> {
        desktop::write_clipboard(&mut self.clipboard, s)
    }
}

impl Default for OsAutomation {
    fn default() -> Self {
        Self::new()
    }
}
