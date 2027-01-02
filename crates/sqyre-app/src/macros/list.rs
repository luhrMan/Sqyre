//! The macro list: its rows and groups, its search and order, the row
//! being renamed, and new and duplicated macros.

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use sqyre_domain::{
    kind, shared_spelling, EntityName, Kind, ListSort, MacroMeta, NameKey, TagName,
};
use sqyre_persist::settings::bounds::DEFAULT_DELAY_MS;
use sqyre_persist::{Library, Op, Settings, UiSettings};
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, DescribedOption, HotkeyMark, Path, Problem, ProblemMark,
    Problems, Segment, Submenu,
};

use super::{action_error_path, macro_in, saved_problems, templates, MacroId, Selection};
use crate::catalog::suggestions;
use crate::confirms::PendingRename;
use crate::core::{Core, LibraryData};
use crate::name_edit::NameEdit;
use crate::view::data::DataTab;
use crate::view::macros::{
    group_key, groups, HotkeySwitch, ListName, MacroCenterKind, MacroListRow, MacroListView,
    FAVORITES,
};

/// The macro list. Which macro is selected is told to it.
pub(super) struct MacroList {
    open: Open,
    query: String,
    /// The order chosen, which the settings keep.
    sort: ListSort,
    /// Groups collapsed for this session, by joined segment keys.
    collapsed: HashSet<String>,
    /// The macros to start from.
    templates: Vec<DescribedOption>,
}

/// What belongs to the loaded library; a reload starts it anew.
#[derive(Default)]
struct Open {
    macros: Vec<Listed>,
    /// Every macro's name, those that do not load last.
    names: Vec<String>,
    /// `macros` grouped by tag path and ordered, with the ones that do not
    /// load.
    rows: Vec<MacroListRow>,
    /// The whole list: each of them once, filtered and ordered.
    listed: Vec<MacroListRow>,
    /// The generation of the problems that the rows are marked with, once
    /// they are.
    marked: Option<u64>,
    /// The name of the selected macro or of a tag being typed, in its row.
    name: NameEdit<ListName>,
    /// The tag whose header asked to be renamed last.
    asked_tag: Option<TagName>,
}

/// Everything wrong with macro `id` and its actions.
fn problems_of(core: &Core, reported: &Problems, id: MacroId) -> Vec<Problem> {
    let library = core.library.handle.library();
    let Some(macro_) = macro_in(library, Some(id)) else {
        return Vec::new();
    };
    let path = Path::macro_(id);
    let mut found = saved_problems(core, id);
    if let Some(Err(error)) = library.runnable(id) {
        // Why an action cannot run is among what is wrong with it.
        if action_error_path(library, id, error).is_none() {
            found.push(Problem::error(path.clone(), error.to_string()));
        }
    }
    let here = |problem: &&Problem| {
        let action = problem.scope.action_id();
        problem.scope.macro_id() == Some(id) || action.is_some_and(|id| macro_.root.contains_id(id))
    };
    found.extend(reported.iter().filter(here).cloned());
    found
}

/// The row that marks what is wrong with each macro in `rows`, by its place
/// among them: the macro's first row in no closed group, else the outermost
/// closed group around its first. A macro has a row for each of its tags.
fn marking_rows(rows: &[MacroListRow]) -> BTreeMap<usize, usize> {
    let mut closed: Option<(usize, usize)> = None;
    let mut marking = BTreeMap::new();
    let mut first: HashMap<MacroId, (usize, bool)> = HashMap::new();
    for (at, row) in rows.iter().enumerate() {
        let (MacroListRow::Group { depth, .. }
        | MacroListRow::Macro { depth, .. }
        | MacroListRow::Broken { depth, .. }) = row;
        closed = closed.filter(|(_, around)| depth > around);
        let on = closed.map_or(at, |(group, _)| group);
        match row {
            MacroListRow::Group { collapsed, .. } => {
                if *collapsed && closed.is_none() {
                    closed = Some((at, *depth));
                }
            }
            MacroListRow::Macro { id, .. } => {
                let shows = closed.is_none();
                match first.get(id) {
                    Some((_, true)) => continue,
                    Some(_) if !shows => continue,
                    Some((hidden, _)) => {
                        marking.remove(hidden);
                    }
                    None => {}
                }
                first.insert(*id, (at, shows));
                marking.insert(at, on);
            }
            MacroListRow::Broken { .. } => {
                marking.insert(at, on);
            }
        }
    }
    marking
}

/// Where the first row of macro `id` is in `rows`.
fn row_of(rows: &[MacroListRow], id: MacroId) -> Option<usize> {
    let mut rows = rows.iter();
    rows.position(|row| matches!(row, MacroListRow::Macro { id: of, .. } if *of == id))
}

