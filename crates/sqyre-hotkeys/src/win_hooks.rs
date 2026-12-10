//! Win32 low-level keyboard/mouse hooks for global hotkeys.
//!
//! Replaces `rdev` on Windows: keeps the LL hook path fast (VK map only — no
//! `AttachThreadInput` / `ToUnicodeEx`) so Windows does not silently remove the hook.
//!
//! Injected input (`SendInput` mouse moves / typed keys) is skipped so automation
//! cannot flood the hook and cause Windows to drop it — that previously broke
//! global hotkeys whenever Sqyre was unfocused (focused path uses egui instead).
//!
//! Unfocused Esc uses this LL hook. UIPI blocks it when the foreground app is
//! higher integrity than Sqyre (e.g. a game run as Administrator) — match
//! elevation; extra poll/hotkey/raw-input sinks cannot bypass that.

use crate::continue_wait::{vk_key, ContinueWaitBridge};
use crate::error::HotkeyError;
use crate::macro_hotkeys::MacroHotkeyBridge;
use crate::macro_record::{MacroRecordBridge, RecordMouseButton};
use crate::screen_click::ScreenClickBridge;
use crate::service::{HotkeyCallbacks, HotkeyService};
use parking_lot::Mutex;
use sqyre_domain::Key;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED,
    LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEMOVE, WM_QUIT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

struct HookCtx {
    stop: Arc<AtomicBool>,
    callbacks: HotkeyCallbacks,
    continue_wait: ContinueWaitBridge,
    screen_click: ScreenClickBridge,
    macro_record: MacroRecordBridge,
    macro_hotkeys: MacroHotkeyBridge,
    pressed: HashSet<Key>,
}

static CTX: Mutex<Option<HookCtx>> = Mutex::new(None);
static KEY_HOOK: AtomicIsize = AtomicIsize::new(0);
static MOUSE_HOOK: AtomicIsize = AtomicIsize::new(0);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);

fn hhook_from_atomic(v: &AtomicIsize) -> HHOOK {
    HHOOK(v.load(Ordering::SeqCst) as *mut _)
}

fn store_hhook(slot: &AtomicIsize, hook: HHOOK) {
    slot.store(hook.0 as isize, Ordering::SeqCst);
}

fn take_hhook(slot: &AtomicIsize) -> HHOOK {
    HHOOK(slot.swap(0, Ordering::SeqCst) as *mut _)
}

pub struct OsHotkeys {
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
    continue_wait: ContinueWaitBridge,
    screen_click: ScreenClickBridge,
    macro_record: MacroRecordBridge,
    macro_hotkeys: MacroHotkeyBridge,
}

impl OsHotkeys {
    pub fn new(
        continue_wait: ContinueWaitBridge,
        screen_click: ScreenClickBridge,
        macro_record: MacroRecordBridge,
        macro_hotkeys: MacroHotkeyBridge,
    ) -> Self {
        Self {
            stop: Arc::new(AtomicBool::new(false)),
            join: Mutex::new(None),
            continue_wait,
            screen_click,
            macro_record,
            macro_hotkeys,
        }
    }
}

impl HotkeyService for OsHotkeys {
    fn start(&mut self, callbacks: HotkeyCallbacks) -> Result<(), HotkeyError> {
        self.stop();
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::SeqCst);

        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), HotkeyError>>();
        let continue_wait = self.continue_wait.clone();
        let screen_click = self.screen_click.clone();
        let macro_record = self.macro_record.clone();
        let macro_hotkeys = self.macro_hotkeys.clone();

        let handle = thread::Builder::new()
            .name("sqyre-hotkeys".into())
            .spawn(move || {
                *CTX.lock() = Some(HookCtx {
                    stop,
                    callbacks,
                    continue_wait,
                    screen_click,
                    macro_record,
                    macro_hotkeys,
                    pressed: HashSet::new(),
                });

                let install = (|| -> Result<(), HotkeyError> {
                    // SAFETY: LL hooks; callback is valid for the lifetime of this thread.
                    let key =
                        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0) }
                            .map_err(|e| HotkeyError::Install(format!("WH_KEYBOARD_LL: {e}")))?;
                    // SAFETY: same as above for mouse.
                    let mouse =
                        unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) }
                            .map_err(|e| {
                                // SAFETY: `key` was just installed above and is not yet
                                // stored, so nothing else unhooks it.
                                let _ = unsafe { UnhookWindowsHookEx(key) };
                                HotkeyError::Install(format!("WH_MOUSE_LL: {e}"))
                            })?;
                    store_hhook(&KEY_HOOK, key);
                    store_hhook(&MOUSE_HOOK, mouse);
                    // SAFETY: GetCurrentThreadId is always safe; this is the hook thread that
                    // later receives PostThreadMessageW(WM_QUIT) from stop().
                    HOOK_THREAD_ID.store(unsafe { GetCurrentThreadId() }, Ordering::SeqCst);
                    Ok(())
                })();

                if let Err(e) = install {
                    *CTX.lock() = None;
                    let _ = ready_tx.send(Err(e));
                    return;
                }
                let _ = ready_tx.send(Ok(()));

                let mut msg = MSG::default();
                loop {
                    // SAFETY: standard Win32 message pump for the hook thread.
                    let ret = unsafe { GetMessageW(&mut msg, None, 0, 0) };
                    if ret.0 == 0 || ret.0 == -1 {
                        break;
                    }
                    // SAFETY: `msg` was filled by the successful GetMessageW above.
                    unsafe {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                unhook_all();
                *CTX.lock() = None;
                HOOK_THREAD_ID.store(0, Ordering::SeqCst);
            })
            .map_err(|e| HotkeyError::ThreadSpawn(e.to_string()))?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                *self.join.lock() = Some(handle);
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = handle.join();
                Err(e)
            }
            Err(_) => {
                let _ = handle.join();
                Err(HotkeyError::Install(
                    "hotkey thread exited before ready".into(),
                ))
            }
        }
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let tid = HOOK_THREAD_ID.load(Ordering::SeqCst);
        if tid != 0 {
            // SAFETY: wakes GetMessageW on the hook thread.
            let _ = unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
        }
        if let Some(handle) = self.join.lock().take() {
            let _ = handle.join();
        }
        unhook_all();
        *CTX.lock() = None;
        HOOK_THREAD_ID.store(0, Ordering::SeqCst);
    }
}

