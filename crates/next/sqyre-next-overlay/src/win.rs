//! Layered topmost buttons on a dedicated thread.
//!
//! The window thread owns every HWND. Clicks enqueue a macro or request stop
//! without waiting for an egui frame. When overlay buttons are left out of
//! detection, they are hidden for the whole macro (and excluded from capture
//! with `WDA_EXCLUDEFROMCAPTURE` until the hide lands).

use crate::host_common::{
    layered_update, point_in_rounded_rect, HostQueues, OverlayButtonSpec, SpecDelta,
    TipRefreshInput,
};
use crate::host_core::{
    apply_hosted_visibility, apply_hub_fan_cmd, press_button, reconcile_specs, release_button,
    tick_hub_fan, HostCore, HubFanHost, Live, RelocateDrag, SpecHost,
};
use crate::host_handle::{HostBackend, HostCmd, HostHandle, HostStartError};
use crate::popup_menu::{MenuEvent, MenuPurpose, MenuResult, PopupMenu};
use crate::raster::{self, tip_corner_px, ButtonPaint};
use parking_lot::Mutex;
use sqyre_next_ports::diag::{mark_site, note};
use sqyre_next_theme::brand_s::SWEEP_PER_SEC;
use std::cell::Cell;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::{
    GetLastError, COLORREF, ERROR_CLASS_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
    SIZE, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateRoundRectRgn, DeleteDC, DeleteObject, SelectObject,
    SetWindowRgn, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetCapture, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE,
    TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, LoadCursorW,
    PeekMessageW, RegisterClassW, SetCursor, SetWindowDisplayAffinity, ShowWindow,
    TranslateMessage, UpdateLayeredWindow, CS_HREDRAW, CS_VREDRAW, HCURSOR, HTCLIENT,
    HTTRANSPARENT, IDC_ARROW, IDC_SIZEALL, MA_NOACTIVATE, MSG, PM_REMOVE, SW_HIDE,
    SW_SHOWNOACTIVATE, ULW_ALPHA, WDA_EXCLUDEFROMCAPTURE, WDA_NONE, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCHITTEST, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

/// Run `f` inside `catch_unwind`, the panic containment every FFI
/// callback here needs (unwinding across `extern "system"` is
/// undefined). Copied from `sqyre-ports`' `ffi_guard.rs` at
/// `f40e66e1`, minus its tests; on panic: mark the site, note it,
/// return `fallback`.
fn catch_ffi<R>(site: &str, fallback: R, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            mark_site(site);
            note(&format!("ffi panic at {site}"));
            fallback
        }
    }
}

const CLASS_NAME: windows::core::PCWSTR = w!("SqyreOverlayButton");
const POLL_MS: u64 = 16;
/// `WM_MOUSELEAVE` is declared under `Win32_UI_Controls` in the windows crate.
const WM_MOUSELEAVE: u32 = 675;

/// Window handle shared with the capture thread.
///
/// `HWND` is a raw pointer, so the windows crate does not implement `Send`.
/// The capture thread only passes the value to `SetWindowDisplayAffinity`.
#[derive(Clone, Copy)]
struct ShareHwnd(HWND);

// SAFETY: the value is an opaque handle. Callers never dereference it.
unsafe impl Send for ShareHwnd {}
// SAFETY: copies of the handle are plain integers. The mutex orders the list.
unsafe impl Sync for ShareHwnd {}

thread_local! {
    static HOST: Cell<*mut HostState> = const { Cell::new(std::ptr::null_mut()) };
}

/// Start the Win32 host thread. Clicks enqueue into `pending` immediately.
///
/// Capture omit sets display affinity on the capture thread instead of a host command.
pub fn start(
    queues: HostQueues,
    monitors: Arc<dyn sqyre_next_ports::MonitorLayout>,
) -> Result<HostHandle, HostStartError> {
    let hwnds = Arc::new(Mutex::new(Vec::new()));
    let hwnds_hook = Arc::clone(&hwnds);
    // The omit hook's own flag: the loop copies it into `core.capture_omit`
    // and new windows read it for their initial affinity. No kept-crate
    // global is read (the façade's SpanCounter drives the hook).
    let omitted = Arc::new(AtomicBool::new(false));
    let omitted_hook = Arc::clone(&omitted);
    HostHandle::spawn(
        HostBackend::Win32,
        "sqyre-win-overlay",
        queues,
        |_| {
            Arc::new(move |omit| {
                omitted_hook.store(omit, Ordering::Relaxed);
                apply_affinity(&hwnds_hook.lock(), omit);
            })
        },
        move |cmd_rx, queues, stop| host_loop(cmd_rx, queues, hwnds, omitted, monitors, stop),
    )
}

