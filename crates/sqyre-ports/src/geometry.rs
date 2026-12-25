//! Rectangles and monitors in virtual-desktop pixels.

use sqyre_domain::{MonitorSlot, Resolution};
use std::num::NonZeroU32;

/// A rectangle in virtual-desktop pixels: `x` and `y` are its top-left
/// corner (inclusive), `w` and `h` its size, so its right and bottom edges
/// are exclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DesktopRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl DesktopRect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }

    /// The rectangle between two corners, in either order.
    pub fn from_corners(ax: i32, ay: i32, bx: i32, by: i32) -> Self {
        let (left, right) = if ax <= bx { (ax, bx) } else { (bx, ax) };
        let (top, bottom) = if ay <= by { (ay, by) } else { (by, ay) };
        Self {
            x: left,
            y: top,
            w: right.saturating_sub(left).max(0),
            h: bottom.saturating_sub(top).max(0),
        }
    }

    /// Whether it holds no pixel.
    pub fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// The exclusive right edge.
    pub fn right(self) -> i32 {
        self.x.saturating_add(self.w)
    }

    /// The exclusive bottom edge.
    pub fn bottom(self) -> i32 {
        self.y.saturating_add(self.h)
    }

    /// Whether `(x, y)` lies inside it.
    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.right() && y < self.bottom()
    }

    /// Whether both are non-empty and share at least one pixel.
    pub fn overlaps(self, other: Self) -> bool {
        !self.is_empty()
            && !other.is_empty()
            && self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }

    /// The pixels both hold; empty when they do not overlap.
    pub fn intersection(self, other: Self) -> Self {
        Self::from_corners(
            self.x.max(other.x),
            self.y.max(other.y),
            self.right().min(other.right()).max(self.x.max(other.x)),
            self.bottom().min(other.bottom()).max(self.y.max(other.y)),
        )
    }

    /// The smallest rectangle covering both.
    pub fn union(self, other: Self) -> Self {
        let left = self.x.min(other.x);
        let top = self.y.min(other.y);
        Self {
            x: left,
            y: top,
            w: self.right().max(other.right()) - left,
            h: self.bottom().max(other.bottom()) - top,
        }
    }

    /// The smallest rectangle covering every non-empty one; `None` when there
    /// is none.
    pub fn union_all(rects: impl IntoIterator<Item = Self>) -> Option<Self> {
        rects
            .into_iter()
            .filter(|r| !r.is_empty())
            .reduce(Self::union)
    }
}

/// One monitor: its slot in the desktop's monitor order and where it lies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Monitor {
    pub slot: MonitorSlot,
    pub rect: DesktopRect,
}

impl Monitor {
    /// Its size as a resolution; `None` when it has no pixels.
    pub fn resolution(self) -> Option<Resolution> {
        let width = NonZeroU32::new(u32::try_from(self.rect.w).ok()?)?;
        let height = NonZeroU32::new(u32::try_from(self.rect.h).ok()?)?;
        Some(Resolution::new(width, height))
    }

    /// The monitor holding `(x, y)`, else the first; `None` when there are
    /// none.
    pub fn containing(monitors: &[Self], x: i32, y: i32) -> Option<Self> {
        monitors
            .iter()
            .find(|m| m.rect.contains(x, y))
            .or_else(|| monitors.first())
            .copied()
    }

    /// The monitor in `slot`; `None` when it is not connected.
    pub fn in_slot(monitors: &[Self], slot: MonitorSlot) -> Option<Self> {
        monitors.iter().find(|m| m.slot == slot).copied()
    }

    /// Where the monitor in `slot` starts on the desktop; `None` when it is
    /// not connected. Where no monitor is known, slot 1 starts at 0, 0.
    pub fn origin(monitors: &[Self], slot: MonitorSlot) -> Option<(i32, i32)> {
        if monitors.is_empty() && slot == MonitorSlot::FIRST {
            return Some((0, 0));
        }
        let monitor = Self::in_slot(monitors, slot)?;
        Some((monitor.rect.x, monitor.rect.y))
    }
}

#[cfg(test)]
mod tests;
