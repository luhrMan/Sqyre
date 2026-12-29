//! The Logs window: the action it follows and its rows.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use sqyre_domain::{kind, EntityId, OwnSort};
use sqyre_persist::Library;
#[cfg(any(target_os = "linux", target_os = "windows"))]
use sqyre_ports::DesktopRect;
use sqyre_ui::{ImageViewState, Path, Segment};

use crate::catalog::suggestions;
use crate::core::{Core, Platform};
use crate::view::overlays::{build_log_rows, LogDisplayRow, LogsWindowView};

type ActionId = EntityId<kind::Action>;

/// A find's place in a log: its entry, and which of that entry's finds.
type FindAt = (usize, usize);

/// The Logs window, open while it follows an action.
#[derive(Default)]
pub(crate) struct LogsWindow {
    following: Option<Following>,
    /// The order of each group's lines, whichever action it follows.
    sort: OwnSort,
    /// Each image's zoom, by its place in the log.
    zoom_states: Vec<ImageViewState>,
}

/// The action the window follows, and how its log shows.
struct Following {
    action: ActionId,
    /// The window's close button clears it; `sync` then lets go.
    open: bool,
    title: String,
    /// How many entries the log had when last listed; `None` before that.
    seen_len: Option<usize>,
    query: String,
    /// The log's lines, for the search to suggest while it is typed in.
    names: Vec<String>,
    rows: Vec<LogDisplayRow>,
    collapsed: HashSet<usize>,
    expanded: Option<usize>,
    pinned: Option<FindAt>,
    /// The find row under the pointer.
    hovered: Option<FindAt>,
}

impl Following {
    /// The find that stands out: the hovered one while the pointer is on
    /// it, else the pinned one (`action-logs.md`).
    fn hot_find(&self) -> Option<FindAt> {
        self.hovered.or(self.pinned)
    }
}

/// How many sections a log's entries divide into (Start, when
/// entries precede the first attempt, plus one per Section).
fn log_section_count(entries: &[sqyre_ports::LogEntry]) -> usize {
    let has_start = entries
        .first()
        .is_some_and(|entry| !matches!(entry, sqyre_ports::LogEntry::Section(_)));
    entries
        .iter()
        .filter(|entry| matches!(entry, sqyre_ports::LogEntry::Section(_)))
        .count()
        + usize::from(has_start)
}

/// What the action's window is called.
fn title_of(library: &Library, action: ActionId) -> String {
    let mut macros = library.macros().iter();
    macros
        .find_map(|(_, macro_)| macro_.root.find_by_id(action))
        .map_or_else(|| "Action log".to_string(), |held| held.display_name())
}

impl LogsWindow {
    /// Follow `action`, from the top.
    pub(crate) fn open(&mut self, action: ActionId) {
        self.zoom_states.clear();
        self.following = Some(Following {
            action,
            open: true,
            title: String::new(),
            seen_len: None,
            query: String::new(),
            names: Vec::new(),
            rows: Vec::new(),
            collapsed: HashSet::new(),
            expanded: None,
            pinned: None,
            hovered: None,
        });
    }

    pub(crate) fn close(&mut self) {
        self.following = None;
    }

    /// Follow a library change: an action that is gone closes its window.
    pub(crate) fn refresh(&mut self, library: &Library) {
        self.following
            .take_if(|following| library.target::<kind::Action>(following.action).is_none());
    }

    /// Keep the window following its action's entries, and let go once its
    /// close button was used. The section defaults are set again when the
    /// log is new here or shrank (only Start and the latest attempt open).
    pub(crate) fn sync(&mut self, core: &Core) {
        self.following.take_if(|following| !following.open);
        let Some(following) = &mut self.following else {
            return;
        };
        let entries = core.platform.shared.log.entries_for(following.action);
        if following.seen_len.is_none_or(|seen| entries.len() < seen) {
            let sections = log_section_count(&entries);
            following.collapsed = (0..sections)
                .filter(|index| *index != 0 && *index + 1 != sections)
                .collect();
            following.expanded = None;
            following.pinned = None;
            following.hovered = None;
            following.title = title_of(core.library.handle.library(), following.action);
        }
        following.seen_len = Some(entries.len());
        following.names.clear();
        if !following.query.trim().is_empty() {
            let lines: Vec<_> = entries.iter().flat_map(|entry| entry.lines()).collect();
            following.names = suggestions(lines.iter().map(|line| line.as_ref()));
        }
        following.rows = build_log_rows(
            &entries,
            &following.query,
            self.sort,
            &following.collapsed,
            following.pinned,
            following.hot_find(),
        );
        let images = following
            .rows
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    LogDisplayRow::Image { .. } | LogDisplayRow::Item { .. }
                )
            })
            .count();
        self.zoom_states
            .resize_with(images, ImageViewState::default);
    }

    /// One of the window's controls was used.
    pub(crate) fn edited(&mut self, platform: &Platform, path: &Path) {
        let Some(following) = &mut self.following else {
            return;
        };
        if path.has_field("log-clear") {
            platform.shared.log.clear_for(following.action);
            // Emptied here, so it did not shrink.
            following.seen_len = following.seen_len.map(|_| 0);
        } else if path.has_field("log-section") {
            if let Some(index) = path.last_index() {
                if !following.collapsed.remove(&index) {
                    following.collapsed.insert(index);
                }
            }
        } else if path.has_field("log-image") {
            if let Some(index) = path.last_index() {
                toggle(&mut following.expanded, index);
            }
        } else if path.has_field("log-find") {
            if let [.., Segment::Index(entry), Segment::Index(find)] = path.segments() {
                toggle(&mut following.pinned, (*entry, *find));
            }
        }
    }

    /// Where the find to outline on the desktop is.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn outlined_find(&self, platform: &Platform) -> Option<DesktopRect> {
        let following = self.following.as_ref()?;
        let (entry, find) = following.hot_find()?;
        let entries = platform.shared.log.entries_for(following.action);
        entries.get(entry)?.finds().get(find).map(|f| f.screen)
    }

    /// The window, and whether it stays open (its close button writes it).
    pub(crate) fn view(&mut self) -> Option<(&mut bool, LogsWindowView<'_>)> {
        let following = self.following.as_mut()?;
        let view = LogsWindowView {
            path: Path::action(following.action).child(Segment::Named("logs")),
            title: following.title.clone(),
            rows: &following.rows,
            names: &following.names,
            query: &mut following.query,
            sort: &mut self.sort,
            expanded_image: following.expanded,
            zoom_states: &mut self.zoom_states,
            hovered: &mut following.hovered,
        };
        Some((&mut following.open, view))
    }
}

/// Choose `picked`, or nothing when it already is.
fn toggle<T: PartialEq>(chosen: &mut Option<T>, picked: T) {
    *chosen = (chosen.as_ref() != Some(&picked)).then_some(picked);
}
