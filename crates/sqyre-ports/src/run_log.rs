//! The run log: what each action did, kept per action for the Logs view
//! (`docs/examples/ui/action-logs.md`).
//!
//! Entries are in the order they were logged: text lines, images, image-search
//! item cards and the finds a detection made, grouped into sections (one per
//! detection attempt).

use crate::DesktopRect;
use parking_lot::Mutex;
use sqyre_domain::{kind, EntityId};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Which action an entry belongs to.
pub type ActionId = EntityId<kind::Action>;

/// The most entries kept for one action; the oldest go first.
pub const MAX_ENTRIES_PER_ACTION: usize = 50_000;

/// A labelled region of a [`LogImage`], such as one OCR word's box.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageAnnotation {
    /// Where it lies in the image's pixels.
    pub rect: DesktopRect,
    /// What it holds (the word read).
    pub label: String,
    /// Where it lies on the desktop.
    pub screen: DesktopRect,
}

/// An RGBA image kept in the run log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogImage {
    pub label: String,
    pub width: u32,
    pub height: u32,
    /// RGBA, four bytes a pixel; shared with any find that shows on it.
    pub rgba: Arc<Vec<u8>>,
    pub annotations: Vec<ImageAnnotation>,
}

impl LogImage {
    /// `rgba` as a `width` × `height` image; `None` when it is empty or the
    /// bytes do not fit.
    pub fn from_rgba(label: String, width: u32, height: u32, rgba: Vec<u8>) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() != width as usize * height as usize * 4 {
            return None;
        }
        Some(Self {
            label,
            width,
            height,
            rgba: Arc::new(rgba),
            annotations: Vec::new(),
        })
    }
}

/// Where a find's highlight shows inside the log, in image pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FindContext {
    /// On step `step` of the item card it belongs to.
    Step { step: usize, rect: DesktopRect },
    /// On an image of its own (OCR word boxes, a pixel capture).
    Image {
        image: Arc<LogImage>,
        rect: DesktopRect,
    },
}

/// One thing a detection found, for "where found" markers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFind {
    /// The short label on its chip ("Find #1", a word, "(x,y)").
    pub label: String,
    /// What was found there (the text read, the colour, the variant).
    pub detail: Option<String>,
    /// Where it lies on the desktop.
    pub screen: DesktopRect,
    pub context: Option<FindContext>,
}

/// An image-search item's card: its thumbnail, steps and finds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemCard {
    pub title: String,
    pub summary: String,
    pub thumbnail: LogImage,
    pub steps: Vec<LogImage>,
    pub details: Vec<String>,
    pub finds: Vec<LogFind>,
}

/// One entry of an action's log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEntry {
    Text(String),
    Image(LogImage),
    Item(ItemCard),
    /// A line with the regions it names.
    Finds {
        text: String,
        finds: Vec<LogFind>,
    },
    /// The start of a section: entries after it belong to it until the next.
    Section(String),
}

impl LogEntry {
    /// The finds it carries.
    pub fn finds(&self) -> &[LogFind] {
        match self {
            Self::Finds { finds, .. } => finds,
            Self::Item(card) => &card.finds,
            Self::Text(_) | Self::Image(_) | Self::Section(_) => &[],
        }
    }

    /// Its lines as text, for Copy and tests.
    pub fn lines(&self) -> Vec<String> {
        match self {
            Self::Text(text) => vec![text.clone()],
            Self::Section(label) => vec![format!("─── {label} ───")],
            Self::Image(image) => vec![format!("[image] {}", image.label)],
            Self::Finds { text, finds } => std::iter::once(text.clone())
                .chain(finds.iter().map(find_line))
                .collect(),
            Self::Item(card) => {
                std::iter::once(format!("[item] {} — {}", card.title, card.summary))
                    .chain(card.details.iter().cloned())
                    .chain(card.finds.iter().map(find_line))
                    .collect()
            }
        }
    }
}

fn find_line(find: &LogFind) -> String {
    let s = find.screen;
    let at = format!("({},{})-({},{})", s.x, s.y, s.right(), s.bottom());
    match &find.detail {
        Some(detail) => format!("  [find] {} — {detail} screen {at}", find.label),
        None => format!("  [find] {} screen {at}", find.label),
    }
}

/// Receives what each action logs.
pub trait ActionLogger: Send + Sync {
    /// A run begins: the entries of the run before it go.
    fn begin_run(&self);

    fn log(&self, action: ActionId, entry: LogEntry);
}

/// The run log the shell shows: entries per action, shared between the run
/// thread and the UI.
#[derive(Debug, Clone, Default)]
pub struct SharedActionLog {
    entries: Arc<Mutex<HashMap<ActionId, Vec<LogEntry>>>>,
}

impl SharedActionLog {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
    }

    /// Forget one action's entries.
    pub fn clear_for(&self, action: ActionId) {
        self.entries.lock().remove(&action);
    }

    /// The entries logged for `action`.
    pub fn entries_for(&self, action: ActionId) -> Vec<LogEntry> {
        self.entries
            .lock()
            .get(&action)
            .cloned()
            .unwrap_or_default()
    }

    /// The image bytes kept, an image shared between entries counted once.
    pub fn image_bytes(&self) -> usize {
        let entries = self.entries.lock();
        let mut seen = HashSet::new();
        let mut count = |rgba: &Arc<Vec<u8>>| {
            if seen.insert(Arc::as_ptr(rgba)) {
                rgba.len()
            } else {
                0
            }
        };
        let mut total = 0;
        for entry in entries.values().flatten() {
            match entry {
                LogEntry::Text(_) | LogEntry::Section(_) => {}
                LogEntry::Image(image) => total += count(&image.rgba),
                LogEntry::Item(card) => {
                    total += count(&card.thumbnail.rgba);
                    total += card.steps.iter().map(|s| count(&s.rgba)).sum::<usize>();
                }
                LogEntry::Finds { .. } => {}
            }
            for find in entry.finds() {
                if let Some(FindContext::Image { image, .. }) = &find.context {
                    total += count(&image.rgba);
                }
            }
        }
        total
    }
}

impl ActionLogger for SharedActionLog {
    fn begin_run(&self) {
        self.clear();
    }

    fn log(&self, action: ActionId, entry: LogEntry) {
        let mut map = self.entries.lock();
        let entries = map.entry(action).or_default();
        entries.push(entry);
        if entries.len() > MAX_ENTRIES_PER_ACTION {
            entries.drain(..entries.len() - MAX_ENTRIES_PER_ACTION);
        }
    }
}

#[cfg(test)]
mod tests;
