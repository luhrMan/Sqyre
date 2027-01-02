//! Screen-click selection outline and the mouse-owning grab.
//!
//! Driven by the bridges' [`ScreenClick`] / [`Recording`] values and
//! preview rects from the app (recording selection, tooltip preview,
//! a pinned log find):
//! - a fullscreen OS grab (the adapters' `SelectionGrab`) owns the
//!   pointer while a pick is armed, so games cannot block selection;
//! - on Wayland sessions the translucent input cover owns pointer
//!   events instead (the X11 grab path stalls GNOME);
//! - recorded-point markers and the rubber-band outline are windows
//!   from the adapters marks pool, never egui viewports.
//!
//! Copied policy from `sqyre-overlay`'s `recording.rs` at `f40e66e1`,
//! reshaped onto the bridges values and the ports cursor. The grab
//! and cover windows stay the kept capture crate's behind the
//! adapters seam (Decision 5); the platform-specific parts here are
//! only *when* each owns input and how samples feed the bridges.

#[cfg(target_os = "linux")]
use crate::kept_marks::CoverOpenError;
use crate::kept_marks::GrabSample;
use crate::marks::{MarkSurface as _, PointMarkerOverlay, PoolSurface, SelectionOutline};
use sqyre_bridges::{Recording, ScreenClick};
use sqyre_domain::{LogType, Rgb};
use sqyre_ports::diag::{event_log, mark_site, note};
use sqyre_ports::outline_geometry::{MarkFill, MARKER_CAP};
#[cfg(target_os = "linux")]
use sqyre_ports::CursorSource;
use sqyre_ports::{CaptureError, CaptureSession, DesktopRect, MonitorLayout};
use sqyre_theme::Blink;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(target_os = "linux")]
use crate::kept_marks::InputCover;

const POLL_MS: u64 = 16;
/// Desktop-cursor sample floor on Linux (the portal sample is cheap
/// and unthrottled; the desktop fallback queries the compositor).
#[cfg(target_os = "linux")]
const DESKTOP_SAMPLE_MS: u64 = 50;
/// One frame of recording inputs from the app.
pub struct RecordingSync<'a> {
    /// The screen-click pick, when one is open.
    pub screen_click: &'a ScreenClick,
    /// Macro recording, when armed.
    pub recording: Option<&'a Recording>,
    /// The places that the window names or edits (desktop pixels).
    pub preview: &'a [DesktopRect],
    /// Since when the marker in the window's picture of a place has
    /// blinked, when one was drawn: the previews blink with it.
    pub pictured_since: Option<Instant>,
    /// A pinned log find to outline (desktop pixels).
    pub pinned_find: Option<DesktopRect>,
    /// Recorded points to mark (desktop pixels).
    pub recorded_points: &'a [(i32, i32)],
    /// Rectangles to fill, see-through (desktop pixels).
    pub filled: &'a [DesktopRect],
    /// What the marks are drawn in.
    pub color: Rgb,
}

/// The blinking of the marks on the desktop.
struct MarkBlink {
    clock: Instant,
    outline: Blink<Vec<DesktopRect>>,
    /// By how many points there are and the last one.
    points: Blink<(usize, (i32, i32))>,
}

/// Which marks show now, and how long until that changes; `None` when
/// nothing blinks.
#[derive(Debug, PartialEq, Eq)]
struct Lit {
    outline: bool,
    points: bool,
    left: Option<Duration>,
}

impl MarkBlink {
    fn new() -> Self {
        Self {
            clock: Instant::now(),
            outline: Blink::default(),
            points: Blink::default(),
        }
    }

    /// At `now` on the clock, with `outlined` and `points` marked. The
    /// outline blinks with what has blinked `since` then, when given.
    fn at(
        &mut self,
        now: Duration,
        outlined: &[DesktopRect],
        since: Option<Duration>,
        points: &[(i32, i32)],
    ) -> Lit {
        let outlined = Some(outlined).filter(|rects| !rects.is_empty());
        if let (Some(rects), Some(since)) = (outlined, since) {
            self.outline.join(rects.to_vec(), since);
        }
        let outline = outlined.map(|rects| self.outline.at(now, rects.to_vec()));
        if outline.is_none() {
            self.outline = Blink::default();
        }
        let last = points.last().map(|last| (points.len(), *last));
        let points = last.map(|last| self.points.at(now, last));
        if points.is_none() {
            self.points = Blink::default();
        }
        Lit {
            outline: outline.is_none_or(|(lit, _)| lit),
            points: points.is_none_or(|(lit, _)| lit),
            left: outline
                .into_iter()
                .chain(points)
                .map(|(_, left)| left)
                .min(),
        }
    }
}

