//! The Data Editor's lists: the programs, and what the selected one holds of
//! the tab's kind, with their searches and orders.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    ordered_catalog_items, CatalogItemSort, EntityName, EntityRef, ItemRef, ItemSortInfo,
    ItemTarget, Program, ProgramEntityKind, Resolution, TagName,
};
use sqyre_persist::{Retained, UiSettings};
use sqyre_ui::{name_matches, Path, Problem, ProblemMark, SortDir};

use super::entities::entities_of;
use super::{ProgramId, Selection};
use crate::catalog::{place_named, suggestions};
use crate::core::{Core, MarkedFrom};
use crate::view::data::{
    program_path, DataEntityRow, DataSelection, DataTab, ProgramListRow, ProgramListView,
};

/// The lists. Which tab shows and what is selected is told to them.
pub(super) struct Lists {
    open: Open,
    program_query: String,
    program_sort: SortDir,
    /// The search and order of each tab's list, at `DataTab::entity_index`.
    entity_queries: [String; 6],
    entity_sorts: [SortDir; 6],
    /// The items' order while it is by name, which the settings keep.
    items_sort: SortDir,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    /// Filtered and ordered, the programs that do not load last.
    programs: Vec<ProgramListRow>,
    /// Every program's name, for the search to suggest.
    program_names: Vec<String>,
    entities: Vec<DataEntityRow>,
    /// The names of all that the tab could list.
    entity_names: Vec<String>,
    /// The entity row under the pointer.
    hovered: Option<Path>,
    /// What the marks of the rows are from, once they have any.
    marked: Option<MarkedFrom>,
}

/// The lists as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) programs: ProgramListView<'a>,
    pub(crate) entities: &'a [DataEntityRow],
    pub(crate) hovered: &'a mut Option<Path>,
    pub(crate) names: &'a [String],
    pub(crate) query: &'a mut String,
    pub(crate) sort: Option<&'a mut SortDir>,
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

/// The item list's saved order, when it is one by name.
fn saved_name_order(ui: &UiSettings) -> Option<SortDir> {
    match ui.data_editor_items_sort.effective() {
        CatalogItemSort::NameAsc => Some(SortDir::Ascending),
        CatalogItemSort::NameDesc => Some(SortDir::Descending),
        CatalogItemSort::FootprintLarge
        | CatalogItemSort::FootprintSmall
        | CatalogItemSort::Tags => None,
    }
}