/// Whether macro `id` has a row in `rows`.
pub(super) fn holds(rows: &[MacroListRow], id: MacroId) -> bool {
    row_of(rows, id).is_some()
}

/// What the header of `tag`'s group in `rows` is called.
fn tag_label<'a>(rows: &'a [MacroListRow], tag: &TagName) -> Option<&'a str> {
    rows.iter().find_map(|row| match row {
        MacroListRow::Group { tag: of, label, .. } => {
            (of.as_ref() == Some(tag)).then_some(label.as_str())
        }
        MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
    })
}

/// A macro that loads.
struct Listed {
    id: MacroId,
    name: String,
    runnable: bool,
    favorite: bool,
    hotkey: HotkeyMark,
    tags: Vec<TagName>,
}

/// Whether the hotkey of a macro with the settings `meta` starts it.
fn hotkey_mark(meta: &MacroMeta) -> HotkeyMark {
    if meta.hotkey.is_empty() {
        HotkeyMark::None
    } else if meta.hotkey_off {
        HotkeyMark::Off
    } else {
        HotkeyMark::On
    }
}

/// What stands for the macro `name` where there is no room for it: its
/// first emoji, or without one a star for a `favorite` and the icon of any
/// macro for the others.
fn stand_in(name: &str, favorite: bool) -> ActionIconSpec {
    let plain = if favorite {
        glyph::STAR
    } else {
        glyph::FLOW_ARROW
    };
    ActionIconSpec::emoji_of(name).unwrap_or(ActionIconSpec::Glyph(plain))
}

/// Commit `op`, which makes a macro, and find the macro it made.
pub(super) fn commit_new_macro(core: &mut Core, op: Op, scope: &Path) -> Option<MacroId> {
    core.commit_new(op, scope, |library| {
        library.macros().entries().map(|(id, _, _)| id).collect()
    })
}