/// The mouse-owning grab, as the policy drives it.
trait GrabLike: Send {
    fn arm(&mut self) -> Result<(), CaptureError>;
    fn disarm(&mut self);
    fn is_armed(&mut self) -> bool;
    fn poll(&mut self) -> GrabSample;
}

/// Opens one grab (production: the adapters' `SelectionGrab`).
type GrabFactory = Arc<dyn Fn() -> Result<Box<dyn GrabLike>, CaptureError> + Send + Sync>;

/// Opens one marks pool surface (production: the adapters' pool).
type PoolFactory =
    Arc<dyn Fn(usize, MarkFill, Rgb) -> Result<PoolSurface, CaptureError> + Send + Sync>;

/// The refusal a factory gives when there is no desktop host to open on.
fn no_host(op: &'static str) -> CaptureError {
    CaptureError::Backend {
        op,
        source: Arc::new(std::fmt::Error),
    }
}

struct ProdGrab(crate::kept_marks::SelectionGrab);

impl GrabLike for ProdGrab {
    fn arm(&mut self) -> Result<(), CaptureError> {
        self.0.arm()
    }
    fn disarm(&mut self) {
        self.0.disarm();
    }
    fn is_armed(&mut self) -> bool {
        self.0.is_armed()
    }
    fn poll(&mut self) -> GrabSample {
        self.0.poll()
    }
}

/// The Wayland input cover, as the policy drives it.
#[cfg(target_os = "linux")]
trait CoverLike: Send {
    fn set_rect(&mut self, left: i32, top: i32, right: i32, bottom: i32);
    fn clear_rect(&mut self);
    fn poll(&mut self) -> GrabSample;
    fn virtual_rects(&self) -> Vec<DesktopRect>;
}

#[cfg(target_os = "linux")]
struct ProdCover(InputCover);

#[cfg(target_os = "linux")]
impl CoverLike for ProdCover {
    fn set_rect(&mut self, left: i32, top: i32, right: i32, bottom: i32) {
        self.0.set_rect(left, top, right, bottom);
    }
    fn clear_rect(&mut self) {
        self.0.clear_rect();
    }
    fn poll(&mut self) -> GrabSample {
        self.0.poll()
    }
    fn virtual_rects(&self) -> Vec<DesktopRect> {
        self.0.virtual_rects()
    }
}

#[cfg(target_os = "linux")]
type CoverFactory = Arc<dyn Fn(Rgb) -> Result<Box<dyn CoverLike>, CoverOpenError> + Send + Sync>;

/// Owns the selection grab/cover, outline, markers and wake poller.
/// `sync` runs on the app's frame thread; pools open lazily there.
pub struct RecordingOverlay {
    /// Only the Linux hosts sample the session cursor and clamp it to the
    /// monitors; the Win32 host gets absolute positions from its grab and hooks.
    #[cfg(target_os = "linux")]
    session: Arc<dyn CaptureSession>,
    /// Keeps that cursor coming while anything records.
    #[cfg(target_os = "linux")]
    held_screen: Option<sqyre_ports::HeldSpan>,
    #[cfg(target_os = "linux")]
    monitors: Arc<dyn MonitorLayout>,
    wake: Arc<dyn Fn() + Send + Sync>,
    grab_factory: GrabFactory,
    pool_factory: PoolFactory,
    #[cfg(target_os = "linux")]
    cover_factory: CoverFactory,
    /// Wayland session: the input cover owns selection instead of the
    /// X11 grab (which stalls GNOME).
    #[cfg(target_os = "linux")]
    wayland_cover: bool,
    stop: Option<Arc<AtomicBool>>,
    join: Option<JoinHandle<()>>,
    outline: Option<SelectionOutline<PoolSurface>>,
    outline_failed: bool,
    grab: Option<Box<dyn GrabLike>>,
    grab_failed: bool,
    /// Cached monitor rects (the layout mutex is not read per frame).
    #[cfg(target_os = "linux")]
    monitor_rects: Vec<DesktopRect>,
    markers: Option<PointMarkerOverlay<PoolSurface>>,
    markers_failed: bool,
    fills: Option<PoolSurface>,
    fills_failed: bool,
    #[cfg(target_os = "linux")]
    cover: Option<Box<dyn CoverLike>>,
    #[cfg(target_os = "linux")]
    cover_failed: bool,
    #[cfg(target_os = "linux")]
    last_desktop_sample: Option<Instant>,
    logged_macro_ptr: bool,
    blink: MarkBlink,
    /// What the open marks are drawn in.
    color: Rgb,
}

