//! The Data Editor's lists: the programs, and what the selected one holds of
//! the tab's kind, with their searches and orders.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    ordered_catalog_items, CatalogItemSort, EntityKind, EntityName, EntityRef, ItemRef,
    ItemSortInfo, ItemTarget, ListSort, Program, ProgramEntityKind, Resolution, TagName, WireEnum,
};
use sqyre_persist::UiSettings;
use sqyre_ports::RgbaIcon;
use sqyre_theme::Parts;
use sqyre_ui::{name_matches, Path, ProblemMark, RefOption, Segment};

use super::entities::entities_of;
use super::{ProgramId, Selection};
use crate::catalog::{
    item_icon_option, place_named, program_icon_option, shown_programs, suggestions,
};
use crate::core::Core;
use crate::placement::ui_scale;
use crate::settings::palette;
use crate::view::data::{
    program_path, DataEntityRow, DataSelection, DataTab, ProgramListRow, ProgramListView,
};

/// The lists. Which tab shows and what is selected is told to them.
pub(super) struct Lists {
    open: Open,
    program_query: String,
    program_sort: ListSort,
    /// The search and order of each tab's list, at `DataTab::entity_index`.
    entity_queries: [String; 7],
    entity_sorts: [ListSort; 7],
    /// The items' order, which the settings keep.
    items_sort: CatalogItemSort,
    /// What the overlay buttons' faces are drawn in.
    colors: Parts,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    /// Filtered and ordered, the programs that do not load last.
    programs: Vec<ProgramListRow>,
    /// The names of all that the list could show, for the search to suggest.
    program_names: Vec<String>,
    /// Those names as icon-only suggestions.
    program_suggestions: Vec<RefOption>,
    entities: Vec<DataEntityRow>,
    /// The names of all that the tab could list.
    entity_names: Vec<String>,
    /// Those names as the search suggests them.
    entity_suggestions: Vec<RefOption>,
    /// How much Programs lists, and how much of the selected program each
    /// entity tab lists; none of those without one. Tools have none.
    tab_counts: Vec<(DataTab, usize)>,
    /// The entity row under the pointer.
    hovered: Option<Path>,
    /// The generation of the problems the rows are marked with, once they
    /// are.
    marked: Option<u64>,
}

/// The lists as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) programs: ProgramListView<'a>,
    pub(crate) entities: &'a [DataEntityRow],
    pub(crate) hovered: &'a mut Option<Path>,
    pub(crate) suggestions: &'a [RefOption],
    pub(crate) query: &'a mut String,
    pub(crate) sort: &'a mut dyn WireEnum,
}

/// The resolution bucket the Data Editor lists points and search
/// areas in: the one recorded at the primary resolution when the
/// program has it, else the first (map order) — the executor's
/// placement pick, so the editor shows what a run would place.
pub(crate) fn active_bucket(program: &Program, primary: Option<Resolution>) -> Option<Resolution> {
    match primary {
        Some(resolution) if program.coordinates.contains_key(&resolution) => Some(resolution),
        Some(_) | None => program.coordinates.keys().next().copied(),
    }
}

/// How many entities of `program` `tab` lists, whatever its search; none
/// on Programs, which lists the programs themselves.
fn tab_count(program: &Program, tab: DataTab, primary: Option<Resolution>) -> Option<usize> {
    let bucket = active_bucket(program, primary);
    let kind = tab.entity_kind()?;
    Some(entities_of(program, kind, bucket).len())
}

impl Lists {
    /// Whether the program list shows program `id`.
    pub(super) fn shows_program(&self, id: ProgramId) -> bool {
        self.open
            .programs
            .iter()
            .any(|row| matches!(row, ProgramListRow::Loaded { id: of, .. } if *of == id))
    }

    /// Drop the program search, so a row it hid can show. Returns whether
    /// there was one.
    pub(super) fn clear_program_search(&mut self) -> bool {
        !std::mem::take(&mut self.program_query).is_empty()
    }

    /// Whether the entity list shows `path`.
    pub(super) fn shows_entity(&self, path: &Path) -> bool {
        self.open.entities.iter().any(|row| row.path == *path)
    }

    /// Drop `tab`'s entity search, so a row it hid can show.
    pub(super) fn clear_entity_search(&mut self, tab: DataTab) {
        if let Some(index) = tab.entity_index() {
            self.entity_queries[index].clear();
        }
    }

