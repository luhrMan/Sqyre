//! The command palette: its entries, its query and its picks.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::{kind, EntityId};
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, ButtonIcon, Command, PaletteRowView, Path, Segment,
};

use crate::catalog::item_icon;
use crate::data::entities::selection_name;
use crate::data::lists::active_bucket;
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::macros::{MacroCenterKind, TreePopup};
use crate::view::PageKind;
use crate::SqyreApp;

/// What a command-palette entry does when picked (shell.md:
/// the shell's commands, and with a query also jumps to macros
/// and program entities; listed A–Z, ranking nothing).
#[derive(Clone)]
pub(crate) enum PaletteAction {
    Page(PageKind),
    DataTab(DataTab),
    MacroView(MacroCenterKind),
    NewMacro,
    NewProgram,
    NewEntity(DataTab),
    OpenAddAction,
    AddAction(sqyre_domain::ActionType),
    Macro(EntityId<kind::Macro>),
    Program(EntityId<kind::Program>),
    DataEntity(Path),
}

/// One palette entry before filtering: commands (always offered,
/// the mutating ones omitted while a macro runs) and, with a
/// query, jumps.
pub(crate) struct PaletteEntry {
    pub(crate) label: String,
    pub(crate) hint: String,
    pub(crate) icon: ButtonIcon,
    /// The saved icon of the item this entry names, or else of the
    /// program it names or reaches into.
    pub(crate) saved_icon: Option<Arc<[u8]>>,
    pub(crate) action: PaletteAction,
    pub(crate) jump: bool,
}

impl SqyreApp {
    /// Rebuild the palette's entries from the library and the
    /// run state (page-shell): on a commit, at launch and when a
    /// run ends — never per frame.
    pub(crate) fn rebuild_palette(&mut self) {
        let library = self.core.library.handle.library().clone();
        let running = self.running.is_some();
        let mut entries: Vec<PaletteEntry> = Vec::new();
        let mut push = |label: String, hint: &str, icon: ButtonIcon, action: PaletteAction| {
            entries.push(PaletteEntry {
                label,
                hint: hint.to_string(),
                icon,
                saved_icon: None,
                action,
                jump: false,
            });
        };
        for page in PageKind::LANDED {
            push(
                format!("Open {}", page.label()),
                "Go to",
                page.icon(),
                PaletteAction::Page(*page),
            );
        }
        for tab in DataTab::ALL {
            push(
                format!("Open {}", tab.label()),
                "Go to",
                tab.icon(),
                PaletteAction::DataTab(*tab),
            );
        }
        for view in [
            MacroCenterKind::Variables,
            MacroCenterKind::AiBuilder,
            MacroCenterKind::YamlBuilder,
        ] {
            push(
                format!("Open {}", view.label()),
                "Go to",
                view.icon(),
                PaletteAction::MacroView(view),
            );
        }
        if !running {
            push(
                "New Macro".into(),
                "New",
                ButtonIcon::Glyph(glyph::PLUS),
                PaletteAction::NewMacro,
            );
            push(
                "New Program".into(),
                "New",
                ButtonIcon::Glyph(glyph::PLUS),
                PaletteAction::NewProgram,
            );
            for tab in DataTab::ALL.iter().filter(|tab| !tab.is_tool()) {
                if let Some(kind) = tab.entity_kind() {
                    push(
                        format!("New {}", kind.spec().title),
                        "New",
                        ButtonIcon::Glyph(glyph::PLUS),
                        PaletteAction::NewEntity(*tab),
                    );
                }
            }
            if self.selected_macro.is_some() {
                push(
                    "Add Action".into(),
                    "Action",
                    ButtonIcon::Glyph(glyph::PLUS),
                    PaletteAction::OpenAddAction,
                );
                for meta in sqyre_domain::action_type_table() {
                    push(
                        format!("Add {}", meta.label),
                        "Action",
                        ButtonIcon::Painted(ActionIconSpec::for_type(meta.action_type)),
                        PaletteAction::AddAction(meta.action_type),
                    );
                }
            }
        }
        let temporary = sqyre_domain::NameKey::of(sqyre_domain::TEMPORARY_PROGRAM);
        for (id, name, _) in library.macros().entries() {
            entries.push(PaletteEntry {
                label: name.as_str().to_string(),
                hint: "Macro".into(),
                icon: ButtonIcon::Glyph(glyph::PLAY),
                saved_icon: None,
                action: PaletteAction::Macro(id),
                jump: true,
            });
        }
        for (program_id, program_name, program) in library.programs().entries() {
            if *program_name.key() == temporary {
                continue;
            }
            let program_icon = self
                .core
                .library
                .program_icons
                .get(program_name.key())
                .cloned();
            entries.push(PaletteEntry {
                label: program_name.as_str().to_string(),
                hint: "Program".into(),
                icon: DataTab::Programs.icon(),
                saved_icon: program_icon.clone(),
                action: PaletteAction::Program(program_id),
                jump: true,
            });
            let mut entity = |tab: DataTab, selection: DataSelection| {
                let icon = match selection {
                    DataSelection::Item(id) => {
                        item_icon(&library, &self.core.library.item_icons, id)
                    }
                    _ => None,
                };
                entries.push(PaletteEntry {
                    label: selection_name(&library, selection).unwrap_or_default(),
                    hint: format!(
                        "{} · {}",
                        tab.entity_kind()
                            .map(|kind| kind.spec().title)
                            .unwrap_or_default(),
                        program_name.as_str()
                    ),
                    icon: tab.icon(),
                    saved_icon: icon.or_else(|| program_icon.clone()),
                    action: PaletteAction::DataEntity(selection.path(program_id)),
                    jump: true,
                });
            };
            for (id, _, _) in program.items.entries() {
                entity(DataTab::Items, DataSelection::Item(id));
            }
            if let Some(bucket) = active_bucket(program, self.primary_resolution)
                .and_then(|resolution| program.coordinates.get(&resolution))
            {
                for (id, _, _) in bucket.points.entries() {
                    entity(DataTab::Points, DataSelection::Point(id));
                }
                for (id, _, _) in bucket.search_areas.entries() {
                    entity(DataTab::SearchAreas, DataSelection::SearchArea(id));
                }
            }
            for (id, _, _) in program.masks.entries() {
                entity(DataTab::Masks, DataSelection::Mask(id));
            }
            for (id, _, _) in program.atlases.entries() {
                entity(DataTab::Atlases, DataSelection::Atlas(id));
            }
            for (id, _, _) in program.overlay_buttons.entries() {
                entity(DataTab::OverlayButtons, DataSelection::OverlayButton(id));
            }
        }
        self.palette_entries = entries;
        self.recompute_palette_rows();
    }

