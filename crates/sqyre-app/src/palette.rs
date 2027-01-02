//! The command palette: its entries, its query and its picks.

#[cfg(test)]
mod tests;

use sqyre_domain::{EntityKind, ListSort, ProgramEntityKind};
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, Command, PaletteRowView, Path, Segment, Submenu,
};

use crate::catalog::{item_or_program_icon, place_named, shown_programs};
use crate::core::LibraryData;
use crate::data::entities::entities_of;
use crate::data::lists::active_bucket;
use crate::request::Request;
use crate::view::data::{program_path, DataSelection, DataTab};
use crate::view::macros::{MacroCenterKind, TreePopup, TEMPLATES_ICON};
use crate::view::overlays::PaletteView;
use crate::view::PageKind;

/// The command palette (shell.md): the shell's commands, and with a
/// query also jumps to macros and program entities, listed by name.
#[derive(Default)]
pub(crate) struct Palette {
    open: bool,
    /// Whether the last frame showed it open.
    seen_open: bool,
    query: String,
    sort: ListSort,
    /// The row the keyboard is on.
    selected: usize,
    entries: Vec<Entry>,
    /// The entries the query picks, by index, and their rows.
    filtered: Vec<usize>,
    rows: Vec<PaletteRowView>,
}

/// One palette entry before filtering: commands (always offered,
/// the mutating ones omitted while a macro runs) and, with a
/// query, jumps.
struct Entry {
    row: PaletteRowView,
    /// What picking it does, by the same paths as the toolbar tab, the
    /// search row's New and the tree's Add Action button.
    asks: Vec<Request>,
    jump: bool,
}

/// What the entries depend on besides the library.
pub(crate) struct Offer {
    /// A macro runs, so nothing that changes the library is offered.
    pub(crate) running: bool,
    pub(crate) macro_selected: bool,
}

impl Palette {
    /// Rebuild the entries (page-shell): on a commit, at launch and when a
    /// run ends — never per frame.
    pub(crate) fn rebuild(&mut self, data: &LibraryData, offer: &Offer) {
        let library = data.handle.library();
        let mut entries: Vec<Entry> = Vec::new();
        let mut push = |label: String, hint: &str, icon: ActionIconSpec, asks: Vec<Request>| {
            entries.push(Entry {
                row: PaletteRowView {
                    label,
                    hint: hint.to_string(),
                    icon,
                    saved_icon: None,
                    place: None,
                    icon_only: false,
                },
                asks,
                jump: false,
            });
        };
        for page in PageKind::LANDED {
            push(
                format!("Open {}", page.label()),
                "Go to",
                page.icon(),
                vec![Request::Select(page.path())],
            );
        }
        for tab in DataTab::ALL {
            push(
                format!("Open {}", tab.label()),
                "Go to",
                tab.icon(),
                on(PageKind::Data, [Request::Select(tab.path())]),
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
                on(PageKind::Macros, [Request::Select(view.path())]),
            );
        }
        if !offer.running {
            let new = |page| on(page, [Request::Run(Path::root(), Command::New)]);
            push(
                "New Macro".into(),
                "New",
                ActionIconSpec::Glyph(glyph::PLUS),
                new(PageKind::Macros),
            );
            push(
                "New Macro from a Template".into(),
                "New",
                TEMPLATES_ICON,
                on(
                    PageKind::Macros,
                    [Request::MacroSubmenu(Submenu::Templates)],
                ),
            );
            push(
                "New Program".into(),
                "New",
                ActionIconSpec::Glyph(glyph::PLUS),
                new(PageKind::Data),
            );
            for tab in DataTab::ALL.iter().filter(|tab| !tab.is_tool()) {
                if let Some(kind) = tab.entity_kind() {
                    push(
                        format!("New {}", kind.spec().title),
                        "New",
                        ActionIconSpec::Glyph(glyph::PLUS),
                        on(PageKind::Data, [Request::NewEntity(*tab)]),
                    );
                }
            }
            if offer.macro_selected {
                push(
                    "Add Action".into(),
                    "Action",
                    ActionIconSpec::Glyph(glyph::PLUS),
                    on(
                        PageKind::Macros,
                        [
                            Request::Select(MacroCenterKind::Tree.path()),
                            Request::Open(TreePopup::AddAction.path()),
                        ],
                    ),
                );
                for meta in sqyre_domain::action_type_table() {
                    let add = Path::root().child(Segment::Named(meta.label));
                    push(
                        format!("Add {}", meta.label),
                        "Action",
                        ActionIconSpec::for_type(meta.action_type),
                        on(PageKind::Macros, [Request::Run(add, Command::New)]),
                    );
                }
            }
        }
        for (id, name, _) in library.macros().entries() {
            entries.push(Entry {
                row: PaletteRowView {
                    label: name.as_str().to_string(),
                    hint: "Macro".into(),
                    icon: ActionIconSpec::Glyph(glyph::PLAY),
                    saved_icon: None,
                    place: None,
                    icon_only: false,
                },
                asks: on(PageKind::Macros, [Request::Select(Path::macro_(id))]),
                jump: true,
            });
        }
        for (program_id, program_name, program) in shown_programs(library) {
            let program_icon = data.program_icons.get(program_name.key()).cloned();
            entries.push(Entry {
                row: PaletteRowView {
                    label: program_name.as_str().to_string(),
                    hint: "Program".into(),
                    icon: DataTab::Programs.icon(),
                    saved_icon: program_icon.clone(),
                    place: None,
                    icon_only: EntityKind::Program.icon_only(),
                },
                asks: on(PageKind::Data, [Request::Select(program_path(program_id))]),
                jump: true,
            });
            let bucket = active_bucket(program, data.primary);
            for kind in ProgramEntityKind::ALL {
                for (entity, name) in entities_of(program, kind, bucket) {
                    let icon = match entity {
                        DataSelection::Item(id) => item_or_program_icon(
                            library,
                            &data.images,
                            &data.program_icons,
                            program_name,
                            id,
                        ),
                        DataSelection::Point(_)
                        | DataSelection::SearchArea(_)
                        | DataSelection::MousePath(_)
                        | DataSelection::Mask(_)
                        | DataSelection::Atlas(_)
                        | DataSelection::OverlayButton(_) => program_icon.clone(),
                    };
                    entries.push(Entry {
                        row: PaletteRowView {
                            label: name.to_string(),
                            hint: format!("{} · {program_name}", kind.spec().title),
                            icon: entity.tab().icon(),
                            saved_icon: icon,
                            place: place_named(kind, program_name, name),
                            icon_only: EntityKind::from(kind).icon_only(),
                        },
                        asks: on(PageKind::Data, [Request::Select(entity.path(program_id))]),
                        jump: true,
                    });
                }
            }
        }
        self.entries = entries;
        self.filter();
    }

