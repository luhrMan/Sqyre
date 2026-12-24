//! The Data Editor lists: program and entity rows, and what is selected.

#[cfg(test)]
mod tests;

use sqyre_domain::{kind, EntityId, ProgramEntityKind, Resolution};
use sqyre_ui::{name_matches, Path, Segment, SortDir};

use crate::data::entities::selection_name;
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
    let recorded = active_bucket(program, primary).and_then(|at| program.coordinates.get(&at));
    match tab.entity_kind() {
        None => true,
        Some(ProgramEntityKind::Item) => program.items.iter().next().is_some(),
        Some(ProgramEntityKind::Point) => {
            recorded.is_some_and(|held| held.points.iter().next().is_some())
        }
        Some(ProgramEntityKind::SearchArea) => {
            recorded.is_some_and(|held| held.search_areas.iter().next().is_some())
        }
        Some(ProgramEntityKind::Mask) => program.masks.iter().next().is_some(),
        Some(ProgramEntityKind::Atlas) => program.atlases.iter().next().is_some(),
        Some(ProgramEntityKind::OverlayButton) => program.overlay_buttons.iter().next().is_some(),
    }
}

/// Whether `selection` still names an entity of `program` (a point
/// or search area in any bucket).
pub(crate) fn selection_exists(program: &sqyre_domain::Program, selection: DataSelection) -> bool {
    match selection {
        DataSelection::Item(id) => program.items.by_id(id).is_some(),
        DataSelection::Point(id) => program
            .coordinates
            .values()
            .any(|c| c.points.by_id(id).is_some()),
        DataSelection::SearchArea(id) => program
            .coordinates
            .values()
            .any(|c| c.search_areas.by_id(id).is_some()),
        DataSelection::Mask(id) => program.masks.by_id(id).is_some(),
        DataSelection::Atlas(id) => program.atlases.by_id(id).is_some(),
        DataSelection::OverlayButton(id) => program.overlay_buttons.by_id(id).is_some(),
    }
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
        let entity = match path.segments().last() {
            Some(Segment::Item(id)) => Some(DataSelection::Item(*id)),
            Some(Segment::Point(id)) => Some(DataSelection::Point(*id)),
            Some(Segment::SearchArea(id)) => Some(DataSelection::SearchArea(*id)),
            Some(Segment::Mask(id)) => Some(DataSelection::Mask(*id)),
            Some(Segment::Atlas(id)) => Some(DataSelection::Atlas(*id)),
            Some(Segment::OverlayButton(id)) => Some(DataSelection::OverlayButton(*id)),
            _ => None,
        };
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
                self.data_draft = None;
                self.selected_variant = None;
                self.renaming_variant = None;
                if let Some(name) = selection_name(self.core.library.handle.library(), selection) {
                    self.data_rename_text = name;
                }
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
        match path.segments().last() {
            Some(Segment::Variant(id)) => {
                let variant_id = *id;
                let item_id = path.segments().iter().find_map(|segment| match segment {
                    Segment::Item(id) => Some(*id),
                    _ => None,
                });
                if let (Some(program_id), Some(item_id)) = (program_id, item_id) {
                    self.selected_program = Some(program_id);
                    self.selected_broken_program = None;
                    let item = DataSelection::Item(item_id);
                    self.selected_data = Some(item);
                    if !self.data_tab.lists(item) {
                        self.data_tab = DataTab::Items;
                    }
                    self.selected_variant = Some(variant_id);
                }
                true
            }
            Some(Segment::Program(id)) => {
                let id = *id;
                if self.selected_program != Some(id) || self.selected_broken_program.is_some() {
                    let (name, bucket) = {
                        let library = self.core.library.handle.library();
                        match library.programs().by_id(id) {
                            Some((name, program)) => (
                                Some(name.as_str().to_string()),
                                active_bucket(program, self.primary_resolution),
                            ),
                            None => (None, None),
                        }
                    };
                    self.selected_program = Some(id);
                    self.selected_broken_program = None;
                    self.selected_data = None;
                    self.data_draft = None;
                    self.selected_variant = None;
                    self.renaming_variant = None;
                    if let Some(name) = name {
                        self.data_rename_text = name;
                    }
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
                problem: false,
            })
            .collect();
        if descending {
            loaded.reverse();
        }
        let mut broken: Vec<String> = self
            .core
            .library
            .handle
            .library()
            .broken_programs()
            .iter()
            .map(|b| b.name().as_str().to_string())
            .filter(|name| {
                self.program_query.trim().is_empty() || name_matches(&self.program_query, name)
            })
            .collect();
        broken.sort();
        loaded.extend(
            broken
                .into_iter()
                .map(|name| ProgramListRow::Broken { name }),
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
        let mut rows: Vec<DataEntityRow> = Vec::new();
        let path_of = |segment: Segment| program_path(program_id).child(segment);
        match kind {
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
                rows.extend(items.into_iter().map(|row| DataEntityRow {
                    path: path_of(Segment::Item(row.id)),
                    label: row.name,
                    problem: false,
                }));
            }
            ProgramEntityKind::Point | ProgramEntityKind::SearchArea => {
                let coordinates = self
                    .data_bucket
                    .and_then(|bucket| program.coordinates.get(&bucket));
                if let Some(coordinates) = coordinates {
                    match kind {
                        ProgramEntityKind::Point => {
                            for (id, name, _) in coordinates.points.entries() {
                                if matches(name.as_str()) {
                                    rows.push(DataEntityRow {
                                        path: path_of(Segment::Point(id)),
                                        label: name.as_str().to_string(),
                                        problem: false,
                                    });
                                }
                            }
                        }
                        _ => {
                            for (id, name, _) in coordinates.search_areas.entries() {
                                if matches(name.as_str()) {
                                    rows.push(DataEntityRow {
                                        path: path_of(Segment::SearchArea(id)),
                                        label: name.as_str().to_string(),
                                        problem: false,
                                    });
                                }
                            }
                        }
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::Mask => {
                for (id, name, _) in program.masks.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::Mask(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::Atlas => {
                for (id, name, _) in program.atlases.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::Atlas(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
            ProgramEntityKind::OverlayButton => {
                for (id, name, _) in program.overlay_buttons.entries() {
                    if matches(name.as_str()) {
                        rows.push(DataEntityRow {
                            path: path_of(Segment::OverlayButton(id)),
                            label: name.as_str().to_string(),
                            problem: false,
                        });
                    }
                }
                if self.entity_sorts[index] == SortDir::Descending {
                    rows.reverse();
                }
            }
        }
        self.data_rows = rows;
    }
}
