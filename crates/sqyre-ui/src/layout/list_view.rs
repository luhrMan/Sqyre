//! **The** selectable list / tree: [`ListView`] over `egui_ltreeview`.
//!
//! Callers describe rows as data ([`ListRow`]); the list owns filtering,
//! ordering, groups, selection sync, keyboard navigation, scroll-into-view,
//! row chrome (icon / thumbnail, elided label + hover, trailing text, badge),
//! context menus, and the empty state. Behavior: `docs/examples/ui/list-view.md`.

use std::cell::RefCell;
use std::hash::Hash;

use egui_ltreeview::{Action, DirPosition, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState};

/// Row key bound: cheap to clone, comparable, storable in egui memory.
pub trait ListKey: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static {}
impl<T: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static> ListKey for T {}

/// Tree node id: a group header (slash path) or a caller row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node<K> {
    /// Invisible flattened root so top-level rows have a drop parent.
    Root,
    Group(String),
    /// A row instance: the group path it sits in (`""` = top level) + its key.
    /// The same key may appear under several groups (multi-tag macros).
    Row(String, K),
}

/// Row density; a list uses one size for every row.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowSize {
    /// Text rows ([`crate::layout::metrics::list_row_height`]).
    #[default]
    Compact,
    /// Thumbnail rows (overlay faces, icon variants, log images): twice compact.
    Thumb,
}

impl RowSize {
    pub fn height(self, ui: &egui::Ui) -> f32 {
        let h = crate::layout::metrics::list_row_height(ui);
        match self {
            Self::Compact => h,
            Self::Thumb => 2.0 * h,
        }
    }
}

/// Row order: case-insensitive by label, or the caller's order (ranked / logical /
/// chronological). Groups follow the same rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListOrder {
    #[default]
    ByLabel,
    Given,
}

/// Leading row content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowLeading {
    /// Phosphor glyph.
    Icon(&'static str),
    /// Square thumbnail sized to the row.
    Image(egui::TextureId),
}

/// Corner badge on a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowBadge {
    Warn,
    Error,
}

/// One row, as data.
#[derive(Clone, Debug)]
pub struct ListRow<K> {
    pub key: K,
    pub label: String,
    keywords: Vec<String>,
    matched: Option<bool>,
    group: Option<String>,
    leading: Option<RowLeading>,
    trailing: Option<String>,
    badge: Option<RowBadge>,
    hover: Option<String>,
    weak: bool,
}

impl<K> ListRow<K> {
    pub fn new(key: K, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            keywords: Vec::new(),
            matched: None,
            group: None,
            leading: None,
            trailing: None,
            badge: None,
            hover: None,
            weak: false,
        }
    }

    /// This row's group path, if any.
    pub fn group_path(&self) -> Option<&str> {
        self.group.as_deref()
    }

    /// Dimmed label (e.g. a disabled overlay button).
    pub fn weak(mut self, weak: bool) -> Self {
        self.weak = weak;
        self
    }

    /// Extra search terms besides the label.
    pub fn keywords<S: Into<String>>(mut self, keywords: impl IntoIterator<Item = S>) -> Self {
        self.keywords = keywords.into_iter().map(Into::into).collect();
        self
    }

    /// Caller-decided filter match; replaces the label / keyword match.
    pub fn matched(mut self, matched: bool) -> Self {
        self.matched = Some(matched);
        self
    }

    /// Group path; `/` nests (`"tag/sub"`). The same key may appear under
    /// several groups (one `ListRow` per group): every copy highlights when
    /// selected and keeps its own hover / menu.
    pub fn group(mut self, path: impl Into<String>) -> Self {
        self.group = Some(path.into());
        self
    }

    pub fn icon(mut self, icon: &'static str) -> Self {
        self.leading = Some(RowLeading::Icon(icon));
        self
    }

    pub fn image(mut self, texture: egui::TextureId) -> Self {
        self.leading = Some(RowLeading::Image(texture));
        self
    }

    /// Weak right-aligned text (hotkey, count).
    pub fn trailing(mut self, text: impl Into<String>) -> Self {
        self.trailing = Some(text.into());
        self
    }

    pub fn badge(mut self, badge: Option<RowBadge>) -> Self {
        self.badge = badge;
        self
    }

    /// Hover body; the full label is prepended when the label is elided.
    pub fn hover(mut self, text: impl Into<String>) -> Self {
        self.hover = Some(text.into());
        self
    }

    /// Whether this row passes the filter `q` on its own (label, keywords,
    /// or caller match; group-path hits aside).
    pub fn matches_query(&self, q: &str) -> bool {
        self.matches(q)
    }

    fn matches(&self, q: &str) -> bool {
        if q.is_empty() {
            return true;
        }
        self.matched.unwrap_or_else(|| {
            crate::text::fuzzy_match_fold(q, &self.label)
                || self
                    .keywords
                    .iter()
                    .any(|k| crate::text::fuzzy_match_fold(q, k))
        })
    }
}

/// What happened this frame.
#[derive(Debug, PartialEq)]
pub struct ListResponse<K, A> {
    /// Primary row of a selection the user changed (click or keys); the
    /// last of [`Self::selection`]. Single-select callers store this.
    pub selected: Option<K>,
    /// Full new selection when the user changed it (multi-select callers).
    pub selection: Option<Vec<K>>,
    /// Row the pointer clicked this frame (even if it was already selected).
    pub clicked: Option<K>,
    /// Enter / double click on a row.
    pub activated: Option<K>,
    /// Context-menu result.
    pub action: Option<A>,
    /// Group header clicked in a [`ListView::select_groups`] list.
    pub group_clicked: Option<String>,
    /// Rows the user dropped somewhere ([`ListView::drag`]); caller applies it.
    pub moved: Option<ListMove<K>>,
    /// Rows shown under the current filter.
    pub visible: usize,
}

/// A finished drag: `rows` dropped into `group` (`None` = top level) at `at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListMove<K> {
    pub rows: Vec<K>,
    pub group: Option<String>,
    pub at: ListDrop<K>,
}