/// Make a macro `name`, or as New names one when that is blank, with the settings'
/// defaults. When it cannot be made, `scope` says why.
pub(super) fn new_macro(core: &mut Core, scope: &Path, name: &str) -> Option<MacroId> {
    let created = Op::create::<MacroMeta>(
        EntityName::<kind::Macro>::new(name),
        new_macro_meta(&core.settings.value),
    );
    commit_new_macro(core, created, scope)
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

impl Listed {
    /// Whether the search for `query` finds it, by its name or a tag,
    /// whose spelling has those above it.
    fn is_found(&self, query: &str) -> bool {
        name_matches(query, &self.name)
            || self
                .tags
                .iter()
                .any(|tag| name_matches(query, tag.as_str()))
    }

    /// Its row, in the group whose rows stand at `depth`.
    fn row(&self, depth: usize) -> MacroListRow {
        MacroListRow::Macro {
            id: self.id,
            name: self.name.clone(),
            stand_in: stand_in(&self.name, self.favorite),
            favorite: self.favorite,
            hotkey: self.hotkey,
            problem: None,
            depth,
        }
    }
}

impl MacroList {
    pub(super) fn new(ui: &UiSettings) -> Self {
        Self {
            open: Open::default(),
            query: String::new(),
            sort: ui.macro_sort.effective(),
            collapsed: HashSet::new(),
            templates: templates::options(),
        }
    }

    /// Start anew, for a freshly loaded library.
    pub(super) fn reload(&mut self) {
        self.open = Open::default();
    }

    /// Take the order from the settings. Returns whether it is another.
    pub(super) fn follow_settings(&mut self, ui: &UiSettings) -> bool {
        let saved = ui.macro_sort.effective();
        std::mem::replace(&mut self.sort, saved) != saved
    }

    /// Put the order into the settings, when the search changed it.
    pub(super) fn keep_sort(&self, ui: &mut UiSettings) {
        ui.macro_sort.keep(self.sort);
    }

    /// List the macros of `library` again. The rows follow with
    /// `rebuild_rows`, once what they show is known.
    pub(super) fn refresh(&mut self, library: &Library) {
        let macros = library.macros();
        let listed = macros.entries().map(|(id, name, macro_)| Listed {
            id,
            name: name.as_str().to_string(),
            runnable: matches!(library.runnable(id), Some(Ok(_))),
            favorite: macro_.meta.favorite,
            hotkey: hotkey_mark(&macro_.meta),
            tags: macro_.meta.tags.clone(),
        });
        self.open.macros = listed.collect();
        let loaded = self.open.macros.iter().map(|listed| listed.name.as_str());
        let broken = library.broken_macros().iter().map(|b| b.name().as_str());
        self.open.names = suggestions(loaded.chain(broken));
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
    /// nests, ordered by the
    /// sort (reversing reverses groups too), with untagged and
    /// broken macros in the trailing Untagged group; then the whole list.
    /// Called on a
    /// commit, a search-row edit and a group toggle, never per frame.
    pub(super) fn rebuild_rows(&mut self, data: &LibraryData) {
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
        let mut root = Node::new(String::new());
        let mut untagged: Vec<usize> = Vec::new();
        for (index, listed) in self.open.macros.iter().enumerate() {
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
        let descending = self.sort == ListSort::Descending;
        // Each program's name-or-tag paths with its saved icon, if
        // any: a group header at one of those paths leads with the
        // icon (`lists.md`). Built owned so the rows borrow nothing
        // from the library.
        let program_tag_icons: Vec<ProgramPath> = {
            let mut out: Vec<ProgramPath> = Vec::new();
            for (name, program) in data.handle.library().programs().iter() {
                let icon = data.program_icons.get(name.key());
                let mut paths: Vec<Vec<NameKey>> = vec![vec![name.key().clone()]];
                for tag in &program.meta.tags {
                    let path = tag.key().segments().to_vec();
                    if !path.is_empty() && !paths.contains(&path) {
                        paths.push(path);
                    }
                }
                for path in paths {
                    out.push((path, icon.cloned()));
                }
            }
            out
        };
        type ProgramPath = (Vec<NameKey>, Option<Arc<[u8]>>);
        fn flatten(
            node: &Node,
            prefix: &mut Vec<NameKey>,
            spelled: &str,
            list: &MacroList,
            data: &LibraryData,
            program_tag_icons: &[ProgramPath],
            out: &mut Vec<MacroListRow>,
        ) {
            let depth = prefix.len();
            let descending = list.sort == ListSort::Descending;
            let mut here = node.here.clone();
            if descending {
                here.reverse();
            }
            for index in here {
                // `depth` is this node's children's level (the root's
                // direct macros sit at the top level).
                out.push(list.open.macros[index].row(depth));
            }
            let children: Vec<(&NameKey, &Node)> = if descending {
                node.children.iter().rev().collect()
            } else {
                node.children.iter().collect()
            };
            for (segment, child) in children {
                prefix.push(segment.clone());
                let key = group_key(prefix);
                let collapsed = list.collapsed.contains(&key);
                let programs = program_tag_icons.iter().filter(|(path, _)| path == prefix);
                let programs: Vec<_> = programs.map(|(_, icon)| icon).collect();
                let stand_in = if programs.is_empty() {
                    ActionIconSpec::Glyph(glyph::TAG)
                } else {
                    DataTab::Programs.icon()
                };
                let icons = programs.into_iter().flatten().cloned().collect();
                let tag = if spelled.is_empty() {
                    child.label.clone()
                } else {
                    format!("{spelled}/{}", child.label)
                };
                let named = TagName::new(tag.clone());
                // A program's name is its tag's too.
                let fixed = match prefix.as_slice() {
                    [program] => kind::Program::KIND.spec().is_fixed(program),
                    _ => false,
                };
                out.push(MacroListRow::Group {
                    tag: (!fixed).then(|| named.clone()),
                    hotkeys: Some(HotkeySwitch::of(
                        named,
                        data.armed_tags(),
                        data.followed_tags.is_some(),
                    )),
                    key,
                    label: child.label.clone(),
                    stand_in,
                    depth,
                    count: child.count(),
                    collapsed,
                    icons,
                    problem: None,
                });
                // Every row is listed, collapsed or not: the tree
                // view hides a closed group's subtree, and a filter
                // reopens it by deriving `collapsed: false` above.
                flatten(child, prefix, &tag, list, data, program_tag_icons, out);
                prefix.pop();
            }
        }
        let mut rows: Vec<MacroListRow> = Vec::new();
        // The favorites lead the list, whatever its order, and stand in
        // their tags' groups too.
        let favorites = self.open.macros.iter();
        let mut favorites: Vec<&Listed> = favorites.filter(|listed| listed.favorite).collect();
        if descending {
            favorites.reverse();
        }
        if !favorites.is_empty() {
            rows.push(MacroListRow::Group {
                tag: None,
                hotkeys: None,
                key: FAVORITES.to_string(),
                label: "Favorites".to_string(),
                stand_in: ActionIconSpec::Glyph(glyph::STAR),
                depth: 0,
                count: favorites.len(),
                collapsed: false,
                icons: Vec::new(),
                problem: None,
            });
            rows.extend(favorites.iter().map(|listed| listed.row(1)));
        }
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
            .collect();
        broken.sort();
        if !untagged.is_empty() || !broken.is_empty() {
            if descending {
                untagged.reverse();
            }
            rows.push(MacroListRow::Group {
                tag: None,
                hotkeys: (!untagged.is_empty()).then(|| {
                    let follows = data.followed_tags.is_some();
                    HotkeySwitch::of(TagName::new(""), data.armed_tags(), follows)
                }),
                key: String::new(),
                label: "Untagged".to_string(),
                stand_in: ActionIconSpec::Glyph(glyph::TAG),
                depth: 0,
                count: untagged.len() + broken.len(),
                collapsed: false,
                icons: Vec::new(),
                problem: None,
            });
            for index in untagged {
                rows.push(self.open.macros[index].row(1));
            }
            for (name, error) in broken {
                let index = rows.len();
                rows.push(MacroListRow::Broken {
                    stand_in: stand_in(&name, false),
                    name,
                    problem: ProblemMark::error(Path::root().child(Segment::Index(index)), &error),
                    depth: 1,
                });
            }
        }
        self.open.rows = rows;
        self.list_all();
        self.open.marked = None;
    }

    /// Rebuild the whole list from the groups' rows: each macro the search
    /// finds by its name or a tag, once, in name order whether it loads or
    /// not.
    fn list_all(&mut self) {
        let query = self.query.as_str();
        let loaded = self.open.macros.iter();
        let loaded = loaded.filter(|listed| listed.is_found(query));
        let loaded = loaded.map(|listed| (NameKey::of(&listed.name), listed.row(0)));
        let broken = self.open.rows.iter().filter_map(|row| match row {
            MacroListRow::Broken {
                name,
                stand_in,
                problem,
                ..
            } if name_matches(query, name) => {
                let row = MacroListRow::Broken {
                    name: name.clone(),
                    stand_in: stand_in.clone(),
                    problem: problem.clone(),
                    depth: 0,
                };
                Some((NameKey::of(name), row))
            }
            MacroListRow::Group { .. }
            | MacroListRow::Macro { .. }
            | MacroListRow::Broken { .. } => None,
        });
        let mut found: Vec<(NameKey, MacroListRow)> = loaded.chain(broken).collect();
        found.sort_by(|(one, _), (other, _)| one.cmp(other));
        if self.sort == ListSort::Descending {
            found.reverse();
        }
        self.open.listed = found.into_iter().map(|(_, row)| row).collect();
    }

    /// Mark the rows with the problems of their macros (I17), when those
    /// changed or the rows are new. A closed group is marked for the macros
    /// it hides; the whole list marks each macro at its one row.
    pub(super) fn mark_problems(&mut self, core: &Core) {
        let problems = core.report.problems.lock();
        let from = Some(problems.generation());
        if self.open.marked == from {
            return;
        }
        self.open.marked = from;
        let rows = &mut self.open.rows;
        let mut found: HashMap<usize, Vec<Problem>> = HashMap::new();
        for (at, on) in marking_rows(rows) {
            let of_row = match &rows[at] {
                MacroListRow::Macro { id, .. } => problems_of(core, &problems, *id),
                MacroListRow::Broken { name, .. } => {
                    let library = core.library.handle.library();
                    let broken = library.broken_macro(&EntityName::new(name.clone()));
                    let row = Path::root().child(Segment::Index(at));
                    let error = broken.map(|b| Problem::error(row, b.error().to_string()));
                    error.into_iter().collect()
                }
                MacroListRow::Group { .. } => Vec::new(),
            };
            found.entry(on).or_default().extend(of_row);
        }
        for row in &mut self.open.listed {
            if let MacroListRow::Macro { id, problem, .. } = row {
                *problem = ProblemMark::of(&problems_of(core, &problems, *id));
            }
        }
        for (at, row) in rows.iter_mut().enumerate() {
            match row {
                MacroListRow::Group { problem, .. } | MacroListRow::Macro { problem, .. } => {
                    *problem = found.get(&at).and_then(ProblemMark::of);
                }
                // Why it does not load never changes.
                MacroListRow::Broken { .. } => {}
            }
        }
    }

    /// The rows that `submenu` of the left bar lists, closed groups' too.
    pub(super) fn rows_in(&self, submenu: &Submenu) -> &[MacroListRow] {
        match submenu {
            Submenu::List => &self.open.listed,
            Submenu::Group(of) => groups(&self.open.rows)
                .find(|group| group.key == of)
                .map_or(&[], |group| group.rows),
            Submenu::Templates => &[],
        }
    }

    /// Drop the search, if there is one.
    pub(super) fn end_search(&mut self, data: &LibraryData) {
        if !std::mem::take(&mut self.query).is_empty() {
            self.rebuild_rows(data);
        }
    }

    /// Show the row of macro `id` in the whole list: a search that hides it
    /// is cleared.
    pub(super) fn reveal(&mut self, data: &LibraryData, id: MacroId) {
        if !holds(&self.open.listed, id) {
            self.end_search(data);
        }
    }

    /// The name of `of` as its row shows it.
    fn name_now(&self, library: &Library, of: &ListName) -> Option<String> {
        match of {
            ListName::Macro(id) => {
                let (name, _) = library.macros().by_id(*id)?;
                Some(name.as_str().to_string())
            }
            ListName::Tag(tag) => tag_label(&self.open.rows, tag).map(str::to_string),
        }
    }

    /// Make the row of `of` a field with its name, which takes the
    /// keyboard. A name half typed in it stays.
    pub(super) fn open_name(&mut self, library: &Library, of: ListName) {
        if let Some(name) = self.name_now(library, &of) {
            self.open.name.follow(of, &name);
            self.open.name.ask();
        }
    }

    /// The tag whose header asked to be renamed.
    pub(super) fn asked_tag(&self) -> Option<TagName> {
        self.open.asked_tag.clone()
    }

    /// Show the name in its row again, dropping what was typed.
    pub(super) fn close_name(&mut self) {
        self.open.name.close();
    }

    /// Keep the name field on its row while that is `shown`, and close it
    /// otherwise.
    pub(super) fn sync_name(&mut self, library: &Library, shown: bool) {
        let of = self.renamed().filter(|_| shown);
        let name = of.as_ref().and_then(|of| self.name_now(library, of));
        match of.zip(name) {
            Some((of, name)) => self.open.name.follow(of, &name),
            None => self.close_name(),
        }
    }

    /// What is being renamed.
    pub(super) fn renamed(&self) -> Option<ListName> {
        self.open.name.of()
    }

    /// Whether `submenu` lists the row of what is being renamed.
    pub(super) fn lists_name(&self, submenu: &Submenu) -> bool {
        let rows = self.rows_in(submenu);
        match self.renamed() {
            Some(ListName::Macro(id)) => holds(rows, id),
            Some(ListName::Tag(tag)) => tag_label(rows, &tag).is_some(),
            None => false,
        }
    }

    /// Whether `library` no longer holds what is being renamed.
    pub(super) fn name_gone_in(&self, library: &Library) -> bool {
        match self.renamed() {
            Some(ListName::Macro(id)) => library.target::<kind::Macro>(id).is_none(),
            Some(ListName::Tag(tag)) => !crate::hotkey_tags::picks_any(library, &tag),
            None => false,
        }
    }

    /// The name being typed, as a question names it.
    pub(super) fn describe_name(&self) -> String {
        let noun = match self.renamed() {
            Some(ListName::Macro(_)) => "macro",
            Some(ListName::Tag(_)) => "tag",
            None => "",
        };
        format!("the name of {noun} “{}”", self.open.name.saved)
    }

    /// Whether a name was typed that is not the saved one.
    pub(super) fn name_is_dirty(&self) -> bool {
        self.open.name.is_dirty()
    }

    /// The rename to what was typed, when that is another name.
    pub(super) fn renaming(&self, library: &Library) -> Option<PendingRename> {
        match self.renamed()? {
            ListName::Macro(id) => PendingRename::of_macro(library, id, &self.open.name.text),
            ListName::Tag(tag) if self.open.name.is_dirty() => {
                Some(PendingRename::of_tag(library, tag, &self.open.name.text))
            }
            ListName::Tag(_) => None,
        }
    }

    /// The list. `may_rename` is whether a name typed may be saved.
    pub(super) fn view<'a>(
        &'a mut self,
        selection: &'a Selection,
        macro_view: MacroCenterKind,
        hotkey_tags: &'a mut Vec<TagName>,
        compact_headers: bool,
        may_change: bool,
    ) -> MacroListView<'a> {
        MacroListView {
            macros: &self.open.rows,
            listed: &self.open.listed,
            selected: selection.loaded,
            selected_broken: selection.broken.as_ref().map(EntityName::as_str),
            names: &self.open.names,
            query: &mut self.query,
            sort: &mut self.sort,
            collapsed: &mut self.collapsed,
            hotkey_tags,
            compact_headers,
            macro_view,
            renaming: &mut self.open.name,
            asked_tag: &mut self.open.asked_tag,
            may_change,
            templates: &self.templates,
        }
    }
}
