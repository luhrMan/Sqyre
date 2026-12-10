//! Data Editor tab / section / search-scope enums.

use sqyre_domain::{EntityKind, ProgramEntityKind};

/// Top-level Data Editor section in the shell-left navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorSection {
    Programs,
    Items,
    Coordinates,
    Tools,
}

impl EditorSection {
    pub(crate) const ALL: &'static [EditorSection] =
        &[Self::Programs, Self::Items, Self::Coordinates, Self::Tools];

    /// Tabs under this section, in menu order.
    ///
    /// The command palette opens and creates entities from this list. A tab
    /// that is not here does not appear in the editor menu or the palette.
    pub(crate) fn subtabs(self) -> &'static [EditorTab] {
        match self {
            Self::Programs => &[
                EditorTab::Programs,
                EditorTab::Entity(ProgramEntityKind::OverlayButton),
            ],
            Self::Items => &[
                EditorTab::Entity(ProgramEntityKind::Item),
                EditorTab::Entity(ProgramEntityKind::Mask),
            ],
            Self::Coordinates => &[
                EditorTab::Entity(ProgramEntityKind::Point),
                EditorTab::Entity(ProgramEntityKind::SearchArea),
                EditorTab::Entity(ProgramEntityKind::Atlas),
            ],
            Self::Tools => &[EditorTab::ScreenCap, EditorTab::MatchCheck],
        }
    }

    /// Tools (Screen Cap / Match Check) are desktop-only.
    pub(super) fn is_available(self) -> bool {
        {
            let _ = self;
            true
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum EditorTab {
    #[default]
    Programs,
    /// One kind of program entity (items, points, …): list, form, New, Delete.
    Entity(ProgramEntityKind),
    ScreenCap,
    MatchCheck,
}

impl EditorTab {
    /// Every tab. The section menu ([`EditorSection::subtabs`]) must list each one.
    #[cfg(test)]
    pub(crate) const ALL: &'static [EditorTab] = &[
        Self::Programs,
        Self::Entity(ProgramEntityKind::Item),
        Self::Entity(ProgramEntityKind::Mask),
        Self::ScreenCap,
        Self::MatchCheck,
        Self::Entity(ProgramEntityKind::Point),
        Self::Entity(ProgramEntityKind::SearchArea),
        Self::Entity(ProgramEntityKind::Atlas),
        Self::Entity(ProgramEntityKind::OverlayButton),
    ];

    /// Editor menu order: section bar, then each section's tabs.
    pub(crate) fn menu_order() -> impl Iterator<Item = EditorTab> {
        EditorSection::ALL
            .iter()
            .copied()
            .flat_map(|section| section.subtabs().iter().copied())
    }

    /// What this tab lists and edits: programs or one entity kind. `None`
    /// for the tools.
    pub(crate) fn kind(self) -> Option<EntityKind> {
        match self {
            Self::Programs => Some(EntityKind::Program),
            Self::Entity(kind) => Some(EntityKind::Of(kind)),
            Self::ScreenCap | Self::MatchCheck => None,
        }
    }

    /// User-visible tab title (never camelCase enum / wire names).
    pub fn label(self) -> &'static str {
        match self {
            Self::Programs => EntityKind::Program.spec().title_plural,
            Self::Entity(kind) => kind.spec().title_plural,
            Self::ScreenCap => "Screen Cap",
            Self::MatchCheck => "Match Check",
        }
    }

    /// Semantic glyph prefixed onto command-palette tab choices. Entity tabs use the
    /// canonical [`crate::icons`] glyph so the same model looks the same
    /// app-wide.
    pub fn icon(self) -> &'static str {
        use egui_phosphor::regular::*;
        match self {
            Self::Programs => crate::icons::entity_kind(EntityKind::Program),
            Self::Entity(kind) => crate::icons::entity_kind(kind),
            Self::ScreenCap => CAMERA,
            Self::MatchCheck => MAGNIFYING_GLASS,
        }
    }

    /// The entity kind New / Delete / the form edit here; `None` for programs
    /// and tools.
    pub(crate) fn entity_kind(self) -> Option<ProgramEntityKind> {
        match self {
            Self::Entity(kind) => Some(kind),
            Self::Programs | Self::ScreenCap | Self::MatchCheck => None,
        }
    }

    /// The entity kind the left list shows: [`Self::entity_kind`], plus the
    /// tools' targets (Match Check probes items, Screen Cap fills search areas).
    pub(crate) fn listed_kind(self) -> Option<ProgramEntityKind> {
        match self {
            Self::Entity(kind) => Some(kind),
            Self::MatchCheck => Some(ProgramEntityKind::Item),
            Self::ScreenCap => Some(ProgramEntityKind::SearchArea),
            Self::Programs => None,
        }
    }

    /// Capture / match tools that need a desktop runtime.
    #[cfg(test)]
    pub(crate) fn is_desktop_only(self) -> bool {
        matches!(self, Self::ScreenCap | Self::MatchCheck)
    }

    /// Search words for the command palette's "Open {tab}" row.
    pub(crate) fn palette_keywords(self) -> &'static [&'static str] {
        match self {
            Self::Programs => &["program", "model", "goto"],
            Self::Entity(ProgramEntityKind::Item) => &["item", "model", "goto"],
            Self::Entity(ProgramEntityKind::Mask) => &["mask", "model", "goto"],
            Self::Entity(ProgramEntityKind::Point) => &["point", "coordinate", "model", "goto"],
            Self::Entity(ProgramEntityKind::SearchArea) => {
                &["search", "area", "grid", "model", "goto"]
            }
            Self::Entity(ProgramEntityKind::Atlas) => &["atlas", "model", "goto"],
            Self::Entity(ProgramEntityKind::OverlayButton) => {
                &["overlay", "button", "model", "tools", "goto"]
            }
            Self::ScreenCap => &[
                "screencap",
                "screen",
                "capture",
                "screenshot",
                "tools",
                "goto",
            ],
            Self::MatchCheck => &[
                "matchcheck",
                "match",
                "heatmap",
                "template",
                "tools",
                "goto",
            ],
        }
    }

    /// "New Item", "New Search Area", "New Overlay Button". Tools that do not
    /// create an entity return `None`.
    pub(crate) fn new_entity_title(self) -> Option<String> {
        Some(format!("New {}", self.kind()?.spec().title))
    }

    /// Entity noun for this tab (`item “foo”` in the delete confirmation,
    /// `New item` in the footer button's a11y name). `None` when the tab has
    /// no creatable/deletable entity kind.
    pub(crate) fn entity_noun(self) -> Option<&'static str> {
        Some(self.kind()?.spec().noun)
    }
    #[cfg(test)]
    fn choice_label(&self) -> String {
        format!("{} {}", self.icon(), self.label())
    }
}