/// Where inside the target group the dragged rows land.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ListDrop<K> {
    First,
    Last,
    BeforeRow(K),
    AfterRow(K),
    BeforeGroup(String),
    AfterGroup(String),
}

type RowMenu<'a, K, A> = Box<dyn FnMut(&mut egui::Ui, &K) -> Option<A> + 'a>;
type GroupMenu<'a, A> = Box<dyn FnMut(&mut egui::Ui, &str) -> Option<A> + 'a>;
type RowLeadingFn<'a, K> = Box<dyn FnMut(&mut egui::Ui, &K, f32) + 'a>;
type RowTrailingFn<'a, K, A> = Box<dyn FnMut(&mut egui::Ui, &K) -> Option<A> + 'a>;
type RowHoverFn<'a, K> = Box<dyn FnMut(&mut egui::Ui, &egui::Response, &K) + 'a>;
type GroupIconsFn<'a> = dyn Fn(&str) -> Vec<egui::TextureId> + 'a;
type GroupIcons<'a> = Box<GroupIconsFn<'a>>;

/// **The** list constructor. See the module docs.
pub struct ListView<'a, K, A = ()> {
    id: egui::Id,
    size: RowSize,
    order: ListOrder,
    query: &'a str,
    noun: &'a str,
    selection: Vec<K>,
    multi: bool,
    keys: bool,
    row_menu: Option<RowMenu<'a, K, A>>,
    group_menu: Option<GroupMenu<'a, A>>,
    group_trailing: Option<GroupMenu<'a, A>>,
    group_icons: Option<GroupIcons<'a>>,
    compact_groups: bool,
    groups_open: bool,
    separators: bool,
    drag: bool,
    row_leading: Option<RowLeadingFn<'a, K>>,
    row_trailing: Option<RowTrailingFn<'a, K, A>>,
    row_hover: Option<RowHoverFn<'a, K>>,
    declared_groups: Vec<String>,
    select_groups: bool,
    selected_group: Option<String>,
    force_scroll: bool,
    ungrouped: Option<&'a str>,
    open_groups: Vec<String>,
    fit_content: bool,
}

impl<'a, K: ListKey, A> ListView<'a, K, A> {
    /// `noun` is the plural for the empty state ("settings", "macros").
    pub fn new(id: egui::Id, noun: &'a str) -> Self {
        Self {
            id,
            size: RowSize::Compact,
            order: ListOrder::ByLabel,
            query: "",
            noun,
            selection: Vec::new(),
            multi: false,
            keys: false,
            row_menu: None,
            group_menu: None,
            group_trailing: None,
            group_icons: None,
            compact_groups: false,
            groups_open: true,
            separators: false,
            drag: false,
            row_leading: None,
            row_trailing: None,
            row_hover: None,
            declared_groups: Vec::new(),
            select_groups: false,
            selected_group: None,
            force_scroll: false,
            ungrouped: None,
            open_groups: Vec::new(),
            fit_content: false,
        }
    }

    /// Groups open by default even when [`Self::groups_open`] is false (e.g.
    /// the latest log attempt). A user toggle still wins for the session.
    pub fn open_groups(mut self, paths: Vec<String>) -> Self {
        self.open_groups = paths;
        self
    }

    /// Take the rows' natural height instead of scrolling inside the given
    /// space — for a list inside a host's own scroll (e.g. the action logs,
    /// which also hold a card gallery and stick to the bottom).
    pub fn fit_content(mut self, fit: bool) -> Self {
        self.fit_content = fit;
        self
    }

    /// Put rows without a group under a trailing catch-all group with this
    /// label (e.g. "Untagged"); its path is `""` in group callbacks.
    pub fn ungrouped(mut self, label: &'a str) -> Self {
        self.ungrouped = Some(label);
        self
    }

    /// Custom leading content per row (e.g. a live overlay-button thumbnail);
    /// gets the row height. Replaces [`ListRow::icon`] / [`ListRow::image`].
    pub fn row_leading(mut self, leading: impl FnMut(&mut egui::Ui, &K, f32) + 'a) -> Self {
        self.row_leading = Some(Box::new(leading));
        self
    }

    /// Right-aligned widgets per row (e.g. a "Pick cells" button); returns an
    /// action when one is used.
    pub fn row_trailing(
        mut self,
        trailing: impl FnMut(&mut egui::Ui, &K) -> Option<A> + 'a,
    ) -> Self {
        self.row_trailing = Some(Box::new(trailing));
        self
    }

    /// Custom hover per row given the row's hover response (preview tooltips).
    pub fn row_hover(mut self, hover: impl FnMut(&mut egui::Ui, &egui::Response, &K) + 'a) -> Self {
        self.row_hover = Some(Box::new(hover));
        self
    }

    /// Groups that exist even without rows (e.g. a program with no points yet).
    /// Under a filter they show only when their path matches.
    pub fn groups<S: Into<String>>(mut self, paths: impl IntoIterator<Item = S>) -> Self {
        self.declared_groups = paths.into_iter().map(Into::into).collect();
        self
    }

    /// Group headers are selectable: a header click reports
    /// [`ListResponse::group_clicked`] instead of toggling; the chevron toggles.
    pub fn select_groups(mut self, select: bool) -> Self {
        self.select_groups = select;
        self
    }

    /// Highlighted group header when no row is selected.
    pub fn selected_group(mut self, path: Option<String>) -> Self {
        self.selected_group = path;
        self
    }

    /// Scroll the selection (row, else selected group) into view this frame,
    /// opening its groups (e.g. after the filter changes).
    pub fn scroll_to_selected(mut self, scroll: bool) -> Self {
        self.force_scroll = scroll;
        self
    }

    pub fn size(mut self, size: RowSize) -> Self {
        self.size = size;
        self
    }

    pub fn order(mut self, order: ListOrder) -> Self {
        self.order = order;
        self
    }

    /// Active filter text (typed into the panel's top-bar search field).
    pub fn query(mut self, query: &'a str) -> Self {
        self.query = query;
        self
    }