/// Win32 window and cached pixels for one hosted button.
struct WinButton {
    hwnd: HWND,
    phase: f32,
    bgra: Vec<u8>,
}

type LiveButton = Live<WinButton>;

struct TipWindow {
    hwnd: HWND,
    for_id: String,
    text: String,
    ui_scale: f32,
    mapped: bool,
}

struct ContextMenuWindow {
    hwnd: HWND,
    menu: PopupMenu,
    mapped: bool,
}

struct HostState {
    /// Buttons, shared queues, fan, and relocate / capture-omit flags.
    core: HostCore<WinButton>,
    tip: Option<TipWindow>,
    context: Option<ContextMenuWindow>,
    hwnds: Arc<Mutex<Vec<ShareHwnd>>>,
    /// Capture-omit flag the omit hook sets (see `start`).
    omitted: Arc<AtomicBool>,
    /// Monitor layout tooltip and menu placement picks from.
    monitors: Arc<dyn sqyre_next_ports::MonitorLayout>,
    drag: Option<RelocateDrag>,
    arrow: HCURSOR,
    size_all: HCURSOR,
    module: HINSTANCE,
    last_busy: Instant,
}

fn host_loop(
    cmd_rx: Receiver<HostCmd>,
    queues: HostQueues,
    hwnds: Arc<Mutex<Vec<ShareHwnd>>>,
    omitted: Arc<AtomicBool>,
    monitors: Arc<dyn sqyre_next_ports::MonitorLayout>,
    stop: Arc<AtomicBool>,
) {
    if ensure_class().is_err() {
        note("overlay-win: RegisterClassW failed");
        return;
    }
    // SAFETY: module handle is the process image; cursors are shared stock objects.
    let (module, arrow, size_all) = unsafe {
        let Ok(instance) = GetModuleHandleW(None) else {
            note("overlay-win: GetModuleHandleW failed");
            return;
        };
        let arrow = LoadCursorW(None, IDC_ARROW).unwrap_or_default();
        let size_all = LoadCursorW(None, IDC_SIZEALL).unwrap_or(arrow);
        (HINSTANCE::from(instance), arrow, size_all)
    };
    let mut state = HostState {
        core: HostCore::new(queues),
        tip: None,
        context: None,
        hwnds,
        omitted,
        monitors,
        drag: None,
        arrow,
        size_all,
        module,
        last_busy: Instant::now(),
    };
    HOST.with(|slot| slot.set(std::ptr::from_mut(&mut state)));
    crate::fps_diag::note_enabled_once();
    while !stop.load(Ordering::Relaxed) {
        loop {
            match cmd_rx.try_recv() {
                Ok(HostCmd::SetButtons(specs)) => reconcile_specs(&mut state, specs),
                Ok(HostCmd::SetRelocateMode(enabled)) => {
                    if !enabled {
                        state.cancel_drag();
                    }
                    state.core.relocate = enabled;
                    hide_tip(&mut state);
                    apply_visibility(&mut state);
                }
                Ok(HostCmd::SetVisibilityMap(map)) => {
                    state.core.queues.visibility = map;
                    apply_visibility(&mut state);
                }
                Ok(HostCmd::SetWake(wake)) => state.core.wake = Some(wake),
                Ok(HostCmd::SetHubFanDismiss(enabled)) => {
                    if state.core.set_hub_fan_dismiss(enabled) {
                        note(&format!("overlay-win: hub_fan_dismiss={enabled}"));
                    }
                }
                Ok(HostCmd::SetHubFan { expanded, snap }) => {
                    apply_hub_fan_cmd(&mut state, expanded, snap);
                }
                // No X11 stacking, hotkey chooser, or command-driven capture omit here.
                Ok(
                    HostCmd::SetRelocateKeepAbove(_)
                    | HostCmd::ShowChooser(_)
                    | HostCmd::HideChooser,
                ) => {}
                Ok(HostCmd::Shutdown) => {
                    stop.store(true, Ordering::Relaxed);
                    break;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    stop.store(true, Ordering::Relaxed);
                    break;
                }
            }
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        // SAFETY: messages belong to this thread; HOST is set so the wndproc can see `state`.
        unsafe { drain_messages() };
        tick_busy(&mut state);
        // Capture omit is a process-wide flag here (display affinity), not a command.
        state.core.capture_omit = state.omitted.load(Ordering::Relaxed);
        let fan_animating = tick_hub_fan(&mut state);
        apply_visibility(&mut state);
        poll_context_menu_escape(&mut state);
        if state.context.as_ref().is_some_and(|m| m.mapped) {
            poll_context_menu_outside_dismiss(&mut state);
        } else if state.core.hub_fan_dismiss {
            poll_hub_fan_outside_dismiss(&mut state);
        }
        let poll_ms = if fan_animating {
            crate::hub_fan::HUB_FAN_TICK_MS
        } else {
            POLL_MS
        };
        let mapped = state.core.buttons.values().filter(|b| b.mapped).count() as u32;
        crate::fps_diag::host_tick(crate::fps_diag::OverlayFpsSnapshot {
            mapped_faces: mapped,
            mapped_hits: mapped,
            click_through: false,
            poll_ms,
        });
        thread::sleep(Duration::from_millis(poll_ms));
    }
    destroy_all(&mut state);
    HOST.with(|slot| slot.set(std::ptr::null_mut()));
    note("overlay: windows button host stopped");
}

impl HubFanHost for HostState {
    type Os = WinButton;
    const TAG: &'static str = "win";

    fn core(&self) -> &HostCore<WinButton> {
        &self.core
    }

    fn core_mut(&mut self) -> &mut HostCore<WinButton> {
        &mut self.core
    }

    fn move_mapped(&mut self, id: &str) {
        let Some(live) = self.core.buttons.get_mut(id) else {
            return;
        };
        let (x, y, w, h) = (
            live.spec.face.x,
            live.spec.face.y,
            live.spec.face.w.max(1),
            live.spec.face.h.max(1),
        );
        if live.bgra.is_empty() {
            paint_live(live);
        } else {
            blit_layered(live.hwnd, x, y, w, h, &live.bgra);
        }
    }

    fn sync_input(&mut self, _id: &str) {
        // Hit testing reads `input_enabled` from the live spec on WM_NCHITTEST.
    }

    fn set_mapped(&mut self, id: &str, show: bool) {
        let Some(btn) = self.core.buttons.get(id) else {
            return;
        };
        // SAFETY: `hwnd` was created on this thread and not yet destroyed.
        unsafe {
            let _ = ShowWindow(btn.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        if !show && self.tip.as_ref().is_some_and(|t| t.for_id == id) {
            hide_tip(self);
        }
    }

    fn flush(&mut self) {
        // Layered windows blit immediately; nothing is queued.
    }
}

impl SpecHost for HostState {
    fn create(&mut self, spec: OverlayButtonSpec) {
        let id = spec.id.clone();
        match create_button(self, spec) {
            Some(live) => {
                self.core.buttons.insert(id, live);
            }
            None => note(&format!("overlay-win: create_button failed id={id}")),
        }
    }

    fn update(&mut self, id: &str, delta: SpecDelta) {
        let dragging = self.drag.as_ref().is_some_and(|d| d.id() == id);
        let Some(live) = self.core.buttons.get_mut(id) else {
            return;
        };
        let up = layered_update(delta, dragging, !live.bgra.is_empty());
        let face = live.spec.face;
        let (w, h) = (face.w.max(1), face.h.max(1));
        if up.region {
            // Region uses the new size. Recreate it before the next paint.
            set_round_region(live.hwnd, w, h, face.corner_radius);
        }
        if up.repaint {
            paint_live(live);
        } else if up.reblit {
            // Layered windows place via UpdateLayeredWindow — reuse cached pixels
            // so hub fan travel does not re-rasterize every frame.
            blit_layered(live.hwnd, face.x, face.y, w, h, &live.bgra);
        }
    }

    fn destroy(&mut self, live: LiveButton) {
        destroy_hwnd(self, live.hwnd);
    }

    fn drag_id(&self) -> Option<&str> {
        self.drag.as_ref().map(RelocateDrag::id)
    }

    fn cancel_drag(&mut self) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let id = drag.id().to_string();
        if drag.cancel(&mut self.core).is_some() {
            reblit_button(self, &id);
        }
    }

    fn tip_view(&self) -> Option<TipRefreshInput<'_>> {
        self.tip.as_ref().map(|tip| TipRefreshInput {
            for_id: tip.for_id.as_str(),
            text: tip.text.as_str(),
            ui_scale: tip.ui_scale,
            mapped: tip.mapped,
        })
    }

    fn show_tip(&mut self, id: &str) {
        show_tip(self, id);
    }

    fn hide_tip(&mut self) {
        hide_tip(self);
    }

    fn after_specs(&mut self) {
        sync_hwnd_list(self);
    }
}

fn create_button(state: &mut HostState, spec: OverlayButtonSpec) -> Option<LiveButton> {
    let w = spec.face.w.max(1);
    let h = spec.face.h.max(1);
    let title = windows::core::HSTRING::from("Sqyre");
    // SAFETY: class is registered; the popup is owned by this thread until `destroy_hwnd`.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            &title,
            WS_POPUP,
            spec.face.x,
            spec.face.y,
            w as i32,
            h as i32,
            None,
            None,
            Some(state.module),
            None,
        )
        .ok()?
    };
    set_round_region(hwnd, w, h, spec.face.corner_radius);
    if state.omitted.load(Ordering::Relaxed) {
        apply_affinity(&[ShareHwnd(hwnd)], true);
    }
    let mut live = Live::new(
        spec,
        WinButton {
            hwnd,
            phase: 0.0,
            bgra: Vec::new(),
        },
    );
    paint_live(&mut live);
    Some(live)
}