impl RecordingOverlay {
    /// Production host: adapters grab/cover/pools, ports cursor.
    pub fn new(
        session: Arc<dyn CaptureSession>,
        monitors: Arc<dyn MonitorLayout>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::assemble(
            session,
            monitors,
            wake,
            Arc::new(|| {
                crate::kept_marks::SelectionGrab::open()
                    .map(|g| Box::new(ProdGrab(g)) as Box<dyn GrabLike>)
            }),
            #[cfg(target_os = "linux")]
            Arc::new(|color| {
                InputCover::open_input_cover(color)
                    .map(|c| Box::new(ProdCover(c)) as Box<dyn CoverLike>)
            }),
            Arc::new(PoolSurface::open),
            #[cfg(target_os = "linux")]
            crate::host::is_wayland(),
        )
    }

    /// No desktop host (a headless test): the grab, cover and marks
    /// factories refuse to open, so `sync` keeps its policy — arming,
    /// bridge feeds — but no window opens anywhere.
    /// The failures land on the same `*_failed` paths a desktop that
    /// refuses its surfaces takes.
    pub fn unhosted(
        session: Arc<dyn CaptureSession>,
        monitors: Arc<dyn MonitorLayout>,
        wake: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self::assemble(
            session,
            monitors,
            wake,
            Arc::new(|| Err(no_host("open the grab"))),
            #[cfg(target_os = "linux")]
            Arc::new(|_| {
                Err(crate::kept_marks::CoverOpenError::Failed(no_host(
                    "open the input cover",
                )))
            }),
            Arc::new(|_, _, _| Err(no_host("open the marks"))),
            #[cfg(target_os = "linux")]
            false,
        )
    }

    fn assemble(
        _session: Arc<dyn CaptureSession>,
        _monitors: Arc<dyn MonitorLayout>,
        wake: Arc<dyn Fn() + Send + Sync>,
        grab_factory: GrabFactory,
        #[cfg(target_os = "linux")] cover_factory: CoverFactory,
        pool_factory: PoolFactory,
        #[cfg(target_os = "linux")] wayland_cover: bool,
    ) -> Self {
        Self {
            #[cfg(target_os = "linux")]
            session: _session,
            #[cfg(target_os = "linux")]
            held_screen: None,
            #[cfg(target_os = "linux")]
            monitors: _monitors,
            wake,
            grab_factory,
            pool_factory,
            #[cfg(target_os = "linux")]
            cover_factory,
            #[cfg(target_os = "linux")]
            wayland_cover,
            stop: None,
            join: None,
            outline: None,
            outline_failed: false,
            grab: None,
            grab_failed: false,
            #[cfg(target_os = "linux")]
            monitor_rects: Vec::new(),
            markers: None,
            markers_failed: false,
            fills: None,
            fills_failed: false,
            #[cfg(target_os = "linux")]
            cover: None,
            #[cfg(target_os = "linux")]
            cover_failed: false,
            #[cfg(target_os = "linux")]
            last_desktop_sample: None,
            logged_macro_ptr: false,
            blink: MarkBlink::new(),
            color: Rgb::new(0, 0, 0),
        }
    }