    /// Caller-owned single selection. Changing it from outside scrolls it into
    /// view once.
    pub fn selected(mut self, selected: Option<K>) -> Self {
        self.selection = selected.into_iter().collect();
        self
    }

    /// Caller-owned selection for a [`Self::multi_select`] list; the last key
    /// is the primary (scroll / key-navigation anchor).
    pub fn selection(mut self, selection: Vec<K>) -> Self {
        self.selection = selection;
        self
    }

    /// Allow ctrl / shift multi-selection (action tree). Off by default.
    pub fn multi_select(mut self, multi: bool) -> Self {
        self.multi = multi;
        self
    }

    /// Take ↑ / ↓ / Enter even when the list is not focused (e.g. while the
    /// panel's search field has focus). The focused list always takes them.
    pub fn keys(mut self, keys: bool) -> Self {
        self.keys = keys;
        self
    }

    pub fn row_menu(mut self, menu: impl FnMut(&mut egui::Ui, &K) -> Option<A> + 'a) -> Self {
        self.row_menu = Some(Box::new(menu));
        self
    }

    pub fn group_menu(mut self, menu: impl FnMut(&mut egui::Ui, &str) -> Option<A> + 'a) -> Self {
        self.group_menu = Some(Box::new(menu));
        self
    }

    /// Right-aligned widgets on each group header (e.g. a hotkey toggle);
    /// returns an action when one is used.
    pub fn group_trailing(
        mut self,
        trailing: impl FnMut(&mut egui::Ui, &str) -> Option<A> + 'a,
    ) -> Self {
        self.group_trailing = Some(Box::new(trailing));
        self
    }

    /// Leading icons per group path (e.g. program icons on a tag folder).
    pub fn group_icons(mut self, icons: impl Fn(&str) -> Vec<egui::TextureId> + 'a) -> Self {
        self.group_icons = Some(Box::new(icons));
        self
    }

    /// Icon-only group headers when a group has icons (label moves to hover).
    pub fn compact_groups(mut self, compact: bool) -> Self {
        self.compact_groups = compact;
        self
    }

    /// Whether groups start open before the user toggles them. Default open.
    pub fn groups_open(mut self, open: bool) -> Self {
        self.groups_open = open;
        self
    }

    /// Thin separators between rows.
    pub fn separators(mut self, separators: bool) -> Self {
        self.separators = separators;
        self
    }

    /// Let the user drag rows to reorder or into groups; see
    /// [`ListResponse::moved`].
    pub fn drag(mut self, drag: bool) -> Self {
        self.drag = drag;
        self
    }

