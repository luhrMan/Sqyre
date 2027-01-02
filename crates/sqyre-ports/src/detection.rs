//! Keeping overlay buttons out of what detection sees.
//!
//! Hiding them for each capture only would let them flash back between
//! looks, so a run holds one [`HeldSpan`] from its start until it ends.

use parking_lot::Mutex;
use std::sync::Arc;

/// Hides overlay buttons from detection while a span is held.
pub trait OverlayDetection: Send + Sync {
    /// Start a span; the buttons stay hidden until every span has dropped.
    fn enter(&self) -> HeldSpan;

    /// Whether overlay buttons appear in detection ("appear in detection"
    /// on); when they do, a span hides nothing.
    fn set_buttons_in_detection(&self, include: bool);
}

/// A held span, of detection, of screen capture or of a run: dropping it ends the span.
#[must_use = "the span ends when it is dropped"]
pub struct HeldSpan {
    leave: Option<Box<dyn FnOnce() + Send>>,
}

impl HeldSpan {
    /// A span that runs `leave` when it drops.
    pub fn new(leave: impl FnOnce() + Send + 'static) -> Self {
        Self {
            leave: Some(Box::new(leave)),
        }
    }

    /// A span that does nothing (no overlay, buttons shown in detection, or a
    /// capture that rests by itself).
    pub fn none() -> Self {
        Self { leave: None }
    }
}

impl std::fmt::Debug for HeldSpan {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldSpan")
            .field("live", &self.leave.is_some())
            .finish()
    }
}

impl Drop for HeldSpan {
    fn drop(&mut self) {
        if let Some(leave) = self.leave.take() {
            leave();
        }
    }
}

type Hook = Box<dyn Fn() + Send + Sync>;

struct Spans {
    depth: u32,
    include_buttons: bool,
}

/// Nested spans over a hide and a show: the first span hides, the last one
/// to drop shows, and nothing hides while buttons appear in detection.
///
/// The one implementation of span nesting: an overlay host gives it its own
/// hide and show, screen capture its waking and resting.
pub struct SpanCounter {
    spans: Mutex<Spans>,
    hide: Hook,
    show: Hook,
}

impl SpanCounter {
    pub fn new(
        hide: impl Fn() + Send + Sync + 'static,
        show: impl Fn() + Send + Sync + 'static,
    ) -> Arc<Self> {
        Arc::new(Self {
            spans: Mutex::new(Spans {
                depth: 0,
                include_buttons: false,
            }),
            hide: Box::new(hide),
            show: Box::new(show),
        })
    }

    /// Whether a span is held.
    pub fn held(&self) -> bool {
        self.spans.lock().depth > 0
    }

    fn leave(&self) {
        let show = {
            let mut spans = self.spans.lock();
            spans.depth = spans.depth.saturating_sub(1);
            spans.depth == 0 && !spans.include_buttons
        };
        if show {
            (self.show)();
        }
    }
}

impl OverlayDetection for Arc<SpanCounter> {
    fn enter(&self) -> HeldSpan {
        let hide = {
            let mut spans = self.spans.lock();
            spans.depth += 1;
            spans.depth == 1 && !spans.include_buttons
        };
        if hide {
            (self.hide)();
        }
        let counter = Arc::clone(self);
        HeldSpan::new(move || counter.leave())
    }

    fn set_buttons_in_detection(&self, include: bool) {
        let (hide, show) = {
            let mut spans = self.spans.lock();
            let was = spans.include_buttons;
            spans.include_buttons = include;
            let held = spans.depth > 0;
            (held && was && !include, held && !was && include)
        };
        if hide {
            (self.hide)();
        }
        if show {
            (self.show)();
        }
    }
}

#[cfg(test)]
mod tests;
