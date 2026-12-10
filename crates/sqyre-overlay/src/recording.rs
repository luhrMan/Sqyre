//! Screen-click selection outline, mouse-owning grab, and recording coords HUD.
//!
//! Driven by [`sqyre_hotkeys::ScreenClickBridge`] and tooltip preview requests:
//! - A fullscreen OS grab ([`sqyre_capture::SelectionGrab`]) that takes the pointer
//!   while Point / Color / SearchArea recording is armed, so games that confine or
//!   relative-capture the mouse cannot block selection. Do **not** use an eframe
//!   fullscreen viewport for this on GNOME/Wayland: Mutter un-redirects those
//!   surfaces and they paint as opaque black.
//! - On GNOME/Wayland, an ARGB (or low-opacity) input cover
//!   ([`sqyre_capture::FrozenSelectionOverlay::open_input_cover`]) owns pointer
//!   events and paints the gold rubber-band without freezing a screenshot.
//! - Native X11 uses the grab + edge windows without a cover.
//! - A small always-on-top egui viewport for live coords / status while recording
//!   (needed when the main window is hidden via `hide_app_during_recording`).
//!   The HUD sits on the opposite vertical edge of the monitor from the cursor so
//!   it stays out of the way while pointing / selecting.
//!
//! Outline / grab HWNDs and X11 windows are updated on the UI thread only. A short
//! poller only `request_repaint`s while recording is armed so the HUD keeps updating
//! when the root viewport is `Visible(false)`. On Wayland the main window is unmapped
//! during recording (GSR-style) so portal captures exclude Sqyre; selection uses the
//! translucent input cover and a deferred HUD viewport.

use egui::Vec2;
use sqyre_capture::{SelectionGrab, SelectionOutline};
use sqyre_hotkeys::ScreenClickBridge;
use sqyre_ports::{event_log, mark_site, DesktopRect};
use sqyre_ui::record::hud;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

#[cfg(target_os = "linux")]
use sqyre_capture::{FrozenFrame, FrozenSelectionOverlay};

const POLL_MS: u64 = 16;

type OutlineCorners = (i32, i32, i32, i32);

/// Owns the selection grab + outline (UI thread) and a repaint poller for recording HUD.
#[derive(Default)]
pub struct RecordingOverlay {
    stop: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
    /// Created lazily on the UI thread; never touched from the wake poller.
    outline: Option<SelectionOutline>,
    outline_failed: bool,
    /// Fullscreen mouse-owning layer while Point / Color / SearchArea is armed.
    grab: Option<SelectionGrab>,
    grab_failed: bool,
    /// Sticky vertical edge (`true` = top). Cleared when recording ends.
    hud_at_top: Option<bool>,
    /// OS window size for the coords HUD. Frozen after first show so we do not
    /// patch `min_inner_size` while `resizable(false)` pins max — GNOME Mutter
    /// treats min > max as `wl_surface` error 4 ("Invalid min/max size").
    hud_window_size: Option<Vec2>,
    /// Cached so HUD placement does not lock the portal frame mutex every paint
    /// (PipeWire copies ~4K frames under that lock).
    monitor_rects: Vec<DesktopRect>,
    logged_outline_ptr: bool,
    last_x11_ptr: Option<(i32, i32)>,
    last_portal_ptr: Option<(i32, i32)>,
    logged_macro_ptr: bool,
    /// Recorded-point squares. OS windows, not egui viewports: Wayland ignores
    /// deferred viewport positions and cascades them down the screen center.
    markers: Option<sqyre_capture::PointMarkerOverlay>,
    markers_failed: bool,
    /// Wayland: translucent input cover over X11/XWayland windows.
    #[cfg(target_os = "linux")]
    snapshot: Option<FrozenSelectionOverlay>,
    #[cfg(target_os = "linux")]
    snapshot_failed: bool,
    /// Optional kept frame after cover close (legacy freeze path / Color sample).
    #[cfg(target_os = "linux")]
    freeze: Option<FrozenFrame>,
}

impl RecordingOverlay {
    pub fn new() -> Self {
        Self::default()
    }

