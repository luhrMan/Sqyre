//! The Data Editor lists: program and entity rows, and what is selected.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, ProgramEntityKind, Resolution};
use sqyre_ui::{name_matches, Path, ProblemMark, Segment, SortDir};

use crate::data::entities::{data_target_at, entities_of, DataTarget};
use crate::view::data::{program_path, DataEntityRow, DataSelection, DataTab, ProgramListRow};
use crate::SqyreApp;

/// The resolution bucket the Data Editor lists points and search
/// areas in: the one recorded at the primary resolution when the
/// program has it, else the first (map order) — the executor's
/// placement pick, so the editor shows what a run would place.
pub(crate) fn active_bucket(
    program: &sqyre_domain::Program,
    primary: Option<Resolution>,
) -> Option<Resolution> {
    match primary {
        Some(resolution) if program.coordinates.contains_key(&resolution) => Some(resolution),
        _ => program.coordinates.keys().next().copied(),
    }
}

/// Whether `program` has anything `tab` lists; Programs lists every one.
fn tab_holds(program: &sqyre_domain::Program, tab: DataTab, primary: Option<Resolution>) -> bool {
    let bucket = active_bucket(program, primary);
    tab.entity_kind()
        .is_none_or(|kind| !entities_of(program, kind, bucket).is_empty())
}

impl SqyreApp {
    /// The path the data draft is commanded and reported at.
    pub(crate) fn data_scope(&self) -> Path {
        match (self.selected_program, self.selected_data) {
            (Some(program), Some(selection)) => selection.path(program),
            (Some(program), None) => program_path(program),
            _ => Path::root(),
        }
    }