    /// Call every frame while the app runs: arm/poll the grab or cover,
    /// paint the rubber-band (selection, preview, or pinned find),
    /// mark recorded points, fill picked cells, sample the macro pointer, and keep the
    /// wake poller nudging while anything records. Returns how long until
    /// a blinking mark changes, when there is one: call again by then.
    pub fn sync(&mut self, input: RecordingSync<'_>) -> Option<Duration> {
        self.recolor(input.color);
        let screen_click = input.screen_click;
        let was_recording =
            screen_click.is_armed() || input.recording.is_some_and(|r| r.is_armed());
        #[cfg(target_os = "linux")]
        crate::host_common::hold_screen(&mut self.held_screen, &*self.session, was_recording);
        self.sync_grab_or_cover(screen_click);
        // The grab/cover poll may complete or cancel this frame —
        // re-check before deciding what stays up.
        let recording = screen_click.is_armed() || input.recording.is_some_and(|r| r.is_armed());
        if was_recording && !recording {
            mark_site("recording:complete_frame");
            event_log(LogType::DesktopMarks, "SQYRE_RECORD", &[("op", "complete")]);
            // Wake poller stops once disarmed; without this the main
            // window can stay hidden under the frozen snapshot cover.
            (self.wake)();
        }
        let selection = screen_click.draft().and_then(|d| d.area());
        // The block under a drag stays lit; what only says where a place is
        // blinks.
        let marked = if input.preview.is_empty() {
            input.pinned_find.as_slice()
        } else {
            input.preview
        };
        let blinking = if selection.is_none() { marked } else { &[] };
        let now = self.blink.clock.elapsed();
        let clock = self.blink.clock;
        let pictured = input.pictured_since.filter(|_| !input.preview.is_empty());
        let since = pictured.map(|since| since.saturating_duration_since(clock));
        let lit = self.blink.at(now, blinking, since, input.recorded_points);
        let rects = selection.as_ref().map_or(marked, std::slice::from_ref);

        #[cfg(target_os = "linux")]
        if self.cover.is_some() {
            // Skip rubber-band paint once the gesture finished — closing
            // the cover destroys it; a clear blit here only stalls.
            if recording {
                // The cover has one: a pick previews no more than its area.
                let rect = rects.first().copied();
                self.apply_cover_rect(rect.filter(|_| lit.outline));
            }
        } else {
            self.apply_outline(rects, lit.outline);
        }
        #[cfg(not(target_os = "linux"))]
        self.apply_outline(rects, lit.outline);

        if let Some(recording) = input.recording {
            if recording.is_armed() {
                self.sample_macro_pointer(recording);
            }
        }
        let points = if lit.points {
            input.recorded_points
        } else {
            &[]
        };
        self.sync_point_markers(points);
        self.sync_fills(input.filled);

        if recording {
            self.ensure_wake_poller(screen_click.clone(), input.recording.cloned());
        } else {
            self.logged_macro_ptr = false;
            #[cfg(target_os = "linux")]
            {
                self.held_screen = None;
                self.monitor_rects.clear();
                self.close_cover();
                self.cover_failed = false;
                self.last_desktop_sample = None;
            }
            if rects.is_empty() {
                if let Some(outline) = self.outline.as_mut() {
                    if outline.is_active() {
                        mark_site("outline:clear_on_idle");
                        outline.clear();
                    }
                }
            }
        }
        lit.left
    }

    /// Marks are opened in their colour: a new one closes them, and they
    /// open again when next shown. The cover keeps its own until the pick
    /// is over.
    fn recolor(&mut self, color: Rgb) {
        if self.color != color {
            self.color = color;
            self.outline = None;
            self.markers = None;
            self.fills = None;
        }
    }

    /// Dispatch: Wayland cover owns selection where the X11 grab would
    /// stall; elsewhere the grab owns it and the pointer is sampled.
    fn sync_grab_or_cover(&mut self, screen_click: &ScreenClick) {
        #[cfg(target_os = "linux")]
        if self.wayland_cover {
            if !self.sync_cover(screen_click) {
                self.sync_linux_pointer(screen_click);
            }
            return;
        }
        self.sync_grab(screen_click);
        #[cfg(target_os = "linux")]
        self.sync_linux_pointer(screen_click);
    }

    /// Arm / poll / disarm the fullscreen grab for an armed pick.
    fn sync_grab(&mut self, screen_click: &ScreenClick) {
        if self.grab.is_none() && !self.grab_failed && screen_click.is_armed() {
            mark_site("grab:open");
            match (self.grab_factory)() {
                Ok(mut grab) => match grab.arm() {
                    Ok(()) => {
                        screen_click.set_grab_owns_input(true);
                        self.grab = Some(grab);
                    }
                    Err(e) => {
                        self.grab_failed = true;
                        note(
                            LogType::DesktopMarks.failed(),
                            &format!("overlay-recording: grab arm failed: {e}"),
                        );
                    }
                },
                Err(e) => {
                    self.grab_failed = true;
                    note(
                        LogType::DesktopMarks.failed(),
                        &format!("overlay-recording: grab unavailable: {e}"),
                    );
                }
            }
        }
        if !screen_click.is_armed() {
            self.release_grab(screen_click);
            return;
        }
        let Some(grab) = self.grab.as_mut() else {
            return;
        };
        if !grab.is_armed() {
            if let Err(e) = grab.arm() {
                note(
                    LogType::DesktopMarks.failed(),
                    &format!("overlay-recording: grab re-arm failed: {e}"),
                );
                self.release_grab(screen_click);
                return;
            }
            screen_click.set_grab_owns_input(true);
        }
        let poll = grab.poll();
        feed_bridge(screen_click, poll, false);
        if !screen_click.is_armed() {
            self.release_grab(screen_click);
        }
    }