    /// Call every frame while the app is running.
    ///
    /// Updates the desktop outline for recording selection or tooltip preview,
    /// starts the repaint poller while recording is armed, and shows the coords HUD.
    pub fn sync_with_macro_record(
        &mut self,
        ctx: &egui::Context,
        screen_click: &ScreenClickBridge,
        macro_record: Option<&sqyre_hotkeys::MacroRecordBridge>,
        preview_outline: Option<OutlineCorners>,
        main_window_hidden: bool,
    ) {
        let was_recording = screen_click.is_armed() || macro_record.is_some_and(|b| b.is_armed());
        self.sync_selection_grab(screen_click);
        #[cfg(target_os = "linux")]
        {
            if !self.sync_linux_snapshot(screen_click, main_window_hidden) {
                self.sync_linux_pointer(screen_click);
            }
        }
        // Grab/snapshot poll may complete or cancel this frame — re-check before
        // deciding whether to keep the cover / wake poller alive.
        let recording = screen_click.is_armed() || macro_record.is_some_and(|b| b.is_armed());
        if was_recording && !recording {
            mark_site("recording:complete_frame");
            event_log(
                "SQYRE_RECORD",
                &[
                    ("op", "complete"),
                    ("hidden", if main_window_hidden { "yes" } else { "no" }),
                ],
            );
            // Wake poller stops requesting frames once disarmed; without this the
            // main window can stay Visible(false) under the frozen snapshot cover.
            ctx.request_repaint();
        }
        let selection =
            screen_click
                .peek_search_area_selection()
                .map(|(px, py, ax, ay, bx, by)| {
                    if self.monitor_rects.is_empty() {
                        self.monitor_rects = sqyre_ports::preferred_monitor_rects();
                    }
                    let rects = &self.monitor_rects;
                    let (slot, lx, ty, rx, by) =
                        sqyre_persist::absolute_area_to_relative(rects, px, py, ax, ay, bx, by);
                    let (ox, oy) = rects.get(slot as usize - 1).map_or((0, 0), |r| (r.x, r.y));
                    (ox + lx, oy + ty, ox + rx, oy + by)
                });
        let rect = selection.or(preview_outline);

        #[cfg(target_os = "linux")]
        if self.snapshot.is_some() {
            // Skip rubber-band paint once the gesture finished — close_snapshot
            // destroys the cover; a clear blit here only stalls XWayland.
            if recording {
                self.apply_snapshot_rect(selection);
            }
        } else if rect.is_some() || self.outline.is_some() {
            self.apply_outline(rect);
        }
        #[cfg(not(target_os = "linux"))]
        if rect.is_some() || self.outline.is_some() {
            self.apply_outline(rect);
        }

        if let Some(bridge) = macro_record {
            if bridge.is_armed() {
                self.sample_macro_desktop_pointer(bridge);
            }
        }
        if recording {
            self.ensure_wake_poller(ctx.clone(), screen_click.clone(), macro_record.cloned());
            // Android cannot open a second window; `screen_pick` shows the status.
            if !cfg!(target_os = "android") {
                self.show_coords_hud(ctx, screen_click, macro_record, main_window_hidden);
            }
        } else {
            self.hud_at_top = None;
            self.hud_window_size = None;
            self.monitor_rects.clear();
            self.logged_outline_ptr = false;
            self.logged_macro_ptr = false;
            self.last_x11_ptr = None;
            self.last_portal_ptr = None;
            #[cfg(target_os = "linux")]
            {
                self.close_snapshot();
                self.snapshot_failed = false;
            }
            // Park the outline (flushed clear) but keep the X11 Display(s).
            // Dropping here used to leak client slots (Drop deferred XCloseDisplay)
            // and reopen on the next arm — enough cycles hit the X server's
            // max-clients limit and overlay runs cannot open their XTest input.
            if preview_outline.is_none() {
                if let Some(outline) = self.outline.as_mut() {
                    if outline.is_active() {
                        mark_site("outline:clear_on_idle");
                        outline.clear();
                    }
                }
            } else {
                self.apply_outline(preview_outline);
            }
        }
    }