    pub(super) fn new(ui: &UiSettings) -> Self {
        Self {
            open: Open::default(),
            program_query: String::new(),
            program_sort: ListSort::default(),
            entity_queries: Default::default(),
            entity_sorts: Default::default(),
            items_sort: ui.data_editor_items_sort.effective(),
            colors: palette(ui).parts,
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self) {
        self.open = Open::default();
    }

    /// Take the items' order and the colours from the settings. Returns
    /// whether either is another.
    pub(super) fn follow_settings(&mut self, ui: &UiSettings) -> bool {
        let saved = ui.data_editor_items_sort.effective();
        let sorted = std::mem::replace(&mut self.items_sort, saved) != saved;
        let colors = palette(ui).parts;
        std::mem::replace(&mut self.colors, colors) != colors || sorted
    }

    /// Put the items' order into the settings, when a search changed it.
    pub(super) fn keep_sort(&self, ui: &mut UiSettings) {
        ui.data_editor_items_sort.keep(self.items_sort);
    }

    /// The program in row `index`, when it is one that does not load: it
    /// has no identity, only its name.
    pub(super) fn broken_at(
        &self,
        index: usize,
    ) -> Option<EntityName<sqyre_domain::kind::Program>> {
        match self.open.programs.get(index)? {
            ProgramListRow::Broken { name, .. } => Some(EntityName::new(name.clone())),
            ProgramListRow::Loaded { .. } => None,
        }
    }

    /// The entity under the pointer.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(super) fn hovered(&self) -> Option<DataSelection> {
        let row = self.open.hovered.as_ref()?;
        DataSelection::at(*row.segments().last()?)
    }

    /// Rebuild the program list's display rows: loaded programs in
    /// name order (reversed when Z–A), filtered by the query, then
    /// the programs that do not load in name order.
    pub(super) fn rebuild_programs(
        &mut self,
        core: &Core,
        tab: DataTab,
        selected: Option<ProgramId>,
    ) {
        let descending = self.program_sort == ListSort::Descending;
        let library = core.library.handle.library();
        let searching = !self.program_query.trim().is_empty();
        // A search finds any program, and the selected one stays.
        let all = searching || core.settings.value.ui.show_empty_program_headers;
        let primary = core.library.primary;
        let names = shown_programs(library).map(|(_, name, _)| name.as_str());
        let broken = library.broken_programs().iter();
        let broken = broken.map(|b| b.name().as_str());
        self.open.program_names = suggestions(names.chain(broken));
        let icons = &core.library.program_icons;
        self.open.program_suggestions = self
            .open
            .program_names
            .iter()
            .map(|name| program_icon_option(name, icons))
            .collect();
        let mut loaded: Vec<ProgramListRow> = shown_programs(library)
            .filter(|(_, name, _)| !searching || name_matches(&self.program_query, name.as_str()))
            .map(|(id, name, program)| (id, name, tab_count(program, tab, primary)))
            .filter(|(id, _, count)| all || selected == Some(*id) || *count != Some(0))
            .map(|(id, name, count)| ProgramListRow::Loaded {
                id,
                name: name.as_str().to_string(),
                count,
                problem: None,
            })
            .collect();
        if descending {
            loaded.reverse();
        }
        let mut broken: Vec<(String, String)> = library
            .broken_programs()
            .iter()
            .map(|b| (b.name().as_str().to_string(), b.error().to_string()))
            .filter(|(name, _)| !searching || name_matches(&self.program_query, name))
            .collect();
        broken.sort();
        let first_broken = loaded.len();
        loaded.extend(broken.into_iter().enumerate().map(|(at, (name, error))| {
            ProgramListRow::Broken {
                name,
                problem: ProblemMark::error(
                    Path::root().child(Segment::Index(first_broken + at)),
                    &error,
                ),
            }
        }));
        self.open.programs = loaded;
        self.mark_again();
    }

    /// Have the next check mark the rows: new ones come without marks.
    fn mark_again(&mut self) {
        self.open.marked = None;
    }