fn tick_busy(state: &mut HostState) {
    let dt = state.last_busy.elapsed().as_secs_f32();
    if dt < 0.05 {
        return;
    }
    state.last_busy = Instant::now();
    let dt = dt.clamp(0.0, 0.25);
    let ids: Vec<String> = state.core.buttons.keys().cloned().collect();
    for id in ids {
        let busy = state
            .core
            .buttons
            .get(&id)
            .is_some_and(|b| b.spec.busy && b.mapped);
        if !busy {
            if let Some(btn) = state.core.buttons.get_mut(&id) {
                btn.phase = 0.0;
            }
            continue;
        }
        if let Some(btn) = state.core.buttons.get_mut(&id) {
            btn.phase = (btn.phase + SWEEP_PER_SEC * dt) % 1.0;
        }
        repaint_button(state, &id);
    }
}

fn apply_visibility(state: &mut HostState) {
    apply_hosted_visibility(state);
}

fn repaint_button(state: &mut HostState, id: &str) {
    let Some(btn) = state.core.buttons.get_mut(id) else {
        return;
    };
    paint_live(btn);
}

fn paint_live(btn: &mut LiveButton) {
    let w = btn.spec.face.w.max(1);
    let h = btn.spec.face.h.max(1);
    let rgba = raster::rasterize_argb(&ButtonPaint::from_face(
        &btn.spec.face,
        btn.hovered,
        btn.spec.busy,
        btn.phase,
    ));
    btn.bgra = rgba_to_bgra(&rgba);
    blit_layered(btn.hwnd, btn.spec.face.x, btn.spec.face.y, w, h, &btn.bgra);
}

