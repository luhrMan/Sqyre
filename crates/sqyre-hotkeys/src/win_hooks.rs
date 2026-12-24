//! Win32 low-level keyboard/mouse hooks for global hotkeys.
//!
//! Keeps the LL hook path fast (VK map only — no `AttachThreadInput` /
//! `ToUnicodeEx`) so Windows does not silently remove the hook.
//!
//! Injected input (`SendInput` mouse moves / typed keys) is skipped so automation
//! cannot flood the hook and cause Windows to drop it — that previously broke
//! global hotkeys whenever Sqyre was unfocused (focused path uses egui instead).
//!
//! Unfocused Esc uses this LL hook. UIPI blocks it when the foreground app is
//! higher integrity than Sqyre (e.g. a game run as Administrator) — match
//! elevation; extra poll/hotkey/raw-input sinks cannot bypass that.

use crate::continue_wait::ContinueWaitBridge;
use crate::error::HotkeyError;
use crate::macro_hotkeys::MacroHotkeyBridge;
use crate::macro_record::MacroRecordBridge;
use crate::router::{Bridges, HookEvent, HookRouter};
use crate::screen_click::ScreenClickBridge;
use crate::service::{HotkeyBackend, HotkeyCallbacks, HotkeyService};
use crate::HookTap;
use parking_lot::{Mutex, RwLock};
use sqyre_domain::MouseButton;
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

/// Who the hooks feed: the old bridges' router, or a tap.
enum Sink {
    Router(HookRouter),
    Tap(HookTap),
}

static CTX: Mutex<Option<Sink>> = Mutex::new(None);
/// The tap's move filter, read lock-free on every `WM_MOUSEMOVE`.
static TAP_WANTS_MOVES: RwLock<Option<Arc<dyn Fn() -> bool + Send + Sync>>> = RwLock::new(None);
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

/// The hook [`OsHotkeys`] watches.
pub(crate) fn session_backend() -> HotkeyBackend {
    HotkeyBackend::Win32LlHook
}

pub struct OsHotkeys {
    stop: Arc<AtomicBool>,
    join: Mutex<Option<JoinHandle<()>>>,
    bridges: Bridges,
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
            bridges: Bridges {
                continue_wait,
                screen_click,
                macro_record,
                macro_hotkeys,
            },
        }
    }
}

impl HotkeyService for OsHotkeys {
    fn start(&mut self, callbacks: HotkeyCallbacks) -> Result<(), HotkeyError> {
        self.stop();
        let stop = Arc::clone(&self.stop);
        stop.store(false, Ordering::SeqCst);
        let handle = spawn_hook_thread(Sink::Router(HookRouter::new(
            stop,
            callbacks,
            self.bridges.clone(),
        )))?;
        *self.join.lock() = Some(handle);
        Ok(())
    }

    fn backend(&self) -> HotkeyBackend {
        session_backend()
    }

    fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        stop_hook_thread(self.join.lock().take());
    }
}