    /// Filter the palette's entries by its query (every list's
    /// filter) and list them A–Z by label, ranking nothing; with
    /// no query, commands only (shell.md, lists.md).
    pub(crate) fn recompute_palette_rows(&mut self) {
        let query = self.palette_query.clone();
        let mut filtered: Vec<usize> = self
            .palette_entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if query.trim().is_empty() {
                    // No query: commands only (shell.md).
                    !entry.jump
                } else {
                    name_matches(&query, &entry.label) || name_matches(&query, &entry.hint)
                }
            })
            .map(|(index, _)| index)
            .collect();
        filtered.sort_by(|&a, &b| {
            self.palette_entries[a]
                .label
                .to_lowercase()
                .cmp(&self.palette_entries[b].label.to_lowercase())
                .then_with(|| {
                    self.palette_entries[a]
                        .label
                        .cmp(&self.palette_entries[b].label)
                })
        });
        self.palette_row_views = filtered
            .iter()
            .map(|&index| {
                let entry = &self.palette_entries[index];
                PaletteRowView {
                    label: entry.label.clone(),
                    hint: entry.hint.clone(),
                    icon: entry.icon.clone(),
                    saved_icon: entry.saved_icon.clone(),
                }
            })
            .collect();
        self.palette_filtered = filtered;
        if self.palette_selected >= self.palette_row_views.len() {
            self.palette_selected = self.palette_row_views.len().saturating_sub(1);
        }
    }

    /// Pick the palette row at display `index`: close the palette
    /// and run its action through the same paths as the toolbar
    /// tab, search-row New and the tree's Add Action button.
    pub(crate) fn apply_palette_pick(&mut self, index: usize) {
        let Some(&entry_index) = self.palette_filtered.get(index) else {
            return;
        };
        let Some(entry) = self.palette_entries.get(entry_index) else {
            return;
        };
        let action = entry.action.clone();
        self.palette_open = false;
        self.palette_query.clear();
        self.palette_selected = 0;
        self.recompute_palette_rows();
        match action {
            PaletteAction::Page(page) => self.select(&page.path()),
            PaletteAction::DataTab(tab) => {
                self.show_page(PageKind::Data);
                self.select(&tab.path());
            }
            PaletteAction::MacroView(view) => {
                self.show_page(PageKind::Macros);
                self.select(&view.path());
            }
            PaletteAction::NewMacro => {
                self.show_page(PageKind::Macros);
                self.run_command(&Path::root(), Command::New);
            }
            PaletteAction::NewProgram => {
                self.show_page(PageKind::Data);
                self.run_command(&Path::root(), Command::New);
            }
            PaletteAction::NewEntity(tab) => {
                self.show_page(PageKind::Data);
                self.data_tab = tab;
                self.run_command(&Path::root().child(Segment::Named("center")), Command::New);
            }
            PaletteAction::OpenAddAction => {
                self.show_page(PageKind::Macros);
                self.macro_view = MacroCenterKind::Tree;
                if self.running.is_none() {
                    self.open_path(&TreePopup::AddAction.path());
                }
            }
            PaletteAction::AddAction(action_type) => {
                self.show_page(PageKind::Macros);
                if self.running.is_none() {
                    self.insert_action(action_type);
                }
            }
            PaletteAction::Macro(id) => {
                self.show_page(PageKind::Macros);
                self.select(&Path::macro_(id));
            }
            PaletteAction::Program(id) => {
                self.show_page(PageKind::Data);
                self.select(&program_path(id));
            }
            PaletteAction::DataEntity(path) => {
                self.show_page(PageKind::Data);
                self.select(&path);
            }
        }
    }
}