fn show_tip(state: &mut HostState, id: &str) {
    if state.core.relocate || state.drag.is_some() {
        hide_tip(state);
        return;
    }
    let Some(btn) = state.core.buttons.get(id) else {
        return;
    };
    if !btn.mapped {
        hide_tip(state);
        return;
    }
    let text = btn.spec.tip.trim().to_string();
    if text.is_empty() {
        hide_tip(state);
        return;
    }
    let ui_scale = btn.spec.ui_scale.max(0.01);
    if state.tip.as_ref().is_some_and(|t| {
        t.mapped
            && t.for_id == id
            && t.text == text
            && (t.ui_scale - ui_scale).abs() <= f32::EPSILON
    }) {
        return;
    }
    let monitors = crate::host_common::monitor_rects(state.monitors.as_ref());
    let Some(layout) = crate::os_popup::layout_tip(&btn.spec, &monitors) else {
        hide_tip(state);
        return;
    };
    let bgra = rgba_to_bgra(&layout.rgba);
    let crate::os_popup::TipLayout {
        text,
        ui_scale,
        w: tw,
        h: th,
        x: tip_x,
        y: tip_y,
        ..
    } = layout;
    if state.tip.is_none() {
        // SAFETY: same class and module as the buttons; destroyed in `destroy_all`.
        let hwnd = unsafe {
            match CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TRANSPARENT,
                CLASS_NAME,
                &windows::core::HSTRING::from(format!("{} tip", "Sqyre")),
                WS_POPUP,
                tip_x,
                tip_y,
                tw as i32,
                th as i32,
                None,
                None,
                Some(state.module),
                None,
            ) {
                Ok(hwnd) => hwnd,
                Err(_) => return,
            }
        };
        set_round_region(hwnd, tw, th, tip_corner_px(ui_scale));
        if state.omitted.load(Ordering::Relaxed) {
            apply_affinity(&[ShareHwnd(hwnd)], true);
        }
        state.tip = Some(TipWindow {
            hwnd,
            for_id: id.to_string(),
            text: text.clone(),
            ui_scale,
            mapped: false,
        });
        sync_hwnd_list(state);
    }
    let Some(tip) = state.tip.as_mut() else {
        return;
    };
    tip.for_id = id.to_string();
    tip.text = text;
    tip.ui_scale = ui_scale;
    set_round_region(tip.hwnd, tw, th, tip_corner_px(ui_scale));
    blit_layered(tip.hwnd, tip_x, tip_y, tw, th, &bgra);
    if !tip.mapped {
        // SAFETY: tip HWND is live on this thread.
        unsafe {
            let _ = ShowWindow(tip.hwnd, SW_SHOWNOACTIVATE);
        }
        tip.mapped = true;
    }
}