    /// Filter the entries by the query (every list's
    /// filter) and list them by label, ranking nothing; with
    /// no query, commands only (shell.md, lists.md).
    fn filter(&mut self) {
        let entries = &self.entries;
        let mut found: Vec<(usize, &Entry)> = entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| {
                if self.query.trim().is_empty() {
                    // No query: commands only (shell.md).
                    !entry.jump
                } else {
                    name_matches(&self.query, &entry.row.label)
                        || name_matches(&self.query, &entry.row.hint)
                }
            })
            .collect();
        self.sort.sort(&mut found, |(_, entry)| &entry.row.label);
        self.rows = found.iter().map(|(_, entry)| entry.row.clone()).collect();
        self.filtered = found.into_iter().map(|(index, _)| index).collect();
        if self.selected >= self.rows.len() {
            self.selected = self.rows.len().saturating_sub(1);
        }
    }

    pub(crate) fn open(&mut self) {
        self.open = true;
        self.clear_query();
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
    }

    fn clear_query(&mut self) {
        self.query.clear();
        self.selected = 0;
        self.filter();
    }

    /// Its search changed, or a row was picked: what the pick asks for.
    pub(crate) fn edited(&mut self, path: &Path) -> Vec<Request> {
        if path.has_field("search") {
            self.selected = 0;
            self.filter();
            return Vec::new();
        }
        path.last_index()
            .map_or_else(Vec::new, |index| self.pick(index))
    }

    /// Pick the row at display `index`, which closes the palette.
    fn pick(&mut self, index: usize) -> Vec<Request> {
        let picked = self.filtered.get(index);
        let Some(entry) = picked.and_then(|&entry| self.entries.get(entry)) else {
            return Vec::new();
        };
        let asks = entry.asks.clone();
        self.close();
        self.clear_query();
        asks
    }

    /// The palette for this frame, while it is open.
    pub(crate) fn view(&mut self) -> Option<PaletteView<'_>> {
        let appeared = self.open && !self.seen_open;
        self.seen_open = self.open;
        self.open.then_some(PaletteView {
            appeared,
            query: &mut self.query,
            sort: &mut self.sort,
            rows: &self.rows,
            selected: &mut self.selected,
        })
    }
}

/// `page`, then what to do on it.
fn on<const N: usize>(page: PageKind, then: [Request; N]) -> Vec<Request> {
    std::iter::once(Request::ShowPage(page))
        .chain(then)
        .collect()
}