    fn release_grab(&mut self, screen_click: &ScreenClick) {
        if let Some(mut grab) = self.grab.take() {
            mark_site("grab:release");
            grab.disarm();
        }
        screen_click.set_grab_owns_input(false);
        // Allow a later session to retry after a transient failure.
        if !screen_click.is_armed() {
            self.grab_failed = false;
        }
    }

    /// Wayland cover path. Returns whether the cover owns this frame.
    #[cfg(target_os = "linux")]
    fn sync_cover(&mut self, screen_click: &ScreenClick) -> bool {
        if !screen_click.is_armed() {
            self.close_cover();
            return false;
        }
        if self.cover.is_none() && !self.cover_failed {
            // Open immediately — waiting left a window where the first
            // click reached the app underneath (hooks race). Until it
            // maps, hooks still deliver: own input but allow them.
            screen_click.set_grab_owns_input(true);
            screen_click.allow_hook_clicks();
            mark_site("snapshot:open");
            match (self.cover_factory)(self.color) {
                Ok(cover) => {
                    self.cover = Some(cover);
                }
                Err(CoverOpenError::Retryable) => return false,
                Err(CoverOpenError::Failed(e)) => {
                    self.cover_failed = true;
                    note(
                        LogType::DesktopMarks.failed(),
                        &format!("overlay-recording: cover unavailable: {e}"),
                    );
                    return false;
                }
            }
        }
        screen_click.set_grab_owns_input(true);
        let Some(cover) = self.cover.as_mut() else {
            return false;
        };
        let poll = cover.poll();
        feed_bridge(screen_click, poll, true);
        if self.monitor_rects.is_empty() {
            let rects = self
                .monitors
                .monitors()
                .into_iter()
                .map(|m| m.rect)
                .collect::<Vec<_>>();
            self.monitor_rects = if rects.is_empty() {
                cover.virtual_rects()
            } else {
                rects
            };
        }
        true
    }

    #[cfg(target_os = "linux")]
    fn close_cover(&mut self) {
        if let Some(cover) = self.cover.take() {
            mark_site("snapshot:close");
            // Drop unmaps and flushes.
            drop(cover);
        }
    }

    #[cfg(target_os = "linux")]
    fn apply_cover_rect(&mut self, rect: Option<DesktopRect>) {
        let Some(cover) = self.cover.as_mut() else {
            return;
        };
        match rect {
            Some(r) => cover.set_rect(r.x, r.y, r.right(), r.bottom()),
            None => cover.clear_rect(),
        }
    }

    /// Linux pointer merge: portal cursor first (compositor-absolute,
    /// cheap), desktop cursor throttled underneath. X11 hooks already
    /// deliver absolute positions through the grab; this keeps the
    /// draft pointed at the real cursor between grab samples.
    #[cfg(target_os = "linux")]
    fn sync_linux_pointer(&mut self, screen_click: &ScreenClick) {
        if !screen_click.is_armed() {
            return;
        }
        if self.outline.is_none() && !self.outline_failed {
            self.ensure_outline();
        }
        if self.monitor_rects.is_empty() {
            self.monitor_rects = self
                .monitors
                .monitors()
                .into_iter()
                .map(|m| m.rect)
                .collect();
        }
        let portal = self.session.cursor(CursorSource::Session);
        let pos = match portal {
            Some(p) => Some(p),
            None => {
                let due = self
                    .last_desktop_sample
                    .is_none_or(|t| t.elapsed() >= Duration::from_millis(DESKTOP_SAMPLE_MS));
                if due {
                    self.last_desktop_sample = Some(Instant::now());
                    self.session.cursor(CursorSource::Desktop)
                } else {
                    None
                }
            }
        };
        if let Some((x, y)) = pos {
            let clamped = clamp_to_desktop(&self.monitor_rects, x, y);
            if screen_click.pointer() != clamped {
                screen_click.pointer_at(clamped.0, clamped.1);
            }
        }
    }

    /// While macro recording is armed, store the portal/desktop cursor
    /// sample (evdev hooks report only relative motion). The portal
    /// sample is cached metadata; the bridge dedups identical spots.
    fn sample_macro_pointer(&mut self, recording: &Recording) {
        #[cfg(target_os = "linux")]
        {
            let portal = self.session.cursor(CursorSource::Session);
            let Some((x, y)) = portal else {
                return;
            };
            if !self.logged_macro_ptr {
                self.logged_macro_ptr = true;
                event_log(
                    LogType::DesktopMarks,
                    "SQYRE_RECORD",
                    &[("ptr", "portal"), ("pos", &format!("{x},{y}"))],
                );
            }
            recording.pointer_at(x, y);
        }
        #[cfg(not(target_os = "linux"))]
        let _ = recording;
    }