    /// Rebuild the active tab's entity rows from the selected
    /// program: filtered by the tab's query, ordered by its sort
    /// (items by the persisted catalog order). Points and search
    /// areas list in the active bucket only.
    pub(super) fn rebuild_entities(
        &mut self,
        core: &Core,
        tab: DataTab,
        selected: Option<ProgramId>,
    ) {
        self.clear_entities();
        self.mark_again();
        let library = core.library.handle.library();
        let program = selected.and_then(|id| Some((id, library.programs().by_id(id)?)));
        let programs = shown_programs(library).count() + library.broken_programs().len();
        let mut counted = vec![(DataTab::Programs, programs)];
        if let Some((_, (_, program))) = program {
            let tabs = DataTab::ALL.iter().copied().filter(|tab| !tab.is_tool());
            counted.extend(tabs.filter_map(|tab| {
                tab_count(program, tab, core.library.primary).map(|count| (tab, count))
            }));
        }
        self.open.tab_counts = counted;
        let (Some(kind), Some((program_id, (program_name, program)))) =
            (tab.entity_kind(), program)
        else {
            return;
        };
        let index = tab.entity_index().expect("entity tab");
        let query = &self.entity_queries[index];
        let bucket = active_bucket(program, core.library.primary);
        let listed = entities_of(program, kind, bucket);
        self.open.entity_names = suggestions(listed.iter().map(|(_, name)| *name));
        self.open.entity_suggestions = if EntityKind::from(kind).icon_only() {
            listed
                .iter()
                .map(|(entity, name)| {
                    let DataSelection::Item(id) = entity else {
                        return RefOption::new(*name, *name);
                    };
                    item_icon_option(
                        *name,
                        *name,
                        library,
                        &core.library.images,
                        &core.library.program_icons,
                        program_name,
                        *id,
                    )
                })
                .collect()
        } else {
            RefOption::named(&self.open.entity_names)
        };
        let matches = |name: &str| query.trim().is_empty() || name_matches(query, name);
        let face_side = (sqyre_theme::Size::Icon.points() * ui_scale(core)).round() as u32;
        let row = |entity: DataSelection, name: &str| DataEntityRow {
            path: entity.path(program_id),
            label: name.to_string(),
            problem: None,
            place: place_named(kind, program_name, name),
            icon: button_face(program, entity, face_side, &self.colors),
        };
        self.open.entities = match kind {
            ProgramEntityKind::Item => {
                let (rows, infos): (Vec<DataEntityRow>, Vec<ItemSortInfo>) = program
                    .items
                    .entries()
                    .filter(|(_, name, _)| matches(name.as_str()))
                    .map(|(id, name, item)| {
                        let target = ItemRef::Item(ItemTarget {
                            item: EntityRef {
                                program: program_name.clone(),
                                name: name.clone(),
                            },
                            variant: None,
                        });
                        (
                            row(DataSelection::Item(id), name.as_str()),
                            ItemSortInfo::new(target, Some(item)),
                        )
                    })
                    .unzip();
                let ui = &core.settings.value.ui;
                let priority = ui.data_editor_items_tag_priority.iter();
                let priority: Vec<TagName> = priority.map(TagName::new).collect();
                ordered_catalog_items(&infos, self.items_sort, &priority)
                    .into_iter()
                    .map(|i| rows[i].clone())
                    .collect()
            }
            ProgramEntityKind::Point
            | ProgramEntityKind::SearchArea
            | ProgramEntityKind::MousePath
            | ProgramEntityKind::Mask
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => {
                let mut listed = listed;
                listed.retain(|(_, name)| matches(name));
                if self.entity_sorts[index] == ListSort::Descending {
                    listed.reverse();
                }
                let listed = listed.into_iter();
                listed.map(|(entity, name)| row(entity, name)).collect()
            }
        };
    }

    pub(super) fn clear_entities(&mut self) {
        self.open.entities.clear();
        self.open.entity_names.clear();
        self.open.entity_suggestions.clear();
    }

    /// Mark each row with the problems at it or below it (I17), when they
    /// changed.
    pub(super) fn mark_problems(&mut self, core: &Core, tab: DataTab) {
        let problems = core.report.problems.lock();
        let now = Some(problems.generation());
        if self.open.marked == now {
            return;
        }
        self.open.marked = now;
        let within = |path: &Path| {
            let all = problems.iter();
            ProblemMark::of(all.filter(|problem| problem.scope.is_within(path)))
        };
        // An item is a cell of a grid, which has no marks.
        if tab.entity_kind() != Some(ProgramEntityKind::Item) {
            for row in &mut self.open.entities {
                row.problem = within(&row.path);
            }
        }
        for row in &mut self.open.programs {
            if let ProgramListRow::Loaded { id, problem, .. } = row {
                *problem = within(&program_path(*id));
            }
        }
    }

    pub(super) fn view<'a>(&'a mut self, tab: DataTab, selection: &'a Selection) -> Shown<'a> {
        let at = tab.entity_index().unwrap_or(0);
        let sort: &mut dyn WireEnum = match tab {
            DataTab::Items | DataTab::MatchCheck => &mut self.items_sort,
            // Programs lists no entities, so nothing shows its order.
            DataTab::Programs
            | DataTab::Points
            | DataTab::SearchAreas
            | DataTab::MousePaths
            | DataTab::Masks
            | DataTab::Atlases
            | DataTab::OverlayButtons
            | DataTab::ScreenCap => &mut self.entity_sorts[at],
        };
        Shown {
            programs: ProgramListView {
                programs: &self.open.programs,
                selected: selection.program,
                selected_broken: selection.broken.as_ref().map(EntityName::as_str),
                suggestions: &self.open.program_suggestions,
                query: &mut self.program_query,
                sort: &mut self.program_sort,
                tab,
                tab_counts: &self.open.tab_counts,
            },
            entities: &self.open.entities,
            hovered: &mut self.open.hovered,
            suggestions: &self.open.entity_suggestions,
            query: &mut self.entity_queries[at],
            sort,
        }
    }
}

/// An overlay button's face at `side` pixels, for its row to lead with
/// (`lists.md`); none for any other entity.
fn button_face(
    program: &Program,
    entity: DataSelection,
    side: u32,
    colors: &Parts,
) -> Option<RgbaIcon> {
    match entity {
        DataSelection::OverlayButton(id) => {
            let (_, button) = program.overlay_buttons.by_id(id)?;
            Some(sqyre_overlay::button_icon(button, side, colors))
        }
        DataSelection::Item(_)
        | DataSelection::Point(_)
        | DataSelection::SearchArea(_)
        | DataSelection::MousePath(_)
        | DataSelection::Mask(_)
        | DataSelection::Atlas(_) => None,
    }
}
