//! Screen-click recording: a point, a color's spot, a search area or
//! blocks of its cells, picked with the mouse anywhere on the desktop.

use parking_lot::Mutex;
use sqyre_ports::DesktopRect;
use std::collections::VecDeque;
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Reads the real pointer in desktop pixels (the portal cursor on Wayland),
/// so a click lands where the compositor says, even over XWayland.
pub type PointerSource = Arc<dyn Fn() -> Option<(i32, i32)> + Send + Sync>;

/// What a click records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClickTarget {
    Point,
    /// A spot whose color the UI samples.
    Color,
    /// Two corners: click and click, or press, hold and release.
    Area,
    /// Blocks of a search area's cells, one a press and release, until
    /// Esc.
    Cells,
}

/// What a finished pick gives the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    Point {
        x: i32,
        y: i32,
    },
    Color {
        x: i32,
        y: i32,
    },
    /// `press` is the first corner, which picks the monitor.
    Area {
        press: (i32, i32),
        rect: DesktopRect,
    },
    /// One drag of a cells pick, which stays open.
    Cells {
        press: (i32, i32),
        release: (i32, i32),
    },
    /// Esc ended the pick.
    Cancelled,
}

/// What the recording overlay and the form show while a pick is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenClickDraft {
    pub target: ClickTarget,
    pub pointer: (i32, i32),
    /// An area's first corner, or where a cells drag began.
    pub first: Option<(i32, i32)>,
}

impl ScreenClickDraft {
    /// The area so far: from the first corner to the pointer, or none
    /// before the first corner. A cells drag has none of its own.
    pub fn area(&self) -> Option<DesktopRect> {
        let (fx, fy) = self.first.filter(|_| self.target == ClickTarget::Area)?;
        let (x, y) = self.pointer;
        Some(DesktopRect::from_corners(fx, fy, x, y))
    }
}

/// How long an area's first corner is held before a release finishes it,
/// so a plain click does not.
const DRAG_HOLD: Duration = Duration::from_secs(1);

#[derive(Default)]
struct State {
    armed: Option<ClickTarget>,
    pointer: (i32, i32),
    first: Option<(i32, i32)>,
    pressed_at: Option<Instant>,
    /// What the UI has not taken yet, oldest first.
    picked: VecDeque<Picked>,
    /// The fullscreen selection grab has the mouse and Esc: the hook does
    /// not also deliver them.
    grab_owns_input: bool,
    /// The grab still takes the hook's clicks (not its motion).
    block_hook_clicks: bool,
    pointer_source: Option<PointerSource>,
}

struct Shared {
    state: Mutex<State>,
    wants_moves: AtomicBool,
    drag_hold: Duration,
}

/// The shared pick between the hook thread, the grab and the UI.
#[derive(Clone)]
pub struct ScreenClick(Arc<Shared>);

impl Default for ScreenClick {
    fn default() -> Self {
        Self::with_drag_hold(DRAG_HOLD)
    }
}

impl fmt::Debug for ScreenClick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let g = self.0.state.lock();
        f.debug_struct("ScreenClick")
            .field("armed", &g.armed)
            .field("picked", &g.picked)
            .finish_non_exhaustive()
    }
}

impl ScreenClick {
    pub fn new() -> Self {
        Self::default()
    }

    /// A pick whose area finishes on a release after `hold`.
    pub fn with_drag_hold(hold: Duration) -> Self {
        Self(Arc::new(Shared {
            state: Mutex::new(State::default()),
            wants_moves: AtomicBool::new(false),
            drag_hold: hold,
        }))
    }

    fn set_armed(&self, g: &mut State, armed: Option<ClickTarget>) {
        g.armed = armed;
        self.0.wants_moves.store(armed.is_some(), Ordering::Relaxed);
    }

    /// Open a pick; an earlier unfinished one is dropped.
    pub fn arm(&self, target: ClickTarget) {
        let mut g = self.0.state.lock();
        g.first = None;
        g.pressed_at = None;
        g.picked.clear();
        g.grab_owns_input = false;
        g.block_hook_clicks = false;
        self.set_armed(&mut g, Some(target));
    }

    pub fn disarm(&self) {
        let mut g = self.0.state.lock();
        self.set_armed(&mut g, None);
    }

    pub fn is_armed(&self) -> bool {
        self.0.state.lock().armed.is_some()
    }

    pub fn wants_moves(&self) -> bool {
        self.0.wants_moves.load(Ordering::Relaxed)
    }

