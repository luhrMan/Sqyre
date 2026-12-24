//! The Logs window: the action it follows and its rows.

#[cfg(test)]
mod tests;

use sqyre_ui::ImageViewState;

use crate::view::overlays::{build_log_rows, LogDisplayRow};
use crate::SqyreApp;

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

impl SqyreApp {
    /// Keep the Logs window following its action's entries:
    /// closed when its window closed or its action went away;
    /// its section defaults reset when the action changes or
    /// the log shrinks (only Start and the latest attempt open).
    pub(crate) fn sync_logs(&mut self) {
        let Some(action_id) = self.logs_action else {
            return;
        };
        if !self.logs_open {
            self.logs_action = None;
            self.logs_for = None;
            self.logs_rows.clear();
            return;
        }
        let entries = self.core.platform.shared.log.entries_for(action_id);
        if self.logs_for != Some(action_id) || entries.len() < self.logs_seen_len {
            let sections = log_section_count(&entries);
            self.logs_collapsed = (0..sections)
                .filter(|index| *index != 0 && *index + 1 != sections)
                .collect();
            self.logs_for = Some(action_id);
            self.logs_expanded = None;
            self.logs_pinned = None;
            self.logs_hovered = None;
            self.logs_title = self
                .core
                .library
                .handle
                .library()
                .macros()
                .iter()
                .find_map(|(_, macro_)| {
                    macro_
                        .root
                        .find_by_id(action_id)
                        .map(|action| action.display_name())
                })
                .unwrap_or_else(|| "Action log".to_string());
        }
        self.logs_seen_len = entries.len();
        self.logs_rows = build_log_rows(
            &entries,
            &self.logs_query,
            &self.logs_collapsed,
            self.logs_pinned,
            self.logs_hovered.or(self.logs_pinned),
        );
        let images = self
            .logs_rows
            .iter()
            .filter(|row| {
                matches!(
                    row,
                    LogDisplayRow::Image { .. } | LogDisplayRow::Item { .. }
                )
            })
            .count();
        self.logs_zoom_states
            .resize_with(images, ImageViewState::default);
    }
}
