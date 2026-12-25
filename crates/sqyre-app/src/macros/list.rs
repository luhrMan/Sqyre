//! The macro list: its rows and groups, its search and order, the name
//! being typed over the selected macro's, and new and duplicated macros.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, shared_spelling, EntityName, MacroMeta, TagName};
use sqyre_persist::settings::bounds::DEFAULT_DELAY_MS;
use sqyre_persist::{Library, ListSort, Op, Retained, Settings, UiSettings};
use sqyre_ui::{name_matches, Path, ProblemMark, SortDir};

use super::{MacroId, Selection};
use crate::confirms::PendingRename;
use crate::core::{Core, LibraryData};
use crate::name_edit::NameEdit;
use crate::view::macros::{HotkeySwitch, MacroCenterKind, MacroListRow, MacroListView};

/// The macro list. Which macro is selected is told to it.
pub(super) struct MacroList {
    open: Open,
    query: String,
    /// The order chosen, which the settings keep.
    sort: SortDir,
    /// Groups collapsed for this session, by joined segment keys.
    collapsed: HashSet<String>,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    macros: Vec<Listed>,
    /// `macros` filtered, grouped by tag path and ordered, with the ones
    /// that do not load.
    rows: Vec<MacroListRow>,
    /// The problems generation the marks of `rows` are from, once they
    /// have any.
    marked: Option<u64>,
    /// The selected macro's name being typed.
    name: NameEdit<MacroId>,
}

/// A macro that loads.
struct Listed {
    id: MacroId,
    name: String,
    runnable: bool,
    tags: Vec<TagName>,
}

fn saved_sort(ui: &UiSettings) -> SortDir {
    match ui.macro_sort.effective() {
        ListSort::Ascending => SortDir::Ascending,
        ListSort::Descending => SortDir::Descending,
    }
}

/// Commit `op`, which makes a macro, and find the macro it made.
pub(super) fn commit_new_macro(core: &mut Core, op: Op, scope: &Path) -> Option<MacroId> {
    let ids = |library: &Library| -> HashSet<MacroId> {
        library.macros().entries().map(|(id, _, _)| id).collect()
    };
    let before = ids(core.library.handle.library());
    if !core.commit(vec![op], scope) {
        return None;
    }
    let mut after = ids(core.library.handle.library()).into_iter();
    after.find(|id| !before.contains(id))
}

/// Make a macro with the settings' defaults.
pub(super) fn new_macro(core: &mut Core) -> Option<MacroId> {
    let created = Op::create::<MacroMeta>(
        EntityName::<kind::Macro>::new("New Macro"),
        new_macro_meta(&core.settings.value),
    );
    commit_new_macro(core, created, &Path::root())
}

fn new_macro_meta(settings: &Settings) -> MacroMeta {
    let runtime = &settings.runtime;
    MacroMeta {
        keyboard_delay: DEFAULT_DELAY_MS.clamp(runtime.default_keyboard_delay_ms),
        mouse_delay: DEFAULT_DELAY_MS.clamp(runtime.default_mouse_delay_ms),
        hotkey_trigger: runtime.default_hotkey_trigger.effective(),
        ..MacroMeta::default()
    }
}

/// Make a copy of macro `id`.
pub(super) fn duplicate(core: &mut Core, id: MacroId) -> Option<MacroId> {
    let target = core.library.handle.library().target::<kind::Macro>(id)?;
    commit_new_macro(core, Op::duplicate(target), &Path::macro_(id))
}