/// Which programs the left list / header search covers on entity tabs.
///
/// The Programs tab always lists programs, so it has no scope choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum SearchScope {
    /// Flat list of the selected program's entities (default).
    #[default]
    SelectedProgram,
    /// All listed programs grouped under collapsible headers.
    AllPrograms,
}

impl SearchScope {
    pub(crate) const ALL: &'static [SearchScope] = &[Self::SelectedProgram, Self::AllPrograms];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::SelectedProgram => "Selected program",
            Self::AllPrograms => "All programs",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{EditorTab, ProgramEntityKind};

    #[test]
    fn editor_tab_labels_are_human_titles() {
        assert_eq!(EditorTab::ScreenCap.label(), "Screen Cap");
        assert_eq!(EditorTab::MatchCheck.label(), "Match Check");
        assert_eq!(
            EditorTab::Entity(ProgramEntityKind::SearchArea).label(),
            "Search Areas"
        );
        assert_eq!(EditorTab::Programs.label(), "Programs");
    }

    #[test]
    fn choice_label_prefixes_icon_onto_title() {
        let face = EditorTab::Entity(ProgramEntityKind::SearchArea).choice_label();
        assert!(face.starts_with(EditorTab::Entity(ProgramEntityKind::SearchArea).icon()));
        assert!(face.ends_with("Search Areas"));
    }

    #[test]
    fn menu_lists_every_tab() {
        let menu: Vec<EditorTab> = EditorTab::menu_order().collect();
        assert_eq!(menu.len(), EditorTab::ALL.len());
        for tab in EditorTab::ALL {
            match tab {
                EditorTab::Programs
                | EditorTab::Entity(_)
                | EditorTab::ScreenCap
                | EditorTab::MatchCheck => {}
            }
            assert!(menu.contains(tab), "missing from the editor menu: {tab:?}");
        }
    }

    #[test]
    fn new_entity_titles_follow_the_noun() {
        assert_eq!(
            EditorTab::Entity(ProgramEntityKind::Item)
                .new_entity_title()
                .as_deref(),
            Some("New Item")
        );
        assert_eq!(
            EditorTab::Entity(ProgramEntityKind::SearchArea)
                .new_entity_title()
                .as_deref(),
            Some("New Search Area")
        );
        assert_eq!(
            EditorTab::Entity(ProgramEntityKind::OverlayButton)
                .new_entity_title()
                .as_deref(),
            Some("New Overlay Button")
        );
        assert!(EditorTab::ScreenCap.new_entity_title().is_none());
        assert!(EditorTab::MatchCheck.new_entity_title().is_none());
    }

    #[test]
    fn screen_cap_and_match_check_are_desktop_only() {
        assert!(EditorTab::ScreenCap.is_desktop_only());
        assert!(EditorTab::MatchCheck.is_desktop_only());
        assert!(!EditorTab::Entity(ProgramEntityKind::Item).is_desktop_only());
        assert!(!EditorTab::Entity(ProgramEntityKind::OverlayButton).is_desktop_only());
    }
}