    pub fn show(mut self, ui: &mut egui::Ui, rows: &[ListRow<K>]) -> ListResponse<K, A> {
        let q = self.query.trim();
        let mut level = build_level(rows, q, self.order, &self.declared_groups);
        if let Some(label) = self.ungrouped {
            if !level.rows.is_empty() {
                let loose = std::mem::take(&mut level.rows);
                level.groups.push(Group {
                    path: String::new(),
                    label: label.to_owned(),
                    level: Level {
                        groups: Vec::new(),
                        rows: loose,
                    },
                });
            }
        }
        let visible = level.row_count();
        let mut out = ListResponse {
            selected: None,
            selection: None,
            clicked: None,
            activated: None,
            action: None,
            group_clicked: None,
            moved: None,
            visible,
        };
        if visible == 0 && level.groups.is_empty() {
            crate::widgets::list_vacancy(ui, q, 0, self.noun);
            return out;
        }

        // A filter shows every matching group open without touching the
        // user's own open / closed state.
        let state_id = if q.is_empty() {
            self.id.with("tree")
        } else {
            self.id.with("tree_filtered")
        };
        let mut state = TreeViewState::<Node<K>>::load(ui, state_id).unwrap_or_default();
        let set_all = ui.data_mut(|d| d.remove_temp::<bool>(set_all_id(self.id)));
        level.for_each_group(&mut |path| {
            if !q.is_empty() {
                state.set_openness(Node::Group(path.to_owned()), true);
            } else if let Some(open) = set_all {
                state.set_openness(Node::Group(path.to_owned()), open);
            }
        });
        let default_open = self.groups_open || !q.is_empty();
        let open_groups = std::mem::take(&mut self.open_groups);
        let opens = |path: &str| default_open || open_groups.iter().any(|g| g == path);
        let is_open = |state: &TreeViewState<Node<K>>, path: &str| {
            state
                .is_open(&Node::Group(path.to_owned()))
                .unwrap_or_else(|| opens(path))
        };

        let last_id = self.id.with("last_selected");
        let last = ui.data(|d| d.get_temp::<Option<K>>(last_id)).flatten();
        let primary = self.selection.last().cloned();
        let mut scroll = self.force_scroll || (primary.is_some() && primary != last);
        let mut selection = self.selection;
        let mut order = level.visible_order(rows, &|p| is_open(&state, p));
        if self.keys {
            let mut row_keys: Vec<&K> = Vec::new();
            for k in order.iter().filter_map(Node::row) {
                if !row_keys.contains(&k) {
                    row_keys.push(k);
                }
            }
            if let Some(nav) = key_nav(ui, &row_keys, primary.as_ref()) {
                match nav {
                    KeyNav::Move(k) => {
                        selection = vec![k.clone()];
                        out.selection = Some(selection.clone());
                        out.selected = Some(k);
                        scroll = true;
                    }
                    KeyNav::Activate(k) => out.activated = Some(k),
                }
            }
        }
        let current = selection.last().cloned();
        if scroll {
            // Open the groups around the scroll target so it is painted.
            let group_path = match &current {
                Some(k) => rows
                    .iter()
                    .find(|r| r.key == *k)
                    .and_then(|r| r.group.clone()),
                None => self
                    .selected_group
                    .as_deref()
                    .and_then(|g| g.rsplit_once('/'))
                    .map(|(parent, _)| parent.to_owned()),
            };
            let group_path = match (group_path, &current) {
                (None, Some(_)) if self.ungrouped.is_some() => Some(String::new()),
                (path, _) => path,
            };
            if let Some(path) = group_path {
                if path.is_empty() {
                    state.set_openness(Node::Group(String::new()), true);
                }
                for prefix in path_prefixes(&path) {
                    state.set_openness(Node::Group(prefix.to_owned()), true);
                }
                order = level.visible_order(rows, &|p| is_open(&state, p));
            }
        }
        let target = match &current {
            Some(k) => order.iter().find(|n| n.row() == Some(k)).cloned(),
            None => self.selected_group.clone().map(Node::Group),
        };
        // Every instance of a selected key highlights (all groups, open or not).
        let instances = level.visible_order(rows, &|_| true);
        let shown_nodes = |sel: &[K]| -> Vec<Node<K>> {
            if sel.is_empty() {
                self.selected_group
                    .clone()
                    .map(Node::Group)
                    .into_iter()
                    .collect()
            } else {
                instances
                    .iter()
                    .filter(|n| n.row().is_some_and(|k| sel.contains(k)))
                    .cloned()
                    .collect()
            }
        };
        state.set_selected(shown_nodes(&selection));

        let row_h = self.size.height(ui);
        let action = RefCell::new(None);
        let row_menu = self.row_menu.map(RefCell::new);
        let group_menu = self.group_menu.map(RefCell::new);
        let group_trailing = self.group_trailing.map(RefCell::new);
        let row_leading = self.row_leading.map(RefCell::new);
        let row_trailing = self.row_trailing.map(RefCell::new);
        let row_hover = self.row_hover.map(RefCell::new);
        let hooks = Hooks {
            row: row_menu.as_ref(),
            group: group_menu.as_ref(),
            trailing: group_trailing.as_ref(),
            icons: self.group_icons.as_deref(),
            row_leading: row_leading.as_ref(),
            row_trailing: row_trailing.as_ref(),
            row_hover: row_hover.as_ref(),
            compact: self.compact_groups,
            default_open: &opens,
            drag: self.drag,
            separators: self.separators,
            row_h,
            out: &action,
        };
        let id = self.id;
        let fit = self.fit_content;
        let mut paint_tree = |ui: &mut egui::Ui| {
            let (resp, actions) = TreeView::new(id.with("view"))
                .allow_multi_selection(self.multi)
                .allow_drag_and_drop(self.drag)
                .default_node_height(Some(row_h))
                .show_state(ui, &mut state, |builder| {
                    builder.node(
                        NodeBuilder::dir(Node::Root)
                            .flatten(true)
                            .drop_allowed(self.drag)
                            .default_open(true),
                    );
                    level.build("", builder, rows, &hooks);
                    builder.close_dir();
                });
            if scroll {
                if let Some(idx) = target
                    .as_ref()
                    .and_then(|t| order.iter().position(|n| n == t))
                {
                    let pitch = resp.rect.height() / order.len().max(1) as f32;
                    let top = resp.rect.top() + pitch * idx as f32;
                    ui.scroll_to_rect(
                        egui::Rect::from_x_y_ranges(resp.rect.x_range(), top..=top + pitch),
                        Some(egui::Align::Center),
                    );
                }
            }
            (actions, resp.clicked())
        };
        let actions = if fit {
            paint_tree(ui)
        } else {
            crate::layout::sqyre_scroll_area(
                crate::layout::ScrollAxis::Vertical,
                crate::layout::DragScroll::Never,
            )
            .id_salt(id.with("scroll"))
            .show(ui, paint_tree)
            .inner
        };
        let (actions, tree_clicked) = actions;

        for a in actions {
            match a {
                Action::SetSelected(sel) => {
                    let mut rows_sel: Vec<K> = Vec::new();
                    for k in sel.iter().filter_map(Node::row) {
                        if !rows_sel.contains(k) {
                            rows_sel.push(k.clone());
                        }
                    }
                    if rows_sel.is_empty() {
                        if let Some(Node::Group(path)) = sel.last() {
                            if self.select_groups {
                                out.group_clicked = Some(path.clone());
                            } else {
                                // Header click toggles the group; selection stays.
                                let open = is_open(&state, path);
                                state.set_openness(Node::Group(path.clone()), !open);
                            }
                        }
                        state.set_selected(shown_nodes(&selection));
                    } else if rows_sel != selection {
                        out.selected = rows_sel.last().cloned();
                        out.selection = Some(rows_sel);
                    }
                }
                Action::Move(dnd) => out.moved = list_move(dnd.source, dnd.target, dnd.position),
                Action::Activate(act) => {
                    if let Some(Node::Row(_, k)) = act.selected.first() {
                        out.activated = Some(k.clone());
                    }
                }
                _ => {}
            }
        }
        if tree_clicked {
            out.clicked = state.selected().iter().rev().find_map(Node::row).cloned();
        }
        let mut any_closed = false;
        level.for_each_group(&mut |p| any_closed |= !is_open(&state, p));
        ui.data_mut(|d| d.insert_temp(any_closed_id(self.id), any_closed));
        state.store(ui, state_id);
        let shown = out.selected.clone().or(current);
        ui.data_mut(|d| d.insert_temp(last_id, shown));
        out.action = action.into_inner();
        out
    }
}

/// Move keyboard focus into list `id` (e.g. Enter from the panel search field).
pub fn focus_list(ctx: &egui::Context, id: egui::Id) {
    ctx.memory_mut(|m| m.request_focus(id.with("view")));
}

/// Expand-all / collapse-all icon button for list `id`: expands when any group
/// visible under the filter is closed, else collapses. Reflects the list's
/// previous frame.
pub fn expand_collapse_all_button(ui: &mut egui::Ui, id: egui::Id) {
    let any_closed = ui
        .data(|d| d.get_temp::<bool>(any_closed_id(id)))
        .unwrap_or(false);
    let (icon, tip) = if any_closed {
        (egui_phosphor::regular::TREE_VIEW, "Expand all")
    } else {
        (
            egui_phosphor::regular::SQUARE_SPLIT_VERTICAL,
            "Collapse all",
        )
    };
    if crate::widgets::icon_button(ui, icon, tip).clicked() {
        set_all_groups_open(ui.ctx(), id, any_closed);
    }
}