fn unhook_all() {
    let key = take_hhook(&KEY_HOOK);
    let mouse = take_hhook(&MOUSE_HOOK);
    if !key.0.is_null() {
        // SAFETY: hook installed by this process.
        let _ = unsafe { UnhookWindowsHookEx(key) };
    }
    if !mouse.0.is_null() {
        // SAFETY: hook installed by this process.
        let _ = unsafe { UnhookWindowsHookEx(mouse) };
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let _ = std::panic::catch_unwind(|| handle_keyboard(wparam, lparam));
    }
    let hook = hhook_from_atomic(&KEY_HOOK);
    // SAFETY: forwarding to next hook in the chain.
    unsafe { CallNextHookEx(Some(hook), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        let msg = wparam.0 as u32;
        // Game mouse-look floods WM_MOUSEMOVE. Skip the CTX lock unless recording
        // / screen-click needs coordinates — otherwise Windows drops the keyboard
        // hook and unfocused Esc dies.
        let track_move = msg != WM_MOUSEMOVE
            || crate::macro_record::hook_wants_mouse_moves()
            || crate::screen_click::hook_wants_mouse_moves();
        if track_move {
            let _ = std::panic::catch_unwind(|| handle_mouse(wparam, lparam));
        }
    }
    let hook = hhook_from_atomic(&MOUSE_HOOK);
    // SAFETY: forwarding to next hook in the chain.
    unsafe { CallNextHookEx(Some(hook), code, wparam, lparam) }
}

fn handle_keyboard(wparam: WPARAM, lparam: LPARAM) {
    let msg = wparam.0 as u32;
    // SAFETY: lparam points at KBDLLHOOKSTRUCT for the duration of the hook call.
    let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    // Ignore our own / other injected keystrokes so Type actions cannot flood the hook.
    if kb.flags.contains(LLKHF_INJECTED) {
        return;
    }
    let extended = kb.flags.contains(LLKHF_EXTENDED);
    let Some(key) = vk_key(kb.vkCode, extended) else {
        return;
    };
    let is_press = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
    let is_release = matches!(msg, WM_KEYUP | WM_SYSKEYUP);
    if !is_press && !is_release {
        return;
    }

    // Work under the lock must stay tiny — Windows silently removes LL hooks that
    // exceed ~300ms. Fire callbacks only after releasing CTX.
    enum EscAction {
        None,
        Failsafe(Arc<dyn Fn() + Send + Sync>),
        StopMacros(Arc<dyn Fn() + Send + Sync>),
    }

    struct KeyUpdate {
        pressed: HashSet<Key>,
        continue_wait: ContinueWaitBridge,
        macro_hotkeys: MacroHotkeyBridge,
        on_fire: Arc<dyn Fn(String) + Send + Sync>,
        macro_record: Option<MacroRecordBridge>,
        esc: EscAction,
    }

    let update = {
        let mut guard = CTX.lock();
        let Some(ctx) = guard.as_mut() else {
            return;
        };
        if ctx.stop.load(Ordering::SeqCst) {
            return;
        }

        if is_press {
            ctx.pressed.insert(key);
        } else {
            ctx.pressed.remove(&key);
        }

        let mut esc = EscAction::None;
        if is_press {
            let ctrl = Key::Ctrl.held_in(&ctx.pressed);
            let shift = Key::Shift.held_in(&ctx.pressed);
            let panic_key = ctx.callbacks.panic_key.read().clone();
            let is_panic =
                !panic_key.is_empty() && !ctrl && !shift && key.as_str() == panic_key.as_str();
            if key == Key::Esc {
                if ctx.macro_record.on_escape() {
                    // Macro recording takes Esc.
                } else if ctx.screen_click.on_escape() {
                    // Point/area recording takes Esc; don't also stop macros.
                } else if crate::popup_escape::on_escape() {
                    // Open popup (hotkey chooser) takes Esc.
                } else if crate::failsafe_modifiers_held(&ctx.pressed) {
                    esc = EscAction::Failsafe(Arc::clone(&ctx.callbacks.on_failsafe));
                } else if is_panic && !ctx.continue_wait.continue_is_escape() {
                    esc = EscAction::StopMacros(Arc::clone(&ctx.callbacks.on_escape_stop));
                }
            } else if is_panic {
                esc = EscAction::StopMacros(Arc::clone(&ctx.callbacks.on_escape_stop));
            }
        }

        KeyUpdate {
            pressed: ctx.pressed.clone(),
            continue_wait: ctx.continue_wait.clone(),
            macro_hotkeys: ctx.macro_hotkeys.clone(),
            on_fire: Arc::clone(&ctx.callbacks.on_macro_hotkey),
            macro_record: ctx
                .macro_record
                .is_armed()
                .then(|| ctx.macro_record.clone()),
            esc,
        }
    };

    // Esc stop first — must not wait on hotkey/record bridge work.
    match update.esc {
        EscAction::Failsafe(cb) => cb(),
        EscAction::StopMacros(cb) => cb(),
        EscAction::None => {}
    }

    update.continue_wait.on_pressed_keys(&update.pressed);
    update
        .macro_hotkeys
        .on_pressed_keys(&update.pressed, &*update.on_fire);
    if let Some(rec) = update.macro_record.as_ref() {
        rec.sync_pressed_keys(&update.pressed);
    }
}

fn handle_mouse(wparam: WPARAM, lparam: LPARAM) {
    let msg = wparam.0 as u32;
    // SAFETY: lparam points at MSLLHOOKSTRUCT for the duration of the hook call.
    let mouse = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
    // SendInput absolute moves (and other injected input) must not enter this path —
    // flooding WH_MOUSE_LL is the usual reason Windows silently unhooks us, which
    // kills global hotkeys while Sqyre is unfocused.
    if mouse.flags & LLMHF_INJECTED != 0 {
        return;
    }

    let mut guard = CTX.lock();
    let Some(ctx) = guard.as_mut() else {
        return;
    };
    if ctx.stop.load(Ordering::SeqCst) {
        return;
    }

    if msg == WM_MOUSEMOVE {
        let record_armed = ctx.macro_record.is_armed();
        let click_armed = ctx.screen_click.is_armed();
        if !record_armed && !click_armed {
            return;
        }
        if !ctx.screen_click.grab_owns_input() {
            ctx.screen_click.on_mouse_move(mouse.pt.x, mouse.pt.y);
        }
        ctx.macro_record.on_mouse_move(mouse.pt.x, mouse.pt.y);
        return;
    }

    let (button, pressed) = match msg {
        WM_LBUTTONDOWN => (RecordMouseButton::Left, true),
        WM_LBUTTONUP => (RecordMouseButton::Left, false),
        WM_RBUTTONDOWN => (RecordMouseButton::Right, true),
        WM_RBUTTONUP => (RecordMouseButton::Right, false),
        WM_MBUTTONDOWN => (RecordMouseButton::Middle, true),
        WM_MBUTTONUP => (RecordMouseButton::Middle, false),
        _ => return,
    };
    if button == RecordMouseButton::Left {
        crate::pointer_buttons::set_left_button_down(pressed);
    }
    if button == RecordMouseButton::Right {
        crate::pointer_buttons::set_right_button_down(pressed);
    }
    ctx.macro_record.set_last_pos(mouse.pt.x, mouse.pt.y);
    ctx.screen_click.on_mouse_move(mouse.pt.x, mouse.pt.y);
    ctx.macro_record.on_button(button, pressed);
    if button == RecordMouseButton::Left
        && ctx.screen_click.is_armed()
        && !ctx.screen_click.block_hook_clicks()
    {
        if pressed {
            ctx.screen_click.on_left_click();
        } else {
            ctx.screen_click.on_left_release();
        }
    }
}

#[cfg(test)]
mod tests {
    fn vk_key_name(vk: u32, extended: bool) -> Option<&'static str> {
        crate::continue_wait::vk_key(vk, extended).map(sqyre_domain::Key::as_str)
    }

    #[test]
    fn vk_map_matches_sqyre_names() {
        assert_eq!(vk_key_name(0x1B, false), Some("esc"));
        assert_eq!(vk_key_name(0xA2, false), Some("ctrl"));
        assert_eq!(vk_key_name(0xA0, false), Some("shift"));
        assert_eq!(vk_key_name(0x41, false), Some("a"));
        assert_eq!(vk_key_name(0x0D, false), Some("enter"));
        assert_eq!(vk_key_name(0x0D, true), Some("num_enter"));
        assert_eq!(vk_key_name(0x08, false), Some("backspace"));
        assert_eq!(vk_key_name(0x2E, false), Some("delete"));
    }
}