/// Install the LL hooks on a new thread feeding `sink`, and pump its
/// messages until [`stop_hook_thread`].
fn spawn_hook_thread(sink: Sink) -> Result<JoinHandle<()>, HotkeyError> {
    let (ready_tx, ready_rx) = mpsc::channel::<Result<(), HotkeyError>>();
    let handle = thread::Builder::new()
        .name("sqyre-hotkeys".into())
        .spawn(move || {
            *CTX.lock() = Some(sink);

            let install = (|| -> Result<(), HotkeyError> {
                // SAFETY: LL hooks; callback is valid for the lifetime of this thread.
                let key =
                    unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), None, 0) }
                        .map_err(|e| HotkeyError::Install(format!("WH_KEYBOARD_LL: {e}")))?;
                // SAFETY: same as above for mouse.
                let mouse = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), None, 0) }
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
                clear_sink();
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
            clear_sink();
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
        })
        .map_err(|e| HotkeyError::ThreadSpawn(e.to_string()))?;

    match ready_rx.recv() {
        Ok(Ok(())) => Ok(handle),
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

/// End the hook thread's message pump, wait for it, and unhook.
fn stop_hook_thread(join: Option<JoinHandle<()>>) {
    let tid = HOOK_THREAD_ID.load(Ordering::SeqCst);
    if tid != 0 {
        // SAFETY: wakes GetMessageW on the hook thread.
        let _ = unsafe { PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
    if let Some(handle) = join {
        let _ = handle.join();
    }
    unhook_all();
    clear_sink();
    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
}

fn clear_sink() {
    *CTX.lock() = None;
    *TAP_WANTS_MOVES.write() = None;
}

/// Why a tap could not start. A Windows hook does not end on its own, so a
/// tap's [`HookTap::on_end`] is never called here.
#[derive(Debug, thiserror::Error)]
pub enum TapError {
    #[error("the OS hooks are already running")]
    Busy,
    #[error("cannot install the hooks")]
    Install(#[source] HotkeyError),
}

/// A running tap; dropping it unhooks and waits for the hook thread.
pub struct TapHandle {
    join: Option<JoinHandle<()>>,
}

impl Drop for TapHandle {
    fn drop(&mut self) {
        stop_hook_thread(self.join.take());
    }
}

impl OsHotkeys {
    /// Watch the OS hooks and hand every event to `tap` instead of the
    /// bridges, until the handle is dropped. One set of hooks runs at a
    /// time.
    pub fn tap(tap: HookTap) -> Result<TapHandle, TapError> {
        if CTX.lock().is_some() {
            return Err(TapError::Busy);
        }
        *TAP_WANTS_MOVES.write() = Some(Arc::clone(&tap.wants_moves));
        match spawn_hook_thread(Sink::Tap(tap)) {
            Ok(join) => Ok(TapHandle { join: Some(join) }),
            Err(e) => {
                *TAP_WANTS_MOVES.write() = None;
                Err(TapError::Install(e))
            }
        }
    }
}

/// Whether a move is wanted: by the old bridges, or by a tap.
fn wants_moves() -> bool {
    crate::router::wants_mouse_moves() || TAP_WANTS_MOVES.read().as_ref().is_some_and(|f| f())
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
        let track_move = msg != WM_MOUSEMOVE || wants_moves();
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
    let Some(key) = sqyre_domain::key_for_windows_vk(kb.vkCode, extended) else {
        return;
    };
    let is_press = matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN);
    let is_release = matches!(msg, WM_KEYUP | WM_SYSKEYUP);
    if !is_press && !is_release {
        return;
    }

    // Work under the lock must stay tiny — Windows silently removes LL hooks that
    // exceed ~300ms. Fire callbacks only after releasing CTX.
    let event = HookEvent::Key {
        key,
        pressed: is_press,
    };
    let then = match CTX.lock().as_mut() {
        Some(Sink::Router(r)) => r.route(event).map(Then::Effects),
        Some(Sink::Tap(t)) => Some(Then::Tap(Arc::clone(&t.on_event))),
        None => None,
    };
    match then {
        Some(Then::Effects(effects)) => effects.run(),
        Some(Then::Tap(on_event)) => on_event(event),
        None => {}
    }
}

/// What a key still does once `CTX` is released.
enum Then {
    Effects(crate::router::KeyEffects),
    Tap(Arc<dyn Fn(HookEvent) + Send + Sync>),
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

    let (x, y) = (mouse.pt.x, mouse.pt.y);
    let (button, pressed) = match msg {
        WM_MOUSEMOVE => {
            route_pointer(HookEvent::Move { x, y });
            return;
        }
        WM_LBUTTONDOWN => (MouseButton::Left, true),
        WM_LBUTTONUP => (MouseButton::Left, false),
        WM_RBUTTONDOWN => (MouseButton::Right, true),
        WM_RBUTTONUP => (MouseButton::Right, false),
        WM_MBUTTONDOWN => (MouseButton::Middle, true),
        WM_MBUTTONUP => (MouseButton::Middle, false),
        _ => return,
    };
    route_pointer(HookEvent::Button {
        button,
        pressed,
        at: Some((x, y)),
    });
}

/// Pointer events act inside `route` and leave no callbacks to run later;
/// a tap runs after `CTX` is released.
fn route_pointer(event: HookEvent) {
    let tap = match CTX.lock().as_mut() {
        Some(Sink::Router(router)) => {
            let _no_key_effects = router.route(event);
            None
        }
        Some(Sink::Tap(t)) => Some(Arc::clone(&t.on_event)),
        None => None,
    };
    if let Some(on_event) = tap {
        on_event(event);
    }
}