fn any_closed_id(id: egui::Id) -> egui::Id {
    id.with("any_group_closed")
}

/// `"a/b/c"` → `["a", "a/b", "a/b/c"]`.
fn path_prefixes(path: &str) -> impl Iterator<Item = &str> {
    path.match_indices('/')
        .map(move |(i, _)| &path[..i])
        .chain((!path.is_empty()).then_some(path))
}

impl<K> Node<K> {
    fn row(&self) -> Option<&K> {
        match self {
            Node::Row(_, k) => Some(k),
            Node::Root | Node::Group(_) => None,
        }
    }
}

/// Open (`true`) or close every group visible under the list's current filter;
/// applied on the list's next [`ListView::show`].
pub fn set_all_groups_open(ctx: &egui::Context, id: egui::Id, open: bool) {
    ctx.data_mut(|d| d.insert_temp(set_all_id(id), open));
}

fn set_all_id(id: egui::Id) -> egui::Id {
    id.with("set_all_open")
}

enum KeyNav<K> {
    Move(K),
    Activate(K),
}

fn key_nav<K: Clone + PartialEq>(
    ui: &mut egui::Ui,
    rows: &[&K],
    selected: Option<&K>,
) -> Option<KeyNav<K>> {
    let pos = selected.and_then(|s| rows.iter().position(|k| *k == s));
    let take = |ui: &mut egui::Ui, key| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key));
    if take(ui, egui::Key::ArrowDown) {
        let next = pos.map_or(0, |p| (p + 1).min(rows.len() - 1));
        return Some(KeyNav::Move(rows[next].clone()));
    }
    if take(ui, egui::Key::ArrowUp) {
        let prev = pos.map_or(0, |p| p.saturating_sub(1));
        return Some(KeyNav::Move(rows[prev].clone()));
    }
    if take(ui, egui::Key::Enter) {
        return pos.map(|p| KeyNav::Activate(rows[p].clone()));
    }
    None
}

/// Translate a tree drop into a [`ListMove`]; drops of only group headers
/// (or onto a row) are ignored.
fn list_move<K: Clone>(
    source: Vec<Node<K>>,
    target: Node<K>,
    position: DirPosition<Node<K>>,
) -> Option<ListMove<K>> {
    let rows: Vec<K> = source
        .into_iter()
        .filter_map(|n| match n {
            Node::Row(_, k) => Some(k),
            Node::Root | Node::Group(_) => None,
        })
        .collect();
    if rows.is_empty() {
        return None;
    }
    let group = match target {
        Node::Root => None,
        Node::Group(path) => Some(path),
        Node::Row(..) => return None,
    };
    let at = match position {
        DirPosition::First => ListDrop::First,
        DirPosition::Last => ListDrop::Last,
        DirPosition::Before(Node::Row(_, k)) => ListDrop::BeforeRow(k),
        DirPosition::After(Node::Row(_, k)) => ListDrop::AfterRow(k),
        DirPosition::Before(Node::Group(g)) => ListDrop::BeforeGroup(g),
        DirPosition::After(Node::Group(g)) => ListDrop::AfterGroup(g),
        DirPosition::Before(Node::Root) | DirPosition::After(Node::Root) => return None,
    };
    Some(ListMove { rows, group, at })
}

/// Per-show painting hooks shared by every node.
struct Hooks<'m, 'a, K, A> {
    row: Option<&'m RefCell<RowMenu<'a, K, A>>>,
    group: Option<&'m RefCell<GroupMenu<'a, A>>>,
    trailing: Option<&'m RefCell<GroupMenu<'a, A>>>,
    icons: Option<&'m GroupIconsFn<'a>>,
    row_leading: Option<&'m RefCell<RowLeadingFn<'a, K>>>,
    row_trailing: Option<&'m RefCell<RowTrailingFn<'a, K, A>>>,
    row_hover: Option<&'m RefCell<RowHoverFn<'a, K>>>,
    compact: bool,
    default_open: &'m dyn Fn(&str) -> bool,
    drag: bool,
    separators: bool,
    row_h: f32,
    out: &'m RefCell<Option<A>>,
}

/// One tree level: groups (each with its subtree) then rows (indices into the
/// caller's slice), already filtered and ordered.
#[derive(Debug, Default)]
struct Level {
    groups: Vec<Group>,
    rows: Vec<usize>,
}

#[derive(Debug)]
struct Group {
    path: String,
    label: String,
    level: Level,
}

fn build_level<K>(rows: &[ListRow<K>], q: &str, order: ListOrder, declared: &[String]) -> Level {
    let group_hit = |path: Option<&str>| {
        path.is_some_and(|p| !p.is_empty() && crate::text::fuzzy_match_fold(q, p))
    };
    let mut idx: Vec<usize> = (0..rows.len())
        .filter(|&i| rows[i].matches(q) || group_hit(rows[i].group.as_deref()))
        .collect();
    if order == ListOrder::ByLabel {
        idx.sort_by(|&a, &b| crate::macro_meta::cmp_display_name(&rows[a].label, &rows[b].label));
    }
    let mut root = Level::default();
    for path in declared {
        if q.is_empty() || group_hit(Some(path)) {
            let _ = root.group_mut(path);
        }
    }
    for i in idx {
        root.group_mut(rows[i].group.as_deref().unwrap_or(""))
            .rows
            .push(i);
    }
    if order == ListOrder::ByLabel {
        root.sort_groups();
    }
    root
}

impl Level {
    /// The level for `path` (created on demand); `""` is this level.
    fn group_mut(&mut self, path: &str) -> &mut Level {
        let mut level = self;
        let mut full = String::new();
        for seg in path.split('/').filter(|s| !s.is_empty()) {
            if !full.is_empty() {
                full.push('/');
            }
            full.push_str(seg);
            let pos = match level.groups.iter().position(|g| g.path == full) {
                Some(p) => p,
                None => {
                    level.groups.push(Group {
                        path: full.clone(),
                        label: seg.to_owned(),
                        level: Level::default(),
                    });
                    level.groups.len() - 1
                }
            };
            level = &mut level.groups[pos].level;
        }
        level
    }