    fn ensure_outline(&mut self) {
        open_once(
            &mut self.outline,
            &mut self.outline_failed,
            "outline",
            || {
                mark_site("outline:open");
                (self.pool_factory)(4, MarkFill::Solid, self.color).map(SelectionOutline::over)
            },
        );
    }

    fn apply_outline(&mut self, rects: &[DesktopRect], lit: bool) {
        if rects.is_empty() {
            if let Some(outline) = self.outline.as_mut() {
                if outline.is_active() {
                    mark_site("outline:clear");
                    outline.clear();
                }
            }
            return;
        }
        self.ensure_outline();
        if let Some(outline) = self.outline.as_mut() {
            outline.set_rects(rects);
            outline.light(lit);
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
        let open =
            || (self.pool_factory)(0, MarkFill::Solid, self.color).map(PointMarkerOverlay::over);
        open_once(
            &mut self.markers,
            &mut self.markers_failed,
            "point markers",
            open,
        );
        if let Some(markers) = self.markers.as_mut() {
            markers.set_points(points);
        }
    }

    /// Fill `rects`, up to the marker limit. Empty hides them.
    fn sync_fills(&mut self, rects: &[DesktopRect]) {
        if !rects.is_empty() {
            let open = || (self.pool_factory)(0, MarkFill::Wash, self.color);
            open_once(&mut self.fills, &mut self.fills_failed, "fills", open);
        }
        if let Some(fills) = self.fills.as_mut() {
            fills.set_rects(&rects[..rects.len().min(MARKER_CAP)]);
        }
    }

    fn ensure_wake_poller(&mut self, screen_click: ScreenClick, recording: Option<Recording>) {
        if self.join.is_some() {
            return;
        }
        let stop = Arc::new(AtomicBool::new(false));
        self.stop = Some(Arc::clone(&stop));
        let wake = Arc::clone(&self.wake);
        self.join = thread::Builder::new()
            .name("sqyre-overlay-record-wake".into())
            .spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    // Wake the app loop so the outline updates while the
                    // main window is hidden for recording. Outline/grab
                    // calls stay on the frame thread via `sync`.
                    let macro_armed = recording.as_ref().is_some_and(|b| b.is_armed());
                    if screen_click.is_armed() || macro_armed {
                        wake();
                    }
                    thread::sleep(Duration::from_millis(POLL_MS));
                }
            })
            .ok();
    }
}

impl Drop for RecordingOverlay {
    fn drop(&mut self) {
        mark_site("recording_overlay:drop:start");
        if let Some(stop) = self.stop.take() {
            stop.store(true, Ordering::Relaxed);
        }
        if let Some(join) = self.join.take() {
            if sqyre_ports::diag::process_exiting() {
                // Window teardown under a busy game can stall; abandon
                // the join on process exit (today's behaviour).
                std::mem::forget(join);
            } else {
                let _ = join.join();
            }
        }
        mark_site("recording_overlay:drop:after_wake");
        if let Some(mut grab) = self.grab.take() {
            grab.disarm();
        }
        // Do not outline.clear() here — that flushes under the game.
        // Drop destroys windows without flush.
        self.outline = None;
        mark_site("recording_overlay:drop:after_outline");
        #[cfg(target_os = "linux")]
        self.close_cover();
        mark_site("recording_overlay:drop:done");
    }
}

/// Open `slot` when it is first needed. One that cannot open is noted as
/// `what` and not tried again.
fn open_once<T>(
    slot: &mut Option<T>,
    failed: &mut bool,
    what: &str,
    open: impl FnOnce() -> Result<T, CaptureError>,
) {
    if slot.is_some() || *failed {
        return;
    }
    match open() {
        Ok(opened) => *slot = Some(opened),
        Err(e) => {
            *failed = true;
            note(
                LogType::DesktopMarks.failed(),
                &format!("overlay-recording: {what} unavailable: {e}"),
            );
        }
    }
}