    /// Arm / poll / disarm the fullscreen grab for any screen-click recording mode.
    fn sync_selection_grab(&mut self, screen_click: &ScreenClickBridge) {
        if !screen_click.is_armed() || cfg!(target_os = "android") {
            self.release_selection_grab(screen_click);
            return;
        }

        if skip_x11_pointer_grab() {
            // XGrabPointer on an XWayland InputOnly window stalls GNOME and does
            // not own the Wayland cursor. The frozen snapshot cover owns input
            // when it maps; until then hooks still deliver clicks.
            screen_click.set_grab_owns_input(true);
            #[cfg(target_os = "linux")]
            if self.snapshot.is_none() {
                screen_click.allow_hook_clicks();
            }
            return;
        }

        if self.grab.is_none() && !self.grab_failed {
            mark_site("grab:open");
            match SelectionGrab::open() {
                Ok(mut grab) => match grab.arm() {
                    Ok(()) => {
                        screen_click.set_grab_owns_input(true);
                        self.grab = Some(grab);
                    }
                    Err(e) => {
                        self.grab_failed = true;
                        sqyre_ui::host::log::warn(format_args!("selection grab arm failed: {e}"));
                    }
                },
                Err(e) => {
                    self.grab_failed = true;
                    sqyre_ui::host::log::warn(format_args!("selection grab unavailable: {e}"));
                }
            }
        }

        let rearm_failed = {
            let Some(grab) = self.grab.as_mut() else {
                return;
            };
            if !grab.is_armed() {
                if let Err(e) = grab.arm() {
                    sqyre_ui::host::log::warn(format_args!("selection grab re-arm failed: {e}"));
                    true
                } else {
                    screen_click.set_grab_owns_input(true);
                    false
                }
            } else {
                false
            }
        };
        if rearm_failed {
            self.release_selection_grab(screen_click);
            return;
        }

        let poll = {
            let Some(grab) = self.grab.as_mut() else {
                return;
            };
            grab.poll()
        };
        if poll.moved {
            screen_click.on_mouse_move(poll.x, poll.y);
        }
        for _ in 0..poll.left_clicks {
            screen_click.on_left_click_at(poll.x, poll.y);
        }
        for _ in 0..poll.left_releases {
            screen_click.on_left_release_at(poll.x, poll.y);
        }
        if poll.escape {
            let _ = screen_click.on_escape();
        }

        // Recording completed or cancelled by the poll above.
        if !screen_click.is_armed() {
            self.release_selection_grab(screen_click);
        }
    }

    fn release_selection_grab(&mut self, screen_click: &ScreenClickBridge) {
        if let Some(mut grab) = self.grab.take() {
            mark_site("grab:release");
            grab.disarm();
        }
        screen_click.set_grab_owns_input(false);
        // Allow a later recording session to retry after a transient failure.
        if !screen_click.is_armed() {
            self.grab_failed = false;
        }
    }

    #[cfg(target_os = "linux")]
    fn sync_linux_snapshot(
        &mut self,
        screen_click: &ScreenClickBridge,
        _main_window_hidden: bool,
    ) -> bool {
        if !skip_x11_pointer_grab() {
            self.close_snapshot();
            return false;
        }
        if !screen_click.is_armed() {
            self.close_snapshot();
            return false;
        }
        if self.snapshot.is_none() && !self.snapshot_failed {
            // Open the cover immediately — waiting for hide left a window where
            // the first click reached the app underneath (InputOnly/hooks race).
            mark_site("snapshot:open");
            match FrozenSelectionOverlay::open_input_cover() {
                Ok(overlay) => {
                    self.freeze = None;
                    self.snapshot = Some(overlay);
                    screen_click.set_grab_owns_input(true);
                }
                Err(e) if FrozenSelectionOverlay::capture_retryable(&e) => {
                    return false;
                }
                Err(e) => {
                    self.snapshot_failed = true;
                    sqyre_ui::host::log::warn(format_args!("selection cover unavailable: {e}"));
                    return false;
                }
            }
        }
        screen_click.set_grab_owns_input(true);
        let poll = {
            let Some(snapshot) = self.snapshot.as_mut() else {
                return false;
            };
            snapshot.poll()
        };
        if poll.moved {
            screen_click.on_mouse_move(poll.x, poll.y);
        }
        for _ in 0..poll.left_clicks {
            mark_site("snapshot:click");
            screen_click.on_left_click_at(poll.x, poll.y);
        }
        for _ in 0..poll.left_releases {
            mark_site("snapshot:release");
            screen_click.on_left_release_at(poll.x, poll.y);
        }
        if poll.escape {
            let _ = screen_click.on_escape();
        }
        if self.monitor_rects.is_empty() {
            // Prefer shared layout (portal/X11) so rubber-band clamp matches save-time slots.
            let preferred = sqyre_ports::preferred_monitor_rects();
            if !preferred.is_empty() {
                self.monitor_rects = preferred;
            } else if let Some(snapshot) = self.snapshot.as_ref() {
                self.monitor_rects = snapshot.virtual_rects();
            }
        }
        true
    }