impl MacroList {
    pub(super) fn new(ui: &UiSettings) -> Self {
        Self {
            open: Open::default(),
            query: String::new(),
            sort: saved_sort(ui),
            collapsed: HashSet::new(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self) {
        self.open = Open::default();
    }

    /// Take the order from other settings.
    pub(super) fn follow_settings(&mut self, ui: &UiSettings) {
        self.sort = saved_sort(ui);
    }

    /// Put the order into the settings: the search row's toggle changes
    /// only the list's own.
    pub(super) fn keep_sort(&self, ui: &mut UiSettings) {
        ui.macro_sort = Retained::Known(match self.sort {
            SortDir::Ascending => ListSort::Ascending,
            SortDir::Descending => ListSort::Descending,
        });
    }

    /// List the macros of `library` again. The rows follow with
    /// `rebuild_rows`, once what they show is known.
    pub(super) fn refresh(&mut self, library: &Library) {
        let macros = library.macros();
        let listed = macros.entries().map(|(id, name, macro_)| Listed {
            id,
            name: name.as_str().to_string(),
            runnable: matches!(library.runnable(id), Some(Ok(_))),
            tags: macro_.meta.tags.clone(),
        });
        self.open.macros = listed.collect();
    }

    /// Whether macro `id` can run.
    pub(super) fn is_runnable(&self, id: MacroId) -> bool {
        let mut macros = self.open.macros.iter();
        macros.any(|listed| listed.id == id && listed.runnable)
    }

    /// The macro in row `index`, when it is one that does not load: it has
    /// no identity, only its name.
    pub(super) fn broken_at(&self, index: usize) -> Option<EntityName<kind::Macro>> {
        match self.open.rows.get(index)? {
            MacroListRow::Broken { name, .. } => Some(EntityName::new(name.clone())),
            MacroListRow::Group { .. } | MacroListRow::Macro { .. } => None,
        }
    }

    /// Rebuild the macro list's display rows: grouped by tag path
    /// (one row per tag — tags are keywords), nested as the path
    /// nests, filtered by name, tag or group title, ordered by the
    /// sort (reversing reverses groups too), with untagged and
    /// broken macros in the trailing Untagged group. Called on a
    /// commit, a search-row edit and a group toggle, never per frame.
    pub(super) fn rebuild_rows(&mut self, data: &LibraryData) {
        use sqyre_domain::NameKey;
        use std::collections::BTreeMap;
        struct Node {
            label: String,
            here: Vec<usize>,
            children: BTreeMap<NameKey, Node>,
        }
        impl Node {
            fn new(label: String) -> Self {
                Self {
                    label,
                    here: Vec::new(),
                    children: BTreeMap::new(),
                }
            }
            fn insert(&mut self, keys: &[NameKey], spellings: &[&str], at: usize) {
                if keys.is_empty() {
                    self.here.push(at);
                    return;
                }
                let child = self
                    .children
                    .entry(keys[0].clone())
                    .or_insert_with(|| Node::new(spellings[0].to_string()));
                child.label = shared_spelling(&child.label, spellings[0]).to_string();
                child.insert(&keys[1..], &spellings[1..], at);
            }
            fn count(&self) -> usize {
                // Distinct macros in this subtree: a macro tagged at
                // several levels counts once per header.
                let mut ids = std::collections::HashSet::new();
                let mut stack = vec![self];
                while let Some(node) = stack.pop() {
                    ids.extend(node.here.iter().copied());
                    stack.extend(node.children.values());
                }
                ids.len()
            }
        }
        let visible = |listed: &Listed, query: &str| -> bool {
            if query.trim().is_empty() || name_matches(query, &listed.name) {
                return true;
            }
            listed.tags.iter().any(|tag| {
                name_matches(query, tag.as_str())
                    || tag
                        .segments()
                        .scan(String::new(), |prefix, segment| {
                            if !prefix.is_empty() {
                                prefix.push('/');
                            }
                            prefix.push_str(segment);
                            Some(name_matches(query, prefix.as_str()))
                        })
                        .any(|hit| hit)
            })
        };
        let mut root = Node::new(String::new());
        let mut untagged: Vec<usize> = Vec::new();
        for (index, listed) in self.open.macros.iter().enumerate() {
            if !visible(listed, &self.query) {
                continue;
            }
            let mut placed = false;
            let mut seen: Vec<sqyre_domain::TagKey> = Vec::new();
            for tag in &listed.tags {
                if tag.key().is_empty() || seen.contains(tag.key()) {
                    continue;
                }
                seen.push(tag.key().clone());
                placed = true;
                let keys: Vec<NameKey> = tag.key().segments().to_vec();
                let spellings: Vec<&str> = tag.segments().collect();
                if keys.len() == spellings.len() {
                    root.insert(&keys, &spellings, index);
                }
            }
            if !placed {
                untagged.push(index);
            }
        }
        let descending = self.sort == SortDir::Descending;
        // Each bound program's name-or-tag paths with its saved
        // icon: a group header at one of those paths leads with
        // the icon (`lists.md`). Built owned so the rows borrow
        // nothing from the library.
        let program_tag_icons: Vec<(Vec<NameKey>, Arc<[u8]>)> = {
            let mut out: Vec<(Vec<NameKey>, Arc<[u8]>)> = Vec::new();
            for (name, program) in data.handle.library().programs().iter() {
                let Some(icon) = data.program_icons.get(name.key()) else {
                    continue;
                };
                let mut paths: Vec<Vec<NameKey>> = vec![vec![name.key().clone()]];
                for tag in &program.meta.tags {
                    let path = tag.key().segments().to_vec();
                    if !path.is_empty() && !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                for path in paths {
                    out.push((path, icon.clone()));
                }
            }
            out
        };
        fn flatten(
            node: &Node,
            prefix: &mut Vec<NameKey>,
            spelled: &str,
            list: &MacroList,
            data: &LibraryData,
            program_tag_icons: &[(Vec<NameKey>, Arc<[u8]>)],
            out: &mut Vec<MacroListRow>,
        ) {
            let depth = prefix.len();
            let descending = list.sort == SortDir::Descending;
            let macro_row = |index: usize, out: &mut Vec<MacroListRow>| {
                let listed = &list.open.macros[index];
                out.push(MacroListRow::Macro {
                    id: listed.id,
                    name: listed.name.clone(),
                    problem: None,
                    // `depth` is this node's children's level (the
                    // root's direct macros sit at the top level).
                    depth,
                });
            };
            let mut here = node.here.clone();
            if descending {
                here.reverse();
            }
            for index in here {
                macro_row(index, out);
            }
            let children: Vec<(&NameKey, &Node)> = if descending {
                node.children.iter().rev().collect()
            } else {
                node.children.iter().collect()
            };
            for (key, child) in children {
                prefix.push(key.clone());
                let group_key = prefix
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join("/");
                // A filter opens the groups that hold a match
                // (lists.md); the collapse itself is kept and returns
                // when the query clears.
                let collapsed = list.query.trim().is_empty() && list.collapsed.contains(&group_key);
                let icons = program_tag_icons
                    .iter()
                    .filter(|(path, _)| path == prefix)
                    .map(|(_, icon)| icon.clone())
                    .collect();
                let tag = if spelled.is_empty() {
                    child.label.clone()
                } else {
                    format!("{spelled}/{}", child.label)
                };
                out.push(MacroListRow::Group {
                    hotkeys: Some(HotkeySwitch::of(
                        TagName::new(tag.clone()),
                        data.armed_tags(),
                        data.followed_tags.is_some(),
                    )),
                    key: group_key,
                    label: child.label.clone(),
                    depth,
                    count: child.count(),
                    collapsed,
                    icons,
                });
                // Every row is listed, collapsed or not: the tree
                // view hides a closed group's subtree, and a filter
                // reopens it by deriving `collapsed: false` above.
                flatten(child, prefix, &tag, list, data, program_tag_icons, out);
                prefix.pop();
            }
        }
        let mut rows: Vec<MacroListRow> = Vec::new();
        flatten(
            &root,
            &mut Vec::new(),
            "",
            self,
            data,
            &program_tag_icons,
            &mut rows,
        );
        // The trailing Untagged group, always last: untagged macros in
        // sort order, then the macros that do not load in name order.
        let mut broken: Vec<(String, String)> = data
            .handle
            .library()
            .broken_macros()
            .iter()
            .map(|b| (b.name().as_str().to_string(), b.error().to_string()))
            .filter(|(name, _)| self.query.trim().is_empty() || name_matches(&self.query, name))
            .collect();
        broken.sort();
        if !untagged.is_empty() || !broken.is_empty() {
            if descending {
                untagged.reverse();
            }
            let filtering = !self.query.trim().is_empty();
            let untagged_collapsed = !filtering && self.collapsed.contains("");
            rows.push(MacroListRow::Group {
                hotkeys: (!untagged.is_empty()).then(|| {
                    let follows = data.followed_tags.is_some();
                    HotkeySwitch::of(TagName::new(""), data.armed_tags(), follows)
                }),
                key: String::new(),
                label: "Untagged".to_string(),
                depth: 0,
                count: untagged.len() + broken.len(),
                collapsed: untagged_collapsed,
                icons: Vec::new(),
            });
            for index in untagged {
                let listed = &self.open.macros[index];
                rows.push(MacroListRow::Macro {
                    id: listed.id,
                    name: listed.name.clone(),
                    problem: None,
                    depth: 1,
                });
            }
            for (name, error) in broken {
                rows.push(MacroListRow::Broken {
                    name,
                    problem: ProblemMark::error(&error),
                    depth: 1,
                });
            }
        }
        self.open.rows = rows;
        self.open.marked = None;
    }

    /// Mark the rows with the problems at their macros (I17), when those
    /// changed or the rows are new.
    pub(super) fn mark_problems(&mut self, core: &Core) {
        let problems = core.report.problems.lock();
        let generation = Some(problems.generation());
        if self.open.marked == generation {
            return;
        }
        self.open.marked = generation;
        let library = core.library.handle.library();
        for row in &mut self.open.rows {
            if let MacroListRow::Macro { id, problem, .. } = row {
                // Why it cannot run stands beside what was reported.
                let unrunnable = match library.runnable(*id) {
                    Some(Err(error)) => Some(ProblemMark::error(&error.to_string())),
                    Some(Ok(_)) | None => None,
                };
                let reported = ProblemMark::of(problems.at(&Path::macro_(*id)));
                *problem = ProblemMark::merged(unrunnable.into_iter().chain(reported));
            }
        }
    }

    /// Keep the name field on the selected macro.
    pub(super) fn sync_name(&mut self, library: &Library, selected: Option<MacroId>) {
        let found = selected.and_then(|id| Some((id, library.macros().by_id(id)?.0)));
        match found {
            Some((id, name)) => self.open.name.follow(id, name.as_str()),
            None => self.open.name.close(),
        }
    }

    /// The macro whose name is typed over.
    pub(super) fn renamed(&self) -> Option<MacroId> {
        self.open.name.of()
    }

    /// Whether a name was typed that is not the saved one.
    pub(super) fn name_is_dirty(&self) -> bool {
        self.open.name.is_dirty()
    }

    /// Take back what was typed as the name.
    pub(super) fn revert_name(&mut self) {
        self.open.name.revert();
    }

    /// Renaming macro `id` to what was typed, when that is another name.
    pub(super) fn renaming(&self, library: &Library, id: MacroId) -> Option<PendingRename> {
        let to = EntityName::<kind::Macro>::new(self.open.name.text.trim().to_string());
        let (current, _) = library.macros().by_id(id)?;
        (current.as_str() != to.as_str()).then_some(PendingRename::Macro { id, to })
    }

    /// The list, and the text of the name field beside it.
    pub(super) fn view<'a>(
        &'a mut self,
        selection: &'a Selection,
        macro_view: MacroCenterKind,
        hotkey_tags: &'a mut Vec<TagName>,
        compact_headers: bool,
    ) -> (MacroListView<'a>, &'a mut String) {
        let list = MacroListView {
            macros: &self.open.rows,
            selected: selection.loaded,
            selected_broken: selection.broken.as_ref().map(EntityName::as_str),
            query: &mut self.query,
            sort: &mut self.sort,
            collapsed: &mut self.collapsed,
            hotkey_tags,
            compact_headers,
            macro_view,
        };
        (list, &mut self.open.name.text)
    }
}