    fn visible_order<K: Clone>(
        &self,
        rows: &[ListRow<K>],
        is_open: &dyn Fn(&str) -> bool,
    ) -> Vec<Node<K>> {
        let mut out = Vec::new();
        self.visible_nodes("", rows, is_open, &mut out);
        out
    }

    fn sort_groups(&mut self) {
        self.groups
            .sort_by(|a, b| crate::macro_meta::cmp_display_name(&a.label, &b.label));
        for g in &mut self.groups {
            g.level.sort_groups();
        }
    }

    fn row_count(&self) -> usize {
        self.rows.len()
            + self
                .groups
                .iter()
                .map(|g| g.level.row_count())
                .sum::<usize>()
    }

    fn for_each_group(&self, f: &mut impl FnMut(&str)) {
        for g in &self.groups {
            f(&g.path);
            g.level.for_each_group(f);
        }
    }

    /// Painted order (groups first, then rows), skipping closed subtrees.
    fn visible_nodes<K: Clone>(
        &self,
        path: &str,
        rows: &[ListRow<K>],
        is_open: &dyn Fn(&str) -> bool,
        out: &mut Vec<Node<K>>,
    ) {
        for g in &self.groups {
            out.push(Node::Group(g.path.clone()));
            if is_open(&g.path) {
                g.level.visible_nodes(&g.path, rows, is_open, out);
            }
        }
        out.extend(
            self.rows
                .iter()
                .map(|&i| Node::Row(path.to_owned(), rows[i].key.clone())),
        );
    }

    fn build<K: ListKey, A>(
        &self,
        path: &str,
        builder: &mut TreeViewBuilder<'_, Node<K>>,
        rows: &[ListRow<K>],
        hooks: &Hooks<'_, '_, K, A>,
    ) {
        let row_h = hooks.row_h;
        for g in &self.groups {
            let count = g.level.row_count();
            let icons = hooks.icons.map(|f| f(&g.path)).unwrap_or_default();
            let (label, path) = (g.label.as_str(), g.path.as_str());
            let mut node = NodeBuilder::dir(Node::Group(g.path.clone()))
                .default_open((hooks.default_open)(&g.path))
                .drop_allowed(hooks.drag)
                .height(row_h)
                .label_ui(move |ui| {
                    if let Some(a) = paint_group(ui, label, path, count, &icons, hooks) {
                        *hooks.out.borrow_mut() = Some(a);
                    }
                });
            if let Some(menu) = hooks.group {
                let out = hooks.out;
                node = node.context_menu(move |ui| {
                    if let Some(a) = (menu.borrow_mut())(ui, path) {
                        *out.borrow_mut() = Some(a);
                        ui.close();
                    }
                });
            }
            builder.node(node);
            g.level.build(&g.path, builder, rows, hooks);
            builder.close_dir();
        }
        for (n, &i) in self.rows.iter().enumerate() {
            let row = &rows[i];
            let separator = hooks.separators && n > 0;
            let mut node = NodeBuilder::leaf(Node::Row(path.to_owned(), row.key.clone()))
                .activatable(true)
                .height(row_h)
                .label_ui(move |ui| {
                    if separator {
                        let r = ui.max_rect();
                        ui.painter().hline(
                            r.x_range(),
                            r.top(),
                            ui.visuals().widgets.noninteractive.bg_stroke,
                        );
                    }
                    if let Some(a) = paint_row(ui, row, hooks) {
                        *hooks.out.borrow_mut() = Some(a);
                    }
                });
            if let Some(menu) = hooks.row {
                let out = hooks.out;
                node = node.context_menu(move |ui| {
                    if let Some(a) = (menu.borrow_mut())(ui, &row.key) {
                        *out.borrow_mut() = Some(a);
                        ui.close();
                    }
                });
            }
            builder.node(node);
        }
    }
}

/// Group header: [icons] + strong label (elided) + count, trailing widgets right.
fn paint_group<K, A>(
    ui: &mut egui::Ui,
    label: &str,
    path: &str,
    count: usize,
    icons: &[egui::TextureId],
    hooks: &Hooks<'_, '_, K, A>,
) -> Option<A> {
    let mut action = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let Some(trailing) = hooks.trailing {
            action = (trailing.borrow_mut())(ui, path);
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let hide_name = hooks.compact && !icons.is_empty();
            let side = crate::layout::metrics::ICON_SIZE;
            for &tex in icons {
                let icon = ui.add(
                    egui::Image::new((tex, egui::Vec2::splat(side)))
                        .fit_to_exact_size(egui::Vec2::splat(side))
                        .sense(egui::Sense::hover()),
                );
                if hide_name {
                    icon.on_hover_text(label);
                }
            }
            let count_text = crate::layout::count_text(count);
            if !hide_name {
                let count_w = crate::text::text_width(ui, &count_text, egui::TextStyle::Body);
                let budget =
                    (ui.available_width() - count_w - ui.spacing().item_spacing.x).max(0.0);
                let font = egui::TextStyle::Body.resolve(ui.style());
                let elided = crate::text::elide::elide_to_width(ui, label, budget, font);
                let resp = ui.add(
                    egui::Label::new(egui::RichText::new(elided.text).strong()).selectable(false),
                );
                crate::text::elide::text_hover_if(resp, label, elided.elided);
            }
            crate::layout::count_suffix(ui, count);
        });
    });
    action
}