    #[cfg(target_os = "linux")]
    fn close_snapshot(&mut self) {
        if let Some(overlay) = self.snapshot.take() {
            mark_site("snapshot:close");
            if overlay.has_freeze_pixels() {
                self.freeze = Some(overlay.into_frame());
            }
            // else: drop input cover (Drop unmaps + flushes)
        }
    }

    #[cfg(target_os = "linux")]
    fn apply_snapshot_rect(&mut self, rect: Option<OutlineCorners>) {
        let Some(snapshot) = self.snapshot.as_mut() else {
            return;
        };
        match rect {
            Some((lx, ty, rx, by)) => snapshot.set_rect(lx, ty, rx, by),
            None => snapshot.clear_rect(),
        }
    }

    /// Sample Color from a freeze frame when present. `None` → live capture.
    #[cfg(target_os = "linux")]
    pub fn sample_frozen_pixel_hex(&self, x: i32, y: i32) -> Option<String> {
        if let Some(snapshot) = self.snapshot.as_ref() {
            return snapshot.sample_hex(x, y);
        }
        self.freeze.as_ref().and_then(|f| f.sample_hex(x, y))
    }

    /// Sample Color from a freeze frame when present: only Linux freezes the
    /// screen while a point is picked, so elsewhere it is always live capture.
    #[cfg(not(target_os = "linux"))]
    pub fn sample_frozen_pixel_hex(&self, _x: i32, _y: i32) -> Option<String> {
        None
    }

    /// Merge compositor-absolute pointer sources.
    ///
    /// Portal ScreenCast cursor metadata is compositor-absolute for both native
    /// Wayland and XWayland. `XQueryPointer` over a fullscreen XWayland game is a
    /// blocking round-trip that delays the first outline by seconds and makes
    /// every later frame hitch. Only query X11 when portal position is missing.
    #[cfg(target_os = "linux")]
    fn sync_linux_pointer(&mut self, screen_click: &ScreenClickBridge) {
        if !screen_click.is_armed() {
            return;
        }
        let portal_raw = sqyre_ports::portal_cursor_position();
        let wayland = skip_x11_pointer_grab();
        // Create (and pre-map) edge windows on arm — while the user is still in
        // Sqyre — so the first click on an XWayland game only ConfigureWindow.
        if self.outline.is_none() && !self.outline_failed {
            mark_site("outline:open");
            match SelectionOutline::open() {
                Ok(o) => self.outline = Some(o),
                Err(e) => {
                    self.outline_failed = true;
                    sqyre_ui::host::log::warn(format_args!("selection outline unavailable: {e}"));
                }
            }
        }
        if self.monitor_rects.is_empty() {
            if let Some(outline) = self.outline.as_ref() {
                // Xinerama was cached during outline open. Do not call
                // preferred_monitor_rects() here — it locks the PipeWire frame mutex
                // (4K copy) and starves the rubber-band for seconds.
                self.monitor_rects = outline.surface().virtual_rects();
            }
        }
        let portal = portal_raw.map(|(x, y)| clamp_to_desktop(&self.monitor_rects, x, y));
        let x11 = if wayland || portal.is_some() {
            None
        } else if let Some(outline) = self.outline.as_ref() {
            if outline.surface().has_separate_pointer_conn() || self.last_x11_ptr.is_none() {
                outline
                    .surface()
                    .query_pointer()
                    .map(|(x, y, _)| clamp_to_desktop(&self.monitor_rects, x, y))
            } else {
                self.last_x11_ptr
            }
        } else {
            None
        };
        if let Some((x, y)) = linux_pointer_snap(portal, self.last_x11_ptr, x11) {
            screen_click.on_mouse_move(x, y);
        }
        self.last_portal_ptr = portal;
        if let Some(pos) = x11 {
            self.last_x11_ptr = Some(pos);
        }
        let (x, y) = screen_click.last_pos();
        let clamped = clamp_to_desktop(&self.monitor_rects, x, y);
        if clamped != (x, y) {
            screen_click.on_mouse_move(clamped.0, clamped.1);
        }
        if !self.logged_outline_ptr {
            self.logged_outline_ptr = true;
            let ptr = screen_click.last_pos();
            let portal_s = self
                .last_portal_ptr
                .map(|(x, y)| format!("{x},{y}"))
                .unwrap_or_else(|| "none".into());
            let (root, x11n, ptr_conn, input) = match self.outline.as_ref() {
                Some(outline) => (
                    outline
                        .surface()
                        .root_size()
                        .map(|(w, h)| format!("{w}x{h}"))
                        .unwrap_or_else(|| "unknown".into()),
                    outline.surface().virtual_rects().len(),
                    if outline.surface().has_separate_pointer_conn() {
                        "separate"
                    } else {
                        "shared"
                    },
                    if outline.surface().input_passthrough() {
                        "passthrough"
                    } else {
                        "opaque"
                    },
                ),
                None => ("pending".into(), 0, "none", "pending"),
            };
            event_log(
                "SQYRE_OUTLINE",
                &[
                    ("ptr", &format!("{},{}", ptr.0, ptr.1)),
                    ("portal", &portal_s),
                    ("root", &root),
                    ("x11_outputs", &x11n.to_string()),
                    ("desktop_outputs", &self.monitor_rects.len().to_string()),
                    (
                        "grab",
                        if portal.is_some() {
                            "portal"
                        } else if wayland {
                            "portal-wait"
                        } else {
                            "x11"
                        },
                    ),
                    ("ptr_conn", ptr_conn),
                    ("input", input),
                ],
            );
        }
    }

