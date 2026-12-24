//! The macro list: its rows and groups, and new and duplicated macros.

#[cfg(test)]
mod tests;

use std::collections::HashSet;
use std::sync::Arc;

use sqyre_domain::{kind, EntityId, EntityName, MacroMeta, TagName};
use sqyre_persist::settings::bounds::DEFAULT_DELAY_MS;
use sqyre_persist::{Library, Op};
use sqyre_ui::{name_matches, Path, Segment, SortDir};

use crate::view::macros::{HotkeySwitch, MacroListRow};
use crate::{view, SqyreApp};

/// Every loaded macro, taken before a commit that makes one.
pub(crate) fn existing_macro_ids(library: &Library) -> HashSet<EntityId<kind::Macro>> {
    library.macros().entries().map(|(id, _, _)| id).collect()
}

impl SqyreApp {
    /// Select `id`, the one way any macro becomes selected: nothing
    /// of the macro selected before it stays (its action, variable,
    /// drafts and popup), and all of the new one shows at once.
    pub(crate) fn select_macro(&mut self, id: EntityId<kind::Macro>) {
        if self.selected_macro == Some(id) && self.selected_broken.is_none() {
            return;
        }
        self.selected_macro = Some(id);
        self.selected_broken = None;
        self.tree_popup = None;
        self.selected_action = None;
        self.draft.clear();
        self.meta_draft.clear();
        self.selected_variable = None;
        self.var_draft = None;
        self.var_base = None;
        self.var_dirty = false;
        if let Some((name, macro_)) = self.core.library.handle.library().macros().by_id(id) {
            self.rename_text = name.as_str().to_string();
            self.tree_rows = view::summary::build_tree_rows(&macro_.root);
        }
        self.fill_target_tips();
        self.fill_program_icons();
        self.recompute_variable_rows();
    }

    /// Select the macro a commit just made: the one not in `before`.
    pub(crate) fn select_new_macro(&mut self, before: &HashSet<EntityId<kind::Macro>>) {
        let new = existing_macro_ids(self.core.library.handle.library())
            .into_iter()
            .find(|id| !before.contains(id));
        if let Some(id) = new {
            self.select_macro(id);
        }
    }