fn hide_tip(state: &mut HostState) {
    let Some(tip) = state.tip.as_mut() else {
        return;
    };
    if tip.mapped {
        // SAFETY: tip HWND is live on this thread.
        unsafe {
            let _ = ShowWindow(tip.hwnd, SW_HIDE);
        }
        tip.mapped = false;
    }
}

fn open_overlay_context_menu(state: &mut HostState, id: &str) {
    hide_tip(state);
    close_context_menu(state, None);
    let title = state
        .core
        .buttons
        .get(id)
        .map(|b| b.spec.tip.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or(id)
        .to_string();
    let mut pt = POINT::default();
    // SAFETY: `pt` is a valid out-param for the cursor position.
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    let purpose = MenuPurpose::Context {
        button_id: id.to_string(),
    };
    let names = crate::context_menu_row_names();
    let monitors = crate::host_common::monitor_rects(state.monitors.as_ref());
    let Some((menu, rgba)) = PopupMenu::open(purpose, title, names, pt.x, pt.y, &monitors) else {
        note("overlay-win: context menu raster empty");
        return;
    };
    let (x, y, w, h) = (menu.x, menu.y, menu.w, menu.h);
    // SAFETY: same class/module as buttons; destroyed in close/destroy_all.
    let hwnd = unsafe {
        match CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            CLASS_NAME,
            &windows::core::HSTRING::from(format!("{} menu", "Sqyre")),
            WS_POPUP,
            x,
            y,
            w as i32,
            h as i32,
            None,
            None,
            Some(state.module),
            None,
        ) {
            Ok(hwnd) => hwnd,
            Err(_) => {
                note("overlay-win: context menu CreateWindowExW failed");
                return;
            }
        }
    };
    set_round_region(hwnd, w, h, tip_corner_px(1.0));
    if state.omitted.load(Ordering::Relaxed) {
        apply_affinity(&[ShareHwnd(hwnd)], true);
    }
    blit_layered(hwnd, x, y, w, h, &rgba_to_bgra(&rgba));
    // SAFETY: menu HWND is live on this thread.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        let _ = SetCapture(hwnd);
    }
    state.context = Some(ContextMenuWindow {
        hwnd,
        menu,
        mapped: true,
    });
    sync_hwnd_list(state);
    note(&format!("overlay-win: context menu id={id} at {x},{y}"));
    if let Some(wake) = &state.core.wake {
        wake();
    }
}

/// Destroy the context menu and hand `result` to the app.
fn close_context_menu(state: &mut HostState, result: Option<MenuResult>) {
    if let Some(menu) = state.context.take() {
        // SAFETY: release capture taken in open_overlay_context_menu.
        unsafe {
            if GetCapture() == menu.hwnd {
                let _ = ReleaseCapture();
            }
            let _ = ShowWindow(menu.hwnd, SW_HIDE);
        }
        destroy_hwnd(state, menu.hwnd);
        sync_hwnd_list(state);
    }
    if let Some(result) = result {
        crate::host_core::deliver_menu_result(&state.core, result);
    }
}

fn repaint_context_menu(state: &mut HostState) {
    let Some(ctx) = state.context.as_mut() else {
        return;
    };
    let Some(rgba) = ctx.menu.paint() else {
        return;
    };
    let m = &ctx.menu;
    blit_layered(ctx.hwnd, m.x, m.y, m.w, m.h, &rgba_to_bgra(&rgba));
}

fn apply_menu_event(state: &mut HostState, event: MenuEvent) {
    match event {
        MenuEvent::None => {}
        MenuEvent::Repaint => repaint_context_menu(state),
        MenuEvent::Close(result) => close_context_menu(state, Some(result)),
    }
}

/// Feed the open menu one input and apply what it decides.
fn with_menu(state: &mut HostState, f: impl FnOnce(&mut PopupMenu) -> MenuEvent) {
    let Some(ctx) = state.context.as_mut() else {
        return;
    };
    let event = f(&mut ctx.menu);
    apply_menu_event(state, event);
}