/// Row: [leading] label (elided) … [trailing text] [trailing widgets].
fn paint_row<K: ListKey, A>(
    ui: &mut egui::Ui,
    row: &ListRow<K>,
    hooks: &Hooks<'_, '_, K, A>,
) -> Option<A> {
    let rect = ui.max_rect();
    // Hover-only and registered first: a click sense would steal the tree's
    // selection clicks, and later trailing widgets stay on top of it.
    let hover = ui.interact(
        rect,
        ui.id().with(("list_row_hover", &row.group, &row.key)),
        egui::Sense::hover(),
    );
    let row_h = hooks.row_h;
    if let Some(leading) = hooks.row_leading {
        (leading.borrow_mut())(ui, &row.key, row_h);
    } else {
        match row.leading {
            Some(RowLeading::Icon(icon)) => {
                ui.add(egui::Label::new(icon).selectable(false));
            }
            Some(RowLeading::Image(tex)) => {
                let side = (row_h - 4.0).max(1.0);
                ui.add(egui::Image::new((tex, egui::vec2(side, side))));
            }
            None => {}
        }
    }
    let mut action = None;
    let mut elided = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if let Some(trailing) = hooks.row_trailing {
            action = (trailing.borrow_mut())(ui, &row.key);
        }
        if let Some(t) = &row.trailing {
            ui.add(egui::Label::new(egui::RichText::new(t).weak()).selectable(false));
        }
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let font = egui::TextStyle::Body.resolve(ui.style());
            let e = crate::text::elide::elide_to_width(ui, &row.label, ui.available_width(), font);
            let mut text = egui::RichText::new(&e.text);
            if row.weak {
                text = text.weak();
            }
            ui.add(egui::Label::new(text).selectable(false));
            elided = Some(e.elided);
        });
    });
    let tip = match (elided.unwrap_or(false), &row.hover) {
        (true, Some(h)) => Some(format!("{}\n\n{h}", row.label)),
        (true, None) => Some(row.label.clone()),
        (false, Some(h)) => Some(h.clone()),
        (false, None) => None,
    };
    let hover = match tip {
        Some(tip) => hover.on_hover_text(tip),
        None => hover,
    };
    if let Some(on_hover) = hooks.row_hover {
        (on_hover.borrow_mut())(ui, &hover, &row.key);
    }
    match row.badge {
        Some(RowBadge::Warn) => crate::widgets::warn_badge(ui, rect),
        Some(RowBadge::Error) => crate::widgets::error_badge(ui, rect),
        None => {}
    }
    action
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<ListRow<u32>> {
        vec![
            ListRow::new(1, "beta").group("tools"),
            ListRow::new(2, "Alpha").group("tools/sub"),
            ListRow::new(3, "gamma"),
            ListRow::new(4, "Bob").keywords(["hidden-word"]),
        ]
    }

    fn keys(level: &Level, rows: &[ListRow<u32>]) -> Vec<Node<u32>> {
        strip(level.visible_order(rows, &|_| true))
    }

    /// Drop row instance paths so expectations read as keys.
    fn strip(nodes: Vec<Node<u32>>) -> Vec<Node<u32>> {
        nodes
            .into_iter()
            .map(|n| match n {
                Node::Row(_, k) => row(k),
                other => other,
            })
            .collect()
    }

    fn row(k: u32) -> Node<u32> {
        Node::Row(String::new(), k)
    }

    #[test]
    fn drop_into_group_reports_rows_only() {
        let m = list_move(
            vec![row(1), Node::Group("g".into())],
            Node::Group("tools".into()),
            DirPosition::Before(row(2)),
        );
        assert_eq!(
            m,
            Some(ListMove {
                rows: vec![1],
                group: Some("tools".into()),
                at: ListDrop::BeforeRow(2),
            })
        );
        let top = list_move(vec![row(3)], Node::Root, DirPosition::Last);
        assert_eq!(top.map(|m| m.group), Some(None));
        assert_eq!(
            list_move::<u32>(
                vec![Node::Group("g".into())],
                Node::Root,
                DirPosition::First
            ),
            None
        );
    }

    #[test]
    fn groups_nest_and_sort_before_rows() {
        let rows = rows();
        let level = build_level(&rows, "", ListOrder::ByLabel, &[]);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("tools".into()),
                Node::Group("tools/sub".into()),
                row(2),
                row(1),
                row(4),
                row(3),
            ]
        );
    }

    #[test]
    fn given_order_keeps_caller_order() {
        let rows = vec![ListRow::new(1, "z"), ListRow::new(2, "a")];
        let level = build_level(&rows, "", ListOrder::Given, &[]);
        assert_eq!(keys(&level, &rows), vec![row(1), row(2)]);
    }

    #[test]
    fn filter_hides_empty_groups_and_matches_keywords() {
        let rows = rows();
        let level = build_level(&rows, "hidden", ListOrder::ByLabel, &[]);
        assert_eq!(keys(&level, &rows), vec![row(4)]);
        let level = build_level(&rows, "alp", ListOrder::ByLabel, &[]);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("tools".into()),
                Node::Group("tools/sub".into()),
                row(2),
            ]
        );
    }

    #[test]
    fn group_name_match_reveals_all_its_rows() {
        let rows = rows();
        let level = build_level(&rows, "too", ListOrder::ByLabel, &[]);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("tools".into()),
                Node::Group("tools/sub".into()),
                row(2),
                row(1),
            ]
        );
    }

    #[test]
    fn declared_groups_show_empty_and_filter_by_path() {
        let rows = vec![ListRow::new(1, "pt").group("Beta")];
        let declared = vec!["Alpha".to_owned(), "Beta".to_owned()];
        let level = build_level(&rows, "", ListOrder::Given, &declared);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("Alpha".into()),
                Node::Group("Beta".into()),
                row(1)
            ]
        );
        let level = build_level(&rows, "alp", ListOrder::Given, &declared);
        assert_eq!(keys(&level, &rows), vec![Node::Group("Alpha".into())]);
    }

    #[test]
    fn path_prefixes_walk_each_ancestor() {
        assert_eq!(
            path_prefixes("a/b/c").collect::<Vec<_>>(),
            vec!["a", "a/b", "a/b/c"]
        );
        assert_eq!(path_prefixes("").count(), 0);
    }

    #[test]
    fn scroll_to_selected_opens_the_rows_group() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let rows = rows();
        set_all_groups_open(&ctx, egui::Id::new("test_list"), false);
        let _ = run(&ctx, Vec::new(), &rows, "", None);
        // Selecting a row inside closed groups opens them; ↓ then moves past it.
        let _ = run(&ctx, Vec::new(), &rows, "", Some(2));
        let r = run(&ctx, vec![key(egui::Key::ArrowDown)], &rows, "", Some(2));
        assert_eq!(r.selected, Some(1));
    }

    #[test]
    fn repeated_key_paints_once_per_group_and_keys_skip_the_copy() {
        let rows = vec![
            ListRow::new(1, "multi").group("a"),
            ListRow::new(1, "multi").group("b"),
            ListRow::new(2, "next").group("b"),
        ];
        let level = build_level(&rows, "", ListOrder::ByLabel, &[]);
        let order = level.visible_order(&rows, &|_| true);
        assert!(order.contains(&Node::Row("a".into(), 1)));
        assert!(order.contains(&Node::Row("b".into(), 1)));
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        // ↓ from the first copy lands on the next distinct key, not the copy.
        let r = run(&ctx, vec![key(egui::Key::ArrowDown)], &rows, "", Some(1));
        assert_eq!(r.selected, Some(2));
    }

    #[test]
    fn clicking_the_selected_row_still_reports_a_click() {
        use egui_kittest::kittest::Queryable;
        let rows = vec![ListRow::new(1u32, "alpha"), ListRow::new(2, "beta")];
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, clicked: &mut Option<u32>| {
                let out = ListView::<u32>::new(egui::Id::new("click_list"), "things")
                    .selected(Some(1))
                    .show(ui, &rows);
                *clicked = out.clicked.or(*clicked);
            },
            None,
        );
        harness.run();
        harness.get_by_label("alpha").click();
        harness.run();
        assert_eq!(*harness.state(), Some(1));
    }

    #[test]
    fn matched_overrides_label_match() {
        let rows = vec![
            ListRow::new(1, "alpha").matched(false),
            ListRow::new(2, "zzz").matched(true),
        ];
        let level = build_level(&rows, "alpha", ListOrder::Given, &[]);
        assert_eq!(keys(&level, &rows), vec![row(2)]);
    }

    #[test]
    fn closed_group_hides_its_rows_from_visible_order() {
        let rows = rows();
        let level = build_level(&rows, "", ListOrder::ByLabel, &[]);
        let out = strip(level.visible_order(&rows, &|p| p != "tools"));
        assert_eq!(out, vec![Node::Group("tools".into()), row(4), row(3)]);
    }

    #[test]
    fn open_groups_open_only_the_listed_groups() {
        let rows = vec![
            ListRow::new(1u32, "early").group("Attempt 1"),
            ListRow::new(2u32, "late").group("Attempt 2"),
        ];
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = ListView::<u32>::new(egui::Id::new("open_groups"), "entries")
                .order(ListOrder::Given)
                .groups_open(false)
                .open_groups(vec!["Attempt 2".into()])
                .fit_content(true)
                .show(ui, &rows);
        });
        output.textures_delta.clear();
        let texts: Vec<String> = output
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        assert!(texts.iter().any(|t| t == "late"), "{texts:?}");
        assert!(!texts.iter().any(|t| t == "early"), "{texts:?}");
    }

    fn run(
        ctx: &egui::Context,
        events: Vec<egui::Event>,
        rows: &[ListRow<u32>],
        q: &str,
        selected: Option<u32>,
    ) -> ListResponse<u32, ()> {
        let mut out = None;
        let raw = egui::RawInput {
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(raw, |ui| {
            out = Some(
                ListView::new(egui::Id::new("test_list"), "things")
                    .query(q)
                    .selected(selected)
                    .keys(true)
                    .show(ui, rows),
            );
        });
        output.textures_delta.clear();
        out.expect("list painted")
    }

    fn key(k: egui::Key) -> egui::Event {
        egui::Event::Key {
            key: k,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn arrow_down_moves_selection_in_painted_order() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let rows = rows();
        let r = run(&ctx, vec![key(egui::Key::ArrowDown)], &rows, "", Some(2));
        assert_eq!(r.selected, Some(1));
        let r = run(&ctx, vec![key(egui::Key::ArrowUp)], &rows, "", Some(1));
        assert_eq!(r.selected, Some(2));
        let r = run(&ctx, vec![key(egui::Key::Enter)], &rows, "", Some(3));
        assert_eq!(r.activated, Some(3));
        assert_eq!(r.visible, 4);
    }

    #[test]
    fn multi_select_list_keeps_caller_selection_and_keys_collapse_to_one() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let rows = rows();
        let mut out = None;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![key(egui::Key::ArrowDown)],
                ..Default::default()
            },
            |ui| {
                out = Some(
                    ListView::<u32>::new(egui::Id::new("multi_list"), "things")
                        .multi_select(true)
                        .selection(vec![2, 1])
                        .keys(true)
                        .show(ui, &rows),
                );
            },
        );
        output.textures_delta.clear();
        let r = out.expect("list painted");
        // Primary is the last key (1); ↓ moves to the next painted row (Bob).
        assert_eq!(r.selected, Some(4));
        assert_eq!(r.selection, Some(vec![4]));
    }

    #[test]
    fn filtered_to_nothing_reports_no_visible_rows() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let r = run(&ctx, Vec::new(), &rows(), "qqqq", None);
        assert_eq!(r.visible, 0);
        assert_eq!(r.selected, None);
    }

    #[test]
    fn collapse_all_closes_groups_and_hides_rows_from_keys() {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let rows = rows();
        set_all_groups_open(&ctx, egui::Id::new("test_list"), false);
        let _ = run(&ctx, Vec::new(), &rows, "", None);
        // tools is closed: ↓ from nothing selects the first visible row (Bob).
        let r = run(&ctx, vec![key(egui::Key::ArrowDown)], &rows, "", None);
        assert_eq!(r.selected, Some(4));
    }
}