    /// Rebuild the macro list's display rows: grouped by tag path
    /// (one row per tag — tags are keywords), nested as the path
    /// nests, filtered by name, tag or group title, ordered by the
    /// sort (reversing reverses groups too), with untagged and
    /// broken macros in the trailing Untagged group. Called on a
    /// commit, a search-row edit and a group toggle, never per frame.
    pub(crate) fn recompute_macro_rows(&mut self) {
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
                if spellings[0] < child.label.as_str() {
                    child.label = spellings[0].to_string();
                }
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
        let visible = |index: usize, app: &SqyreApp| -> bool {
            let (_, name, _, tags) = &app.macro_names[index];
            let query = &app.macro_query;
            if query.trim().is_empty() || name_matches(query, name) {
                return true;
            }
            tags.iter().any(|tag| {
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
        for index in 0..self.macro_names.len() {
            if !visible(index, self) {
                continue;
            }
            let tags: Vec<TagName> = self.macro_names[index].3.clone();
            let mut placed = false;
            let mut seen: Vec<sqyre_domain::TagKey> = Vec::new();
            for tag in &tags {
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
        let descending = self.macro_sort == SortDir::Descending;
        // Each bound program's name-or-tag paths with its saved
        // icon: a group header at one of those paths leads with
        // the icon (`lists.md`). Built owned so the rows borrow
        // nothing from the library.
        let program_tag_icons: Vec<(Vec<NameKey>, Arc<[u8]>)> = {
            let mut out: Vec<(Vec<NameKey>, Arc<[u8]>)> = Vec::new();
            for (name, program) in self.core.library.handle.library().programs().iter() {
                let Some(icon) = self.core.library.program_icons.get(name.key()) else {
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
            app: &SqyreApp,
            program_tag_icons: &[(Vec<NameKey>, Arc<[u8]>)],
            out: &mut Vec<MacroListRow>,
        ) {
            let depth = prefix.len();
            let descending = app.macro_sort == SortDir::Descending;
            let macro_row = |index: usize, out: &mut Vec<MacroListRow>| {
                let (id, name, runnable, _) = &app.macro_names[index];
                out.push(MacroListRow::Macro {
                    id: *id,
                    name: name.clone(),
                    runnable: *runnable,
                    problem: false,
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
                let collapsed =
                    app.macro_query.trim().is_empty() && app.collapsed_groups.contains(&group_key);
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
                        app.core.library.armed_tags(),
                        app.core.library.followed_tags.is_some(),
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
                flatten(child, prefix, &tag, app, program_tag_icons, out);
                prefix.pop();
            }
        }
        let mut rows: Vec<MacroListRow> = Vec::new();
        flatten(
            &root,
            &mut Vec::new(),
            "",
            self,
            &program_tag_icons,
            &mut rows,
        );
        // The trailing Untagged group, always last: untagged macros in
        // sort order, then the macros that do not load in name order.
        let mut broken: Vec<String> = self
            .core
            .library
            .handle
            .library()
            .broken_macros()
            .iter()
            .map(|b| b.name().as_str().to_string())
            .filter(|name| {
                self.macro_query.trim().is_empty() || name_matches(&self.macro_query, name)
            })
            .collect();
        broken.sort();
        if !untagged.is_empty() || !broken.is_empty() {
            if descending {
                untagged.reverse();
            }
            let filtering = !self.macro_query.trim().is_empty();
            let untagged_collapsed = !filtering && self.collapsed_groups.contains("");
            rows.push(MacroListRow::Group {
                hotkeys: (!untagged.is_empty()).then(|| {
                    let library = &self.core.library;
                    let follows = library.followed_tags.is_some();
                    HotkeySwitch::of(TagName::new(""), library.armed_tags(), follows)
                }),
                key: String::new(),
                label: "Untagged".to_string(),
                depth: 0,
                count: untagged.len() + broken.len(),
                collapsed: untagged_collapsed,
                icons: Vec::new(),
            });
            for index in untagged {
                let (id, name, runnable, _) = &self.macro_names[index];
                rows.push(MacroListRow::Macro {
                    id: *id,
                    name: name.clone(),
                    runnable: *runnable,
                    problem: false,
                    depth: 1,
                });
            }
            for name in broken {
                rows.push(MacroListRow::Broken { name, depth: 1 });
            }
        }
        self.macro_rows = rows;
    }

    pub(crate) fn macro_at(&self, path: &Path) -> Option<EntityId<kind::Macro>> {
        path.segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
    }

    pub(crate) fn duplicate_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let Some(target) = self.core.library.handle.library().target::<kind::Macro>(id) else {
            return;
        };
        let before = existing_macro_ids(self.core.library.handle.library());
        let scope = Path::macro_(id);
        if self.core.commit(vec![Op::duplicate(target)], &scope) {
            self.select_new_macro(&before);
        }
    }

    /// The settings' defaults for a new macro.
    fn new_macro_meta(&self) -> MacroMeta {
        let runtime = &self.core.settings.value.runtime;
        MacroMeta {
            keyboard_delay: DEFAULT_DELAY_MS.clamp(runtime.default_keyboard_delay_ms),
            mouse_delay: DEFAULT_DELAY_MS.clamp(runtime.default_mouse_delay_ms),
            hotkey_trigger: runtime.default_hotkey_trigger.effective(),
            ..MacroMeta::default()
        }
    }

    pub(crate) fn new_macro(&mut self) {
        let before = existing_macro_ids(self.core.library.handle.library());
        let scope = Path::root();
        let created = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("New Macro"),
            self.new_macro_meta(),
        );
        if self.core.commit(vec![created], &scope) {
            self.select_new_macro(&before);
        }
    }
}