impl Lists {
    pub(super) fn new(ui: &UiSettings) -> Self {
        Self {
            open: Open::default(),
            program_query: String::new(),
            program_sort: SortDir::default(),
            entity_queries: Default::default(),
            entity_sorts: Default::default(),
            items_sort: saved_name_order(ui).unwrap_or_default(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self) {
        self.open = Open::default();
    }

    /// Take the items' order from other settings.
    pub(super) fn follow_settings(&mut self, ui: &UiSettings) {
        self.items_sort = saved_name_order(ui).unwrap_or_default();
    }

    /// Put the items' order into the settings, when `tab` lists them: the
    /// search row's toggle changes only the list's own. An order that is
    /// not by name has no toggle, and stays.
    pub(super) fn keep_sort(&self, ui: &mut UiSettings, tab: DataTab) {
        let items = tab.entity_kind() == Some(ProgramEntityKind::Item);
        if items && saved_name_order(ui).is_some() {
            ui.data_editor_items_sort = Retained::Known(match self.items_sort {
                SortDir::Ascending => CatalogItemSort::NameAsc,
                SortDir::Descending => CatalogItemSort::NameDesc,
            });
        }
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
        let descending = self.program_sort == SortDir::Descending;
        let library = core.library.handle.library();
        let searching = !self.program_query.trim().is_empty();
        // A search finds any program, and the selected one stays.
        let all = searching || core.settings.value.ui.show_empty_program_headers;
        let primary = core.library.primary;
        let programs = library.programs();
        let names = programs.entries().map(|(_, name, _)| name.as_str());
        let broken = library.broken_programs().iter();
        let broken = broken.map(|b| b.name().as_str());
        self.open.program_names = suggestions(names.chain(broken));
        let mut loaded: Vec<ProgramListRow> = programs
            .entries()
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
        loaded.extend(
            broken
                .into_iter()
                .map(|(name, error)| ProgramListRow::Broken {
                    name,
                    problem: ProblemMark::error(&error),
                }),
        );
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
        let (Some(kind), Some(program_id)) = (tab.entity_kind(), selected) else {
            return;
        };
        let index = tab.entity_index().expect("entity tab");
        let query = &self.entity_queries[index];
        let library = core.library.handle.library();
        let Some((program_name, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let bucket = active_bucket(program, core.library.primary);
        let listed = entities_of(program, kind, bucket);
        self.open.entity_names = suggestions(listed.iter().map(|(_, name)| *name));
        let matches = |name: &str| query.trim().is_empty() || name_matches(query, name);
        let row = |entity: DataSelection, name: &str| DataEntityRow {
            path: entity.path(program_id),
            label: name.to_string(),
            problem: None,
            place: place_named(kind, program_name, name),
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
                ordered_catalog_items(&infos, ui.data_editor_items_sort.effective(), &priority)
                    .into_iter()
                    .map(|i| rows[i].clone())
                    .collect()
            }
            ProgramEntityKind::Point
            | ProgramEntityKind::SearchArea
            | ProgramEntityKind::Mask
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => {
                let mut listed = listed;
                listed.retain(|(_, name)| matches(name));
                if self.entity_sorts[index] == SortDir::Descending {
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
    }

    /// Mark each row with the problems at it or below it that nothing nearer
    /// to them marks (I17), when they changed: neither a field on show nor,
    /// for a program, one of the rows of `tab`.
    pub(super) fn mark_problems(&mut self, core: &Core, tab: DataTab) {
        let problems = core.report.problems.lock();
        let now = Some(MarkedFrom::now(core, &problems));
        if self.open.marked == now {
            return;
        }
        self.open.marked = now;
        let mut left: Vec<&Problem> = problems
            .iter()
            .filter(|problem| !core.cx.is_field_marked(&problem.scope))
            .collect();
        let mut take = |path: &Path| {
            let at = |problem: &&Problem| problem.scope.is_within(path);
            let (here, others) = left.iter().copied().partition(at);
            left = others;
            let here: Vec<&Problem> = here;
            ProblemMark::of(here)
        };
        // An item is a cell of a grid, which has no marks.
        if tab.entity_kind() != Some(ProgramEntityKind::Item) {
            for row in &mut self.open.entities {
                row.problem = take(&row.path);
            }
        }
        for row in &mut self.open.programs {
            if let ProgramListRow::Loaded { id, problem, .. } = row {
                *problem = take(&program_path(*id));
            }
        }
    }

    pub(super) fn view<'a>(
        &'a mut self,
        tab: DataTab,
        selection: &'a Selection,
        ui: &UiSettings,
    ) -> Shown<'a> {
        let at = tab.entity_index().unwrap_or(0);
        let sort = match tab {
            DataTab::Programs => None,
            DataTab::Items | DataTab::MatchCheck => {
                saved_name_order(ui).map(|_| &mut self.items_sort)
            }
            DataTab::Points
            | DataTab::SearchAreas
            | DataTab::Masks
            | DataTab::Atlases
            | DataTab::OverlayButtons
            | DataTab::ScreenCap => Some(&mut self.entity_sorts[at]),
        };
        Shown {
            programs: ProgramListView {
                programs: &self.open.programs,
                selected: selection.program,
                selected_broken: selection.broken.as_ref().map(EntityName::as_str),
                names: &self.open.program_names,
                query: &mut self.program_query,
                sort: &mut self.program_sort,
                tab,
            },
            entities: &self.open.entities,
            hovered: &mut self.open.hovered,
            names: &self.open.entity_names,
            query: &mut self.entity_queries[at],
            sort,
        }
    }
}