    /// Select a Data Editor program, entity or variant by its
    /// identity path. Returns whether `path` was one.
    pub(crate) fn select_data_path(&mut self, path: &Path) -> bool {
        let program_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Program(id) => Some(*id),
            _ => None,
        });
        let last = path.segments().last().copied();
        let entity = last.and_then(DataSelection::at);
        if let Some(selection) = entity {
            let Some(program_id) = program_id.or(self.selected_program) else {
                return true;
            };
            let changed =
                self.selected_data != Some(selection) || self.selected_program != Some(program_id);
            self.selected_program = Some(program_id);
            self.selected_broken_program = None;
            self.selected_data = Some(selection);
            if !self.data_tab.lists(selection) {
                self.data_tab = selection.tab();
            }
            if changed {
                self.selected_variant = None;
                self.data_bucket = {
                    let library = self.core.library.handle.library();
                    library
                        .programs()
                        .by_id(program_id)
                        .and_then(|(_, program)| active_bucket(program, self.primary_resolution))
                };
                self.recompute_program_rows();
                self.recompute_data_rows();
            }
            return true;
        }
        match last {
            Some(Segment::Variant(_)) => {
                if let Some(DataTarget::Variant(program, item, variant)) = data_target_at(path) {
                    let item = DataSelection::Item(item);
                    self.selected_program = Some(program);
                    self.selected_broken_program = None;
                    self.selected_data = Some(item);
                    if !self.data_tab.lists(item) {
                        self.data_tab = DataTab::Items;
                    }
                    self.selected_variant = Some(variant);
                }
                true
            }
            Some(Segment::Program(id)) => {
                if self.selected_program != Some(id) || self.selected_broken_program.is_some() {
                    let program = self.core.library.handle.library().programs().by_id(id);
                    let bucket = program
                        .and_then(|(_, program)| active_bucket(program, self.primary_resolution));
                    self.selected_program = Some(id);
                    self.selected_broken_program = None;
                    self.selected_data = None;
                    self.selected_variant = None;
                    self.data_bucket = bucket;
                    self.recompute_program_rows();
                    self.recompute_data_rows();
                }
                true
            }
            _ => false,
        }
    }

    /// Rebuild the program list's display rows: loaded programs in
    /// name order (reversed when Z–A), filtered by the query, then
    /// the programs that do not load in name order.
    pub(crate) fn recompute_program_rows(&mut self) {
        let descending = self.program_sort == SortDir::Descending;
        let library = self.core.library.handle.library();
        let searching = !self.program_query.trim().is_empty();
        // A search finds any program, and the selected one stays.
        let all = searching || self.core.settings.value.ui.show_empty_program_headers;
        let holds = |id: EntityId<kind::Program>| {
            let program = library.programs().by_id(id);
            program.is_some_and(|(_, p)| tab_holds(p, self.data_tab, self.primary_resolution))
        };
        let mut loaded: Vec<ProgramListRow> = self
            .program_names
            .iter()
            .filter(|(_, name)| !searching || name_matches(&self.program_query, name))
            .filter(|(id, _)| all || self.selected_program == Some(*id) || holds(*id))
            .map(|(id, name)| ProgramListRow::Loaded {
                id: *id,
                name: name.clone(),
                problem: None,
            })
            .collect();
        if descending {
            loaded.reverse();
        }
        let mut broken: Vec<(String, String)> = self
            .core
            .library
            .handle
            .library()
            .broken_programs()
            .iter()
            .map(|b| (b.name().as_str().to_string(), b.error().to_string()))
            .filter(|(name, _)| {
                self.program_query.trim().is_empty() || name_matches(&self.program_query, name)
            })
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
        self.program_rows = loaded;
        // The new rows take their problem marks from the next check.
        self.problem_gen = u64::MAX;
    }

    /// Rebuild the active tab's entity rows from the selected
    /// program: filtered by the tab's query, ordered by its sort
    /// (items by the persisted catalog order). Points and search
    /// areas list in the active bucket only.
    pub(crate) fn recompute_data_rows(&mut self) {
        self.data_rows = Vec::new();
        let Some(kind) = self.data_tab.entity_kind() else {
            return;
        };
        let Some(program_id) = self.selected_program else {
            return;
        };
        let index = self.data_tab.entity_index().expect("entity tab");
        let query = self.entity_queries[index].clone();
        let library = self.core.library.handle.library().clone();
        let Some((_, program)) = library.programs().by_id(program_id) else {
            return;
        };
        let matches = |name: &str| query.trim().is_empty() || name_matches(&query, name);
        let row = |entity: DataSelection, name: &str| DataEntityRow {
            path: entity.path(program_id),
            label: name.to_string(),
            problem: None,
        };
        self.data_rows = match kind {
            ProgramEntityKind::Item => {
                struct Row {
                    id: EntityId<kind::Item>,
                    name: String,
                    footprint: u64,
                    tags: Vec<sqyre_domain::TagName>,
                }
                let mut items: Vec<Row> = program
                    .items
                    .entries()
                    .filter(|(_, name, _)| matches(name.as_str()))
                    .map(|(id, name, item)| Row {
                        id,
                        name: name.as_str().to_string(),
                        footprint: u64::from(item.rows.get()) * u64::from(item.cols.get()),
                        tags: item.tags.clone(),
                    })
                    .collect();
                let effective = self
                    .core
                    .settings
                    .value
                    .ui
                    .data_editor_items_sort
                    .effective();
                let priority: Vec<sqyre_domain::TagKey> = self
                    .core
                    .settings
                    .value
                    .ui
                    .data_editor_items_tag_priority
                    .iter()
                    .map(|word| sqyre_domain::TagName::new(word).key().clone())
                    .collect();
                match effective {
                    sqyre_domain::CatalogItemSort::NameAsc => {}
                    sqyre_domain::CatalogItemSort::NameDesc => items.reverse(),
                    sqyre_domain::CatalogItemSort::FootprintLarge => {
                        items.sort_by(|a, b| {
                            b.footprint
                                .cmp(&a.footprint)
                                .then_with(|| a.name.cmp(&b.name))
                        });
                    }
                    sqyre_domain::CatalogItemSort::FootprintSmall => {
                        items.sort_by(|a, b| {
                            a.footprint
                                .cmp(&b.footprint)
                                .then_with(|| a.name.cmp(&b.name))
                        });
                    }
                    sqyre_domain::CatalogItemSort::Tags => {
                        let rank = |row: &Row| {
                            row.tags
                                .iter()
                                .filter_map(|tag| priority.iter().position(|key| key == tag.key()))
                                .min()
                                .unwrap_or(usize::MAX)
                        };
                        items.sort_by(|a, b| {
                            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
                        });
                    }
                }
                let items = items.iter();
                items
                    .map(|item| row(DataSelection::Item(item.id), &item.name))
                    .collect()
            }
            _ => {
                let mut listed = entities_of(program, kind, self.data_bucket);
                listed.retain(|(_, name)| matches(name));
                if self.entity_sorts[index] == SortDir::Descending {
                    listed.reverse();
                }
                let listed = listed.into_iter();
                listed.map(|(entity, name)| row(entity, name)).collect()
            }
        };
    }
}