    /// Place (or clear) the recorded-point squares. Empty hides them.
    pub fn sync_point_markers(&mut self, points: &[(i32, i32)]) {
        if points.is_empty() {
            if let Some(markers) = self.markers.as_mut() {
                markers.clear();
            }
            return;
        }
        if self.markers.is_none() && !self.markers_failed {
            match sqyre_capture::PointMarkerOverlay::open() {
                Ok(overlay) => self.markers = Some(overlay),
                Err(e) => {
                    self.markers_failed = true;
                    sqyre_ui::host::log::warn(format_args!(
                        "record point markers unavailable: {e}"
                    ));
                    return;
                }
            }
        }
        if let Some(markers) = self.markers.as_mut() {
            markers.set_points(points);
        }
    }

    /// While a macro recording is armed on Wayland, store a desktop-pixel sample.
    ///
    /// Evdev only reports relative counts, so hook coordinates are not pixels.
    /// X11 and Windows hooks already deliver absolute positions and are left
    /// alone. Portal metadata is compositor-absolute; when it is missing, use
    /// the X11 root pointer. Do not query X11 while portal is live — that
    /// round-trip hitches under a fullscreen XWayland game.
    fn sample_macro_desktop_pointer(&mut self, bridge: &sqyre_hotkeys::MacroRecordBridge) {
        #[cfg(target_os = "linux")]
        {
            // X11 hooks already report root pixels. Sampling here as well would
            // XQueryPointer every frame. Without hooks there is no other source.
            #[cfg(feature = "hooks")]
            if !sqyre_hotkeys::linux_uses_evdev_grab() {
                return;
            }
            let portal = sqyre_ports::portal_cursor_position();
            let x11 = if portal.is_none() {
                sqyre_capture::x11_root_pointer()
            } else {
                None
            };
            let Some((x, y)) = portal.or(x11) else {
                return;
            };
            if !self.logged_macro_ptr {
                self.logged_macro_ptr = true;
                let src = if portal.is_some() { "portal" } else { "x11" };
                event_log(
                    "SQYRE_RECORD",
                    &[("ptr", src), ("pos", &format!("{x},{y}"))],
                );
            }
            bridge.record_desktop_pos(x, y);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = bridge;
    }

    fn apply_outline(&mut self, rect: Option<OutlineCorners>) {
        if rect.is_none() {
            if let Some(outline) = self.outline.as_mut() {
                if outline.is_active() {
                    mark_site("outline:clear");
                    outline.clear();
                }
            }
            return;
        }
        let Some((lx, ty, rx, by)) = rect else {
            return;
        };
        if self.outline.is_none() && !self.outline_failed {
            mark_site("outline:open");
            match SelectionOutline::open() {
                Ok(o) => self.outline = Some(o),
                Err(e) => {
                    self.outline_failed = true;
                    sqyre_ui::host::log::warn(format_args!("selection outline unavailable: {e}"));
                }
            }
        }
        if let Some(outline) = self.outline.as_mut() {
            outline.set_rect(lx, ty, rx, by);
        }
    }

    fn ensure_wake_poller(
        &mut self,
        ctx: egui::Context,
        bridge: ScreenClickBridge,
        macro_record: Option<sqyre_hotkeys::MacroRecordBridge>,
    ) {
        if self.join.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(Arc::clone(&stop));
        self.join = Some(thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                // Wake the UI loop so outline + HUD update while the main window
                // is hidden for recording. Outline Win32/X11 calls stay on the UI
                // thread via `sync_with_macro_record`.
                let macro_armed = macro_record.as_ref().is_some_and(|b| b.is_armed());
                if bridge.is_armed() || macro_armed {
                    ctx.request_repaint();
                }
                thread::sleep(Duration::from_millis(POLL_MS));
            }
        }));
    }

    fn show_coords_hud(
        &mut self,
        ctx: &egui::Context,
        screen_click: &ScreenClickBridge,
        macro_record: Option<&sqyre_hotkeys::MacroRecordBridge>,
        main_window_hidden: bool,
    ) {
        let text = macro_record
            .and_then(|b| b.status_label())
            .or_else(|| screen_click.status_label());
        let Some(text) = text else {
            return;
        };
        let (mx, my) = match macro_record {
            Some(b) if b.is_armed() => b.last_pos(),
            _ => screen_click.last_pos(),
        };
        if self.monitor_rects.is_empty() {
            self.monitor_rects = sqyre_ports::preferred_monitor_rects();
        }
        let monitor = monitor_for_pointer_in(&self.monitor_rects, mx, my);
        let hud_at_top = hud::pick_edge(self.hud_at_top, my, monitor);
        self.hud_at_top = Some(hud_at_top);

        // Pointer / monitor rects are physical pixels; egui viewport position/size
        // are logical points (`physical / pixels_per_point`).
        let ppp = ctx.pixels_per_point().max(0.01);
        let size = match self.hud_window_size {
            Some(size) => size,
            None => {
                let size = hud::first_size(ctx, &text, hud::max_width(monitor.w as f32 / ppp));
                self.hud_window_size = Some(size);
                mark_site("hud:open");
                event_log(
                    "SQYRE_HUD",
                    &[
                        ("op", "open"),
                        ("size", &format!("{}x{}", size.x, size.y)),
                        ("ppp", &format!("{ppp:.3}")),
                    ],
                );
                size
            }
        };
        // When the main window stays visible on Wayland, paint the HUD in-window
        // (GNOME embeds deferred viewports in the root and ignores `with_position`).
        // After GSR-style hide (`Visible(false)`), use a separate deferred viewport.
        if skip_x11_pointer_grab() && !main_window_hidden {
            hud::paint_in_window(ctx, &text, hud_at_top);
            return;
        }
        let pos = hud::position(monitor, hud_at_top, size, ppp);
        hud::show_viewport(ctx, text, hud_at_top, pos, size);
    }
}