fn poll_context_menu_escape(state: &mut HostState) {
    let Some(ctx) = state.context.as_mut().filter(|m| m.mapped) else {
        return;
    };
    // SAFETY: VK_ESCAPE is a valid virtual-key code for GetAsyncKeyState.
    let down = unsafe { GetAsyncKeyState(i32::from(VK_ESCAPE.0)) } < 0;
    if let Some(result) = ctx.menu.escape(down) {
        close_context_menu(state, Some(result));
    }
}

/// Cancel the context menu on a left-press outside its rect (same as Cancel).
///
/// Complements `SetCapture` for cases where the game eats mouse messages.
fn poll_context_menu_outside_dismiss(state: &mut HostState) {
    let (btn1, pos) = pointer_sample();
    let Some(ctx) = state.context.as_mut().filter(|m| m.mapped) else {
        return;
    };
    let Some(result) = ctx.menu.outside_press(btn1, pos) else {
        return;
    };
    note("overlay-win: context menu dismiss (poll outside)");
    mark_site("overlay-win:context-dismiss=poll_outside");
    close_context_menu(state, Some(result));
}

/// Global left button and cursor position for outside-press polling.
fn pointer_sample() -> (bool, Option<(i32, i32)>) {
    let btn1 = sqyre_next_adapters::host::left_button_down();
    let mut pt = POINT::default();
    // SAFETY: `pt` is a valid out-param for the cursor position.
    let pos = unsafe { GetCursorPos(&mut pt) }
        .is_ok()
        .then_some((pt.x, pt.y));
    (btn1, pos)
}

fn poll_hub_fan_outside_dismiss(state: &mut HostState) {
    let (btn1, pos) = pointer_sample();
    crate::host_core::poll_hub_fan_dismiss(state, btn1, pos);
}

fn on_button_down(state: &mut HostState, id: &str, client_x: i32, client_y: i32) {
    // Capture on every press so the release comes back here even when the
    // pointer leaves the button (drag-off cancels; relocate keeps moving).
    if let Some(btn) = state.core.buttons.get(id) {
        // SAFETY: button HWND is live on this thread; released in on_button_up.
        unsafe {
            let _ = SetCapture(btn.hwnd);
        }
    }
    if state.core.relocate {
        let face = state.core.buttons.get(id).map(|b| b.spec.face);
        state.drag =
            face.and_then(|f| RelocateDrag::begin(&state.core, id, f.x + client_x, f.y + client_y));
        hide_tip(state);
        return;
    }
    press_button(state, id);
}

fn on_drag_move(state: &mut HostState) {
    let Some(drag) = state.drag.as_ref() else {
        return;
    };
    let mut pt = POINT::default();
    // SAFETY: `pt` is a valid out-param for the cursor position.
    if unsafe { GetCursorPos(&mut pt) }.is_err() {
        return;
    }
    if drag.move_to(&mut state.core, pt.x, pt.y).is_some() {
        let id = drag.id().to_string();
        reblit_button(state, &id);
    }
}

/// Re-place a layered button at its spec position from cached pixels.
fn reblit_button(state: &HostState, id: &str) {
    let Some(btn) = state.core.buttons.get(id) else {
        return;
    };
    let face = btn.spec.face;
    blit_layered(
        btn.hwnd,
        face.x,
        face.y,
        face.w.max(1),
        face.h.max(1),
        &btn.bgra,
    );
}

fn on_button_up(state: &mut HostState) {
    // SAFETY: release only matters while this thread holds the capture.
    unsafe {
        if !GetCapture().is_invalid() {
            let _ = ReleaseCapture();
        }
    }
    let Some(drag) = state.drag.take() else {
        let mut pt = POINT::default();
        // SAFETY: `pt` is a valid out-param for the cursor position.
        let over = if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            crate::host_core::button_at(&state.core, pt.x, pt.y)
        } else {
            None
        };
        release_button(state, over.as_deref());
        return;
    };
    drag.commit(&state.core);
}

fn on_hover(state: &mut HostState, id: &str, hovered: bool) {
    let changed = state
        .core
        .buttons
        .get(id)
        .is_some_and(|b| b.hovered != hovered);
    if let Some(btn) = state.core.buttons.get_mut(id) {
        btn.hovered = hovered;
    }
    if hovered {
        if let Some(btn) = state.core.buttons.get(id) {
            // SAFETY: button HWND is live. One leave event ends the hover.
            unsafe {
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: btn.hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut track);
            }
        }
        show_tip(state, id);
    } else if state.tip.as_ref().is_some_and(|t| t.for_id == id) {
        hide_tip(state);
    }
    if changed {
        let id = id.to_string();
        repaint_button(state, &id);
    }
}