    pub fn set_pointer_source(&self, source: Option<PointerSource>) {
        self.0.state.lock().pointer_source = source;
    }

    /// The fullscreen grab takes, or gives back, the mouse and Esc.
    pub fn set_grab_owns_input(&self, owns: bool) {
        let mut g = self.0.state.lock();
        g.grab_owns_input = owns;
        g.block_hook_clicks = owns;
    }

    /// Under the grab, still take the hook's clicks (its motion stays off).
    pub fn allow_hook_clicks(&self) {
        self.0.state.lock().block_hook_clicks = false;
    }

    pub fn grab_owns_input(&self) -> bool {
        self.0.state.lock().grab_owns_input
    }

    pub fn block_hook_clicks(&self) -> bool {
        self.0.state.lock().block_hook_clicks
    }

    pub fn pointer(&self) -> (i32, i32) {
        self.0.state.lock().pointer
    }

    pub fn draft(&self) -> Option<ScreenClickDraft> {
        let g = self.0.state.lock();
        Some(ScreenClickDraft {
            target: g.armed?,
            pointer: g.pointer,
            first: g.first,
        })
    }

    pub fn pointer_at(&self, x: i32, y: i32) {
        self.0.state.lock().pointer = (x, y);
    }

    /// The pointer from the source, read before the lock: the source may
    /// block on the compositor.
    fn sampled(&self) -> Option<(i32, i32)> {
        let source = self.0.state.lock().pointer_source.clone();
        source.and_then(|read| read())
    }

    /// A left press from the hook, at the sampled pointer when there is one.
    pub fn left_press(&self) {
        let sampled = self.sampled();
        let mut g = self.0.state.lock();
        if let Some(pos) = sampled {
            g.pointer = pos;
        }
        self.press(&mut g);
    }

    /// A left press at a known spot (the grab's own click).
    pub fn left_press_at(&self, x: i32, y: i32) {
        let mut g = self.0.state.lock();
        g.pointer = (x, y);
        self.press(&mut g);
    }

    pub fn left_release(&self) {
        let sampled = self.sampled();
        let mut g = self.0.state.lock();
        if let Some(pos) = sampled {
            g.pointer = pos;
        }
        self.release(&mut g);
    }

    pub fn left_release_at(&self, x: i32, y: i32) {
        let mut g = self.0.state.lock();
        g.pointer = (x, y);
        self.release(&mut g);
    }

    fn press(&self, g: &mut State) {
        let (x, y) = g.pointer;
        let picked = match (g.armed, g.first) {
            (None, _) => return,
            (Some(ClickTarget::Point), _) => Picked::Point { x, y },
            (Some(ClickTarget::Color), _) => Picked::Color { x, y },
            (Some(ClickTarget::Area), None) | (Some(ClickTarget::Cells), _) => {
                g.first = Some((x, y));
                g.pressed_at = Some(Instant::now());
                return;
            }
            (Some(ClickTarget::Area), Some(press)) => Self::area(press, (x, y)),
        };
        self.finish(g, picked);
    }

    fn release(&self, g: &mut State) {
        let press = match (g.armed, g.first) {
            (Some(ClickTarget::Area), Some(press)) => press,
            (Some(ClickTarget::Cells), Some(press)) => {
                let release = g.pointer;
                g.picked.push_back(Picked::Cells { press, release });
                g.first = None;
                return;
            }
            _ => return,
        };
        let held = g
            .pressed_at
            .is_some_and(|t| t.elapsed() >= self.0.drag_hold);
        if held {
            let picked = Self::area(press, g.pointer);
            self.finish(g, picked);
        }
    }

    fn area(press: (i32, i32), (x, y): (i32, i32)) -> Picked {
        Picked::Area {
            press,
            rect: DesktopRect::from_corners(press.0, press.1, x, y),
        }
    }

    fn finish(&self, g: &mut State, picked: Picked) {
        g.picked.push_back(picked);
        g.first = None;
        g.pressed_at = None;
        self.set_armed(g, None);
    }

    /// Esc cancels an open pick; `true` when it did.
    pub fn on_escape(&self) -> bool {
        let mut g = self.0.state.lock();
        if g.armed.is_none() {
            return false;
        }
        self.finish(&mut g, Picked::Cancelled);
        true
    }

    /// The next finished pick, once.
    pub fn take(&self) -> Option<Picked> {
        self.0.state.lock().picked.pop_front()
    }
}

#[cfg(test)]
mod tests;