/// Feed one grab/cover poll into the bridge (motion, clicks, releases,
/// Esc), in that order.
fn feed_bridge(screen_click: &ScreenClick, poll: GrabSample, from_cover: bool) {
    if poll.moved {
        screen_click.pointer_at(poll.x, poll.y);
    }
    for _ in 0..poll.left_clicks {
        if from_cover {
            mark_site("snapshot:click");
        }
        screen_click.left_press_at(poll.x, poll.y);
    }
    for _ in 0..poll.left_releases {
        if from_cover {
            mark_site("snapshot:release");
        }
        screen_click.left_release_at(poll.x, poll.y);
    }
    if poll.escape {
        let _ = screen_click.on_escape();
    }
}

/// Clamp to the bounding box of the known outputs so a stuck edge drag
/// cannot walk the pointer to ±∞.
#[cfg(any(target_os = "linux", test))]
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

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;
    use sqyre_bridges::{ClickTarget, Picked};
    use sqyre_ports::test_support::{FixedMonitors, IdleSession};
    use std::collections::VecDeque;

    /// Scripted grab: polls pop from a queue; arm/disarm/poll counted.
    struct FakeGrab {
        polls: Arc<Mutex<VecDeque<GrabSample>>>,
        armed: bool,
    }

    impl GrabLike for FakeGrab {
        fn arm(&mut self) -> Result<(), CaptureError> {
            self.armed = true;
            Ok(())
        }
        fn disarm(&mut self) {
            self.armed = false;
        }
        fn is_armed(&mut self) -> bool {
            self.armed
        }
        fn poll(&mut self) -> GrabSample {
            self.polls.lock().pop_front().unwrap_or_default()
        }
    }

    fn overlay_with(factory: GrabFactory) -> RecordingOverlay {
        let mut overlay = RecordingOverlay::new(
            Arc::new(IdleSession { warning: None }),
            Arc::new(FixedMonitors::new(vec![DesktopRect {
                x: 0,
                y: 0,
                w: 1920,
                h: 1080,
            }])),
            Arc::new(|| {}),
        );
        overlay.grab_factory = factory;
        #[cfg(target_os = "linux")]
        {
            overlay.wayland_cover = false;
        }
        overlay
    }

    /// The marks open in the theme's colour, and again in a new one
    /// (desktop-marks.md).
    #[test]
    fn marks_open_in_the_colour_they_are_given() {
        let opened = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::clone(&opened);
        let mut overlay = overlay_with(Arc::new(|| Err(no_host("open the grab"))));
        overlay.pool_factory = Arc::new(move |_, _, color| {
            asked.lock().push(color);
            Err(no_host("open the marks"))
        });
        let screen_click = ScreenClick::default();
        let [red, blue] = [Rgb::new(255, 0, 0), Rgb::new(0, 0, 255)];
        let place = [DesktopRect::new(10, 10, 50, 50)];
        for color in [red, blue] {
            overlay.outline_failed = false;
            overlay.sync(RecordingSync {
                preview: &place,
                color,
                ..sync_input(&screen_click, None)
            });
        }
        assert_eq!(*opened.lock(), [red, blue]);
    }

    fn sync_input<'a>(
        screen_click: &'a ScreenClick,
        recording: Option<&'a Recording>,
    ) -> RecordingSync<'a> {
        RecordingSync {
            screen_click,
            recording,
            preview: &[],
            pictured_since: None,
            pinned_find: None,
            recorded_points: &[],
            filled: &[],
            color: Rgb::new(255, 200, 0),
        }
    }

    #[test]
    fn the_grab_feeds_the_bridge_and_disarms_when_the_pick_finishes() {
        let polls = Arc::new(Mutex::new(VecDeque::from(vec![GrabSample {
            x: 50,
            y: 60,
            moved: true,
            left_clicks: 1,
            left_releases: 0,
            escape: false,
        }])));
        let polls_t = Arc::clone(&polls);
        let mut overlay = overlay_with(Arc::new(move || {
            Ok(Box::new(FakeGrab {
                polls: Arc::clone(&polls_t),
                armed: false,
            }) as Box<dyn GrabLike>)
        }));
        let screen_click = ScreenClick::new();
        screen_click.arm(ClickTarget::Point);
        overlay.sync(sync_input(&screen_click, None));
        assert_eq!(
            screen_click.take(),
            Some(Picked::Point { x: 50, y: 60 }),
            "the grab's click picks at its spot"
        );
        assert!(overlay.grab.is_none(), "finished pick releases the grab");
        assert!(!screen_click.grab_owns_input());
    }

    /// A session that counts who holds the screen.
    #[cfg(target_os = "linux")]
    struct HeldSession {
        holds: Arc<sqyre_ports::SpanCounter>,
    }

    #[cfg(target_os = "linux")]
    impl CaptureSession for HeldSession {
        fn status(&self) -> sqyre_ports::CaptureStatus {
            sqyre_ports::CaptureStatus::default()
        }
        fn cursor(&self, _: CursorSource) -> Option<(i32, i32)> {
            self.holds.held().then_some((7, 8))
        }
        fn warning(&self) -> Option<sqyre_ports::SessionWarning> {
            None
        }
        fn request_screen_picker(&self) {}
        fn revoke_grants(&self) {}
        fn nudge_after_ui_hide(&self) {}
        fn hold(&self) -> sqyre_ports::HeldSpan {
            sqyre_ports::OverlayDetection::enter(&self.holds)
        }
        fn frames_delivered(&self) -> u64 {
            0
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_screen_is_held_only_while_a_pick_follows_the_pointer() {
        let holds = sqyre_ports::SpanCounter::new(|| {}, || {});
        let mut overlay = overlay_with(Arc::new(|| Err(no_host("open the grab"))));
        overlay.session = Arc::new(HeldSession {
            holds: Arc::clone(&holds),
        });
        let screen_click = ScreenClick::new();
        overlay.sync(sync_input(&screen_click, None));
        assert!(!holds.held(), "nothing is picked");
        screen_click.arm(ClickTarget::Point);
        overlay.sync(sync_input(&screen_click, None));
        assert!(holds.held());
        assert_eq!(screen_click.pointer(), (7, 8));
        let _ = screen_click.on_escape();
        overlay.sync(sync_input(&screen_click, None));
        assert!(!holds.held(), "the pick is over");
    }

    #[test]
    fn marks_blink_apart_and_say_when_they_change() {
        let ms = Duration::from_millis;
        let mut blink = MarkBlink::new();
        let lit = |outline, points, left: Option<u64>| Lit {
            outline,
            points,
            left: left.map(ms),
        };
        let place = &[DesktopRect::new(10, 20, 100, 200)];
        assert_eq!(blink.at(ms(0), &[], None, &[]), lit(true, true, None));
        assert_eq!(
            blink.at(ms(100), place, None, &[]),
            lit(true, true, Some(500))
        );
        let one = [(5, 6)];
        assert_eq!(
            blink.at(ms(400), place, None, &one),
            lit(true, true, Some(200))
        );
        assert_eq!(
            blink.at(ms(700), place, None, &one),
            lit(false, true, Some(200))
        );
        let two = [(5, 6), (7, 8)];
        assert_eq!(
            blink.at(ms(1000), place, None, &two),
            lit(false, true, Some(100))
        );
        // The place leaves while it is out, and comes back showing.
        assert_eq!(blink.at(ms(1050), &[], None, &[]), lit(true, true, None));
        assert_eq!(
            blink.at(ms(1060), place, None, &[]),
            lit(true, true, Some(500))
        );
    }

    #[test]
    fn the_outline_blinks_with_the_picture_in_the_window() {
        let ms = Duration::from_millis;
        let mut blink = MarkBlink::new();
        let place = &[DesktopRect::new(10, 20, 100, 200)];
        let mut outline = |now, since: Option<u64>| {
            let lit = blink.at(ms(now), place, since.map(ms), &[]);
            (lit.outline, lit.left)
        };
        assert_eq!(outline(0, None), (true, Some(ms(500))), "pointed at");
        assert_eq!(outline(600, None), (false, Some(ms(400))));
        // The tooltip opens, its marker showing.
        assert_eq!(outline(710, Some(700)), (true, Some(ms(490))));
        assert_eq!(outline(1200, Some(700)), (false, Some(ms(500))));
        // The window is covered, so nothing is drawn in it.
        assert_eq!(outline(1700, None), (true, Some(ms(500))), "goes on");
    }

    #[test]
    fn escape_through_the_grab_cancels_the_pick() {
        let polls = Arc::new(Mutex::new(VecDeque::from(vec![GrabSample {
            x: 1,
            y: 2,
            moved: false,
            left_clicks: 0,
            left_releases: 0,
            escape: true,
        }])));
        let polls_t = Arc::clone(&polls);
        let mut overlay = overlay_with(Arc::new(move || {
            Ok(Box::new(FakeGrab {
                polls: Arc::clone(&polls_t),
                armed: false,
            }) as Box<dyn GrabLike>)
        }));
        let screen_click = ScreenClick::new();
        screen_click.arm(ClickTarget::Area);
        overlay.sync(sync_input(&screen_click, None));
        assert_eq!(screen_click.take(), Some(Picked::Cancelled));
    }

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
}