fn button_at(state: &HostState, hwnd: HWND) -> Option<String> {
    state
        .core
        .buttons
        .iter()
        .find(|(_, b)| b.hwnd == hwnd)
        .map(|(id, _)| id.clone())
}

fn hit_test(state: &HostState, hwnd: HWND, screen_x: i32, screen_y: i32) -> LRESULT {
    if state.tip.as_ref().is_some_and(|t| t.hwnd == hwnd) {
        return LRESULT(HTTRANSPARENT as isize);
    }
    if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
        let _ = (screen_x, screen_y);
        return LRESULT(HTCLIENT as isize);
    }
    let Some((_, btn)) = state.core.buttons.iter().find(|(_, b)| b.hwnd == hwnd) else {
        return LRESULT(HTCLIENT as isize);
    };
    let running = state
        .core
        .queues
        .running_macro
        .lock()
        .as_ref()
        .is_some_and(|n| !n.as_str().trim().is_empty());
    let pass = !btn.spec.input_enabled
        || (btn.spec.busy && running && !state.core.queues.press_stops.load(Ordering::Relaxed));
    if pass {
        return LRESULT(HTTRANSPARENT as isize);
    }
    let local_x = screen_x - btn.spec.face.x;
    let local_y = screen_y - btn.spec.face.y;
    if point_in_rounded_rect(
        local_x,
        local_y,
        btn.spec.face.w,
        btn.spec.face.h,
        btn.spec.face.corner_radius,
    ) {
        LRESULT(HTCLIENT as isize)
    } else {
        LRESULT(HTTRANSPARENT as isize)
    }
}

fn lparam_xy(lp: LPARAM) -> (i32, i32) {
    let v = lp.0 as u32;
    let x = (v & 0xffff) as i16 as i32;
    let y = ((v >> 16) & 0xffff) as i16 as i32;
    (x, y)
}

fn sync_hwnd_list(state: &HostState) {
    let mut list = Vec::new();
    list.extend(state.core.buttons.values().map(|b| ShareHwnd(b.hwnd)));
    if let Some(tip) = &state.tip {
        list.push(ShareHwnd(tip.hwnd));
    }
    if let Some(menu) = &state.context {
        list.push(ShareHwnd(menu.hwnd));
    }
    *state.hwnds.lock() = list;
}

fn destroy_hwnd(state: &HostState, hwnd: HWND) {
    state.hwnds.lock().retain(|h| h.0 != hwnd);
    // SAFETY: `hwnd` was created on this thread.
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

fn destroy_all(state: &mut HostState) {
    close_context_menu(state, None);
    hide_tip(state);
    if let Some(tip) = state.tip.take() {
        destroy_hwnd(state, tip.hwnd);
    }
    let buttons = std::mem::take(&mut state.core.buttons);
    for (_, live) in buttons {
        destroy_hwnd(state, live.hwnd);
    }
    state.hwnds.lock().clear();
}

fn apply_affinity(hwnds: &[ShareHwnd], omit: bool) {
    let mode = if omit {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    };
    for hwnd in hwnds {
        if hwnd.0.is_invalid() {
            continue;
        }
        // SAFETY: affinity is a window property; the HWND is either live or the call fails.
        unsafe {
            let _ = SetWindowDisplayAffinity(hwnd.0, mode);
        }
    }
}

fn set_round_region(hwnd: HWND, w: u32, h: u32, radius: f32) {
    let r = radius.round().max(0.0) as i32;
    if r <= 0 || w == 0 || h == 0 {
        return;
    }
    // SAFETY: the region is handed to the window, which owns it after a successful set.
    unsafe {
        let rgn = CreateRoundRectRgn(0, 0, w as i32, h as i32, r * 2, r * 2);
        if rgn.is_invalid() {
            return;
        }
        if SetWindowRgn(hwnd, Some(rgn), true) == 0 {
            let _ = DeleteObject(HGDIOBJ::from(rgn));
        }
    }
}

fn rgba_to_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut out = rgba.to_vec();
    for px in out.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    out
}

