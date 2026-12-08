//! Navigation, selection, and list cache for the Data Editor.

use super::tabs::{EditorTab, SearchScope};
use std::collections::HashMap;

/// Cached program / entity list data; invalidated via catalog generation.
#[derive(Debug, Clone, Default)]
pub(crate) struct ListCache {
    pub(crate) catalog_generation: u64,
    pub resolution_key: String,
    pub tab: EditorTab,
    pub program_names: Vec<String>,
    pub(crate) entities_by_program: HashMap<String, Vec<String>>,
}

/// Active tab, search/scope, selection, and list cache.
#[derive(Debug)]
pub struct EditorNav {
    pub tab: EditorTab,
    /// Right-panel search query — applies to the entity list while
    /// `search_open`, and is preserved (unfiltered) while the field is hidden.
    pub search: String,
    /// Right-panel search field is expanded (magnifier toggle).
    pub(crate) search_open: bool,
    /// Left-panel program search query; filters the program list while
    /// `program_search_open`.
    pub(crate) program_search: String,
    /// Left-panel program search field is expanded (magnifier toggle).
    pub(crate) program_search_open: bool,
    /// Entity-list scope (flat selected program vs all programs).
    pub(crate) search_scope: SearchScope,
    /// Draft for the Items / Match Check tag-priority chip editor (ephemeral).
    pub(crate) items_tag_priority_draft: String,
    /// Selected program name (all tabs).
    pub(crate) selected_program: Option<String>,
    /// Focused catalog program (from overlay last-foreign / active window).
    /// When set, New entity actions target this program.
    pub(crate) focused_program_hint: Option<String>,
    /// Selected entity within program (items / points / search areas).
    pub(crate) selected_entity: Option<String>,
    /// Expand + scroll the entity list to [`Self::selected_program`] (armed on tab switch).
    pub(crate) scroll_entities_to_selection: bool,
    /// Cached program/entity name lists keyed by catalog generation.
    pub(crate) list_cache: ListCache,
}

impl Default for EditorNav {
    fn default() -> Self {
        Self {
            tab: EditorTab::Programs,
            search: String::new(),
            search_open: false,
            program_search: String::new(),
            program_search_open: false,
            search_scope: SearchScope::default(),
            items_tag_priority_draft: String::new(),
            selected_program: None,
            focused_program_hint: None,
            selected_entity: None,
            scroll_entities_to_selection: false,
            list_cache: ListCache::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_nav_starts_on_programs() {
        let nav = EditorNav::default();
        assert_eq!(nav.tab, EditorTab::Programs);
        assert!(nav.selected_program.is_none());
        assert!(nav.selected_entity.is_none());
        assert!(nav.list_cache.program_names.is_empty());
    }
}