impl Drop for RecordingOverlay {
    fn drop(&mut self) {
        mark_site("recording_overlay:drop:start");
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(join) = self.join.take() {
            if sqyre_ports::process_exiting() {
                std::mem::forget(join);
            } else {
                let _ = join.join();
            }
        }
        mark_site("recording_overlay:drop:after_wake");
        if let Some(mut grab) = self.grab.take() {
            grab.disarm();
        }
        // Do not outline.clear() here — that XFlushs under the game. Drop destroys
        // windows without flush and closes Displays on helper threads.
        self.outline = None;
        mark_site("recording_overlay:drop:after_outline");
        #[cfg(target_os = "linux")]
        self.close_snapshot();
        #[cfg(target_os = "linux")]
        drop(self.freeze.take());
        mark_site("recording_overlay:drop:done");
    }
}

fn skip_x11_pointer_grab() -> bool {
    #[cfg(target_os = "linux")]
    {
        sqyre_capture::linux::LinuxSessionInfo::detect().has_wayland
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Absolute compositor snap for this frame.
///
/// Portal wins whenever it exists (XWayland games included). XQueryPointer is
/// only a fallback for when ScreenCast cursor metadata is missing.
#[cfg(target_os = "linux")]
fn linux_pointer_snap(
    portal: Option<(i32, i32)>,
    last_x11: Option<(i32, i32)>,
    x11: Option<(i32, i32)>,
) -> Option<(i32, i32)> {
    if portal.is_some() {
        return portal;
    }
    if let Some(pos) = x11 {
        if last_x11 != Some(pos) {
            return Some(pos);
        }
    }
    None
}

/// Clamp to the bounding box of the known outputs so a stuck edge drag cannot
/// walk `last_pos` to ±∞.
#[cfg(target_os = "linux")]
fn clamp_to_desktop(rects: &[DesktopRect], x: i32, y: i32) -> (i32, i32) {
    let Some(first) = rects.first() else {
        return (x.max(0), y.max(0));
    };
    let mut min_x = first.x;
    let mut min_y = first.y;
    let mut max_x = first.x.saturating_add(first.w.saturating_sub(1));
    let mut max_y = first.y.saturating_add(first.h.saturating_sub(1));
    for r in rects.iter().skip(1) {
        min_x = min_x.min(r.x);
        min_y = min_y.min(r.y);
        max_x = max_x.max(r.x.saturating_add(r.w.saturating_sub(1)));
        max_y = max_y.max(r.y.saturating_add(r.h.saturating_sub(1)));
    }
    (x.clamp(min_x, max_x), y.clamp(min_y, max_y))
}

fn monitor_for_pointer_in(rects: &[DesktopRect], x: i32, y: i32) -> DesktopRect {
    DesktopRect::containing(rects, x, y).unwrap_or(DesktopRect {
        x: 0,
        y: 0,
        w: sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_W as i32,
        h: sqyre_persist::DEFAULT_OVERLAY_FALLBACK_SCREEN_H as i32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn monitor_for_pointer_in_picks_containing_display() {
        let rects = [
            DesktopRect {
                x: 0,
                y: 0,
                w: 2560,
                h: 1440,
            },
            DesktopRect {
                x: 2560,
                y: 0,
                w: 1920,
                h: 1080,
            },
        ];
        assert_eq!(monitor_for_pointer_in(&rects, 100, 100).w, 2560);
        assert_eq!(monitor_for_pointer_in(&rects, 3000, 10).w, 1920);
        assert_eq!(monitor_for_pointer_in(&[], 0, 0).w, 1920);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn clamp_to_desktop_rejects_negatives_and_past_edge() {
        let rects = [
            DesktopRect {
                x: 0,
                y: 146,
                w: 1920,
                h: 1080,
            },
            DesktopRect {
                x: 1920,
                y: 0,
                w: 2560,
                h: 1440,
            },
        ];
        assert_eq!(clamp_to_desktop(&rects, -400, -20), (0, 0));
        assert_eq!(clamp_to_desktop(&rects, 9000, 50), (4479, 50));
        assert_eq!(clamp_to_desktop(&rects, 3327, 967), (3327, 967));
        assert_eq!(clamp_to_desktop(&[], -3, 10), (0, 10));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn linux_pointer_snap_prefers_portal_over_x11() {
        assert_eq!(
            linux_pointer_snap(None, None, Some((10, 20))),
            Some((10, 20))
        );
        assert_eq!(
            linux_pointer_snap(None, Some((10, 20)), Some((10, 20))),
            None
        );
        assert_eq!(
            linux_pointer_snap(Some((30, 40)), Some((10, 20)), Some((10, 20))),
            Some((30, 40))
        );
        assert_eq!(
            linux_pointer_snap(Some((30, 40)), Some((10, 20)), Some((11, 20))),
            Some((30, 40))
        );
    }
}