fn blit_layered(hwnd: HWND, x: i32, y: i32, w: u32, h: u32, bgra: &[u8]) {
    if w == 0 || h == 0 || bgra.len() < (w * h * 4) as usize || hwnd.is_invalid() {
        return;
    }
    // SAFETY: the DIB and DC are released before return. `bgra` is tightly packed top-down BGRA.
    unsafe {
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
            return;
        };
        if bits.is_null() {
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            return;
        }
        std::ptr::copy_nonoverlapping(bgra.as_ptr(), bits.cast::<u8>(), (w * h * 4) as usize);
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            let _ = DeleteObject(HGDIOBJ::from(bitmap));
            return;
        }
        let old = SelectObject(dc, HGDIOBJ::from(bitmap));
        let dst = POINT { x, y };
        let src = POINT { x: 0, y: 0 };
        let size = SIZE {
            cx: w as i32,
            cy: h as i32,
        };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let _ = UpdateLayeredWindow(
            hwnd,
            None,
            Some(&dst),
            Some(&size),
            Some(dc),
            Some(&src),
            COLORREF(0),
            Some(&blend),
            ULW_ALPHA,
        );
        SelectObject(dc, old);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(HGDIOBJ::from(bitmap));
    }
}

fn ensure_class() -> Result<(), ()> {
    use std::sync::OnceLock;
    static CLASS: OnceLock<Result<(), u32>> = OnceLock::new();
    let result = CLASS.get_or_init(|| {
        // SAFETY: process-lifetime window class; no background brush (layered paint).
        unsafe {
            let module = GetModuleHandleW(None).map_err(|e| e.code().0 as u32)?;
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: module.into(),
                lpszClassName: CLASS_NAME,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                let err = GetLastError();
                if err == ERROR_CLASS_ALREADY_EXISTS {
                    return Ok(());
                }
                return Err(err.0);
            }
            Ok(())
        }
    });
    result.map_err(|_| ())
}

/// # Safety
/// Called only from this thread's message pump while [`HOST`] points at the live state.
unsafe fn drain_messages() {
    // SAFETY: `msg` is a valid out-param; the queue belongs to this thread.
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // `None` = panic: DefWindowProc outside the catch (never run it eagerly).
    catch_ffi("win_buttons.wnd_proc", None, || {
        Some(wnd_proc_inner(hwnd, msg, wparam, lparam))
    })
    .unwrap_or_else(|| {
        // SAFETY: the system passes a live window of our class and its message params.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    })
}

fn wnd_proc_inner(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: the host thread sets HOST before pumping and clears it after destroy.
    let state = HOST.with(|slot| slot.get());
    if state.is_null() {
        // SAFETY: the system passes a live window of our class and its message params.
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    // SAFETY: the host thread sets HOST to its live state before pumping and clears
    // it only after every window of this class is destroyed.
    let state = unsafe { &mut *state };
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            let mut pt = POINT::default();
            // SAFETY: `pt` is a valid out-param for the cursor position.
            let (x, y) = if unsafe { GetCursorPos(&mut pt) }.is_ok() {
                (pt.x, pt.y)
            } else {
                lparam_xy(lparam)
            };
            hit_test(state, hwnd, x, y)
        }
        WM_SETCURSOR => {
            let cursor = if state.core.relocate {
                state.size_all
            } else {
                state.arrow
            };
            if !cursor.is_invalid() {
                // SAFETY: stock cursor loaded at startup; still valid for the process.
                unsafe {
                    SetCursor(Some(cursor));
                }
                return LRESULT(1);
            }
            // SAFETY: unhandled cursor messages go to the default window procedure.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        WM_LBUTTONDOWN => {
            let (x, y) = lparam_xy(lparam);
            if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
                with_menu(state, |m| m.press_local(x, y));
            } else if let Some(id) = button_at(state, hwnd) {
                if state.context.is_some() {
                    close_context_menu(state, None);
                }
                on_button_down(state, &id, x, y);
            } else if state.context.is_some() {
                close_context_menu(state, None);
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
                return LRESULT(0);
            }
            if let Some(id) = button_at(state, hwnd) {
                open_overlay_context_menu(state, &id);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (x, y) = lparam_xy(lparam);
            if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
                with_menu(state, |m| m.hover_local(Some((x, y))));
            } else if state.drag.is_some() {
                on_drag_move(state);
            } else if let Some(id) = button_at(state, hwnd) {
                on_hover(state, &id, true);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (x, y) = lparam_xy(lparam);
            if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
                with_menu(state, |m| m.release_local(x, y));
            } else {
                on_button_up(state);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            if state.context.as_ref().is_some_and(|m| m.hwnd == hwnd) {
                return LRESULT(0);
            }
            if let Some(id) = button_at(state, hwnd) {
                on_hover(state, &id, false);
            }
            LRESULT(0)
        }
        // SAFETY: every other message is forwarded unchanged to the default procedure.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
