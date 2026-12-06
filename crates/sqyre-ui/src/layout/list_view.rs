//! **The** selectable list / tree: [`ListView`] over `egui_ltreeview`.
//!
//! Callers describe rows as data ([`ListRow`]); the list owns filtering,
//! ordering, groups, selection sync, keyboard navigation, scroll-into-view,
//! row chrome (icon / thumbnail, elided label + hover, trailing text, badge),
//! context menus, and the empty state. Behavior: `docs/examples/ui/list-view.md`.

use std::cell::RefCell;
use std::hash::Hash;

use egui_ltreeview::{Action, NodeBuilder, TreeView, TreeViewBuilder, TreeViewState};

/// Row key bound: cheap to clone, comparable, storable in egui memory.
pub trait ListKey: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static {}
impl<T: Clone + Eq + Hash + std::fmt::Debug + Send + Sync + 'static> ListKey for T {}

/// Tree node id: a group header (slash path) or a caller row.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Node<K> {
    Group(String),
    Row(K),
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
        }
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

    /// Group path; `/` nests (`"tag/sub"`). A row may appear once per group,
    /// so callers give each copy a distinct key.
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
    /// Enter / double click on a row.
    pub activated: Option<K>,
    /// Context-menu result.
    pub action: Option<A>,
    /// Rows shown under the current filter.
    pub visible: usize,
}

type RowMenu<'a, K, A> = Box<dyn FnMut(&mut egui::Ui, &K) -> Option<A> + 'a>;
type GroupMenu<'a, A> = Box<dyn FnMut(&mut egui::Ui, &str) -> Option<A> + 'a>;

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
        }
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

    pub fn show(self, ui: &mut egui::Ui, rows: &[ListRow<K>]) -> ListResponse<K, A> {
        let q = self.query.trim();
        let level = build_level(rows, q, self.order);
        let visible = level.row_count();
        let mut out = ListResponse {
            selected: None,
            selection: None,
            activated: None,
            action: None,
            visible,
        };
        if visible == 0 {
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
        let is_open = |state: &TreeViewState<Node<K>>, path: &str| {
            state.is_open(&Node::Group(path.to_owned())).unwrap_or(true)
        };

        let mut order = Vec::new();
        level.visible_nodes(rows, &|p| is_open(&state, p), &mut order);
        let row_keys: Vec<&K> = order
            .iter()
            .filter_map(|n| match n {
                Node::Row(k) => Some(k),
                Node::Group(_) => None,
            })
            .collect();

        let last_id = self.id.with("last_selected");
        let last = ui.data(|d| d.get_temp::<Option<K>>(last_id)).flatten();
        let primary = self.selection.last().cloned();
        let mut scroll = primary.is_some() && primary != last;
        let mut selection = self.selection;
        if self.keys {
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
        let selected_nodes = |sel: &[K]| sel.iter().cloned().map(Node::Row).collect::<Vec<_>>();
        state.set_selected(selected_nodes(&selection));

        let row_h = self.size.height(ui);
        let action = RefCell::new(None);
        let row_menu = self.row_menu.map(RefCell::new);
        let group_menu = self.group_menu.map(RefCell::new);
        let menus = Menus {
            row: row_menu.as_ref(),
            group: group_menu.as_ref(),
            out: &action,
        };
        let id = self.id;
        let (tree_rect, actions) = crate::layout::sqyre_scroll_area(
            crate::layout::ScrollAxis::Vertical,
            crate::layout::DragScroll::Never,
        )
        .id_salt(id.with("scroll"))
        .show(ui, |ui| {
            let (resp, actions) = TreeView::new(id.with("view"))
                .allow_multi_selection(self.multi)
                .allow_drag_and_drop(false)
                .default_node_height(Some(row_h))
                .show_state(ui, &mut state, |builder| {
                    level.build(builder, rows, row_h, &menus);
                });
            if scroll {
                if let Some(idx) = current
                    .as_ref()
                    .and_then(|k| order.iter().position(|n| *n == Node::Row(k.clone())))
                {
                    let pitch = resp.rect.height() / order.len().max(1) as f32;
                    let top = resp.rect.top() + pitch * idx as f32;
                    ui.scroll_to_rect(
                        egui::Rect::from_x_y_ranges(resp.rect.x_range(), top..=top + pitch),
                        None,
                    );
                }
            }
            (resp.rect, actions)
        })
        .inner;
        let _ = tree_rect;

        for a in actions {
            match a {
                Action::SetSelected(sel) => {
                    let rows_sel: Vec<K> = sel
                        .iter()
                        .filter_map(|n| match n {
                            Node::Row(k) => Some(k.clone()),
                            Node::Group(_) => None,
                        })
                        .collect();
                    if rows_sel.is_empty() {
                        // Header click toggles the group; selection stays.
                        if let Some(Node::Group(path)) = sel.last() {
                            let open = is_open(&state, path);
                            state.set_openness(Node::Group(path.clone()), !open);
                        }
                        state.set_selected(selected_nodes(&selection));
                    } else if rows_sel != selection {
                        out.selected = rows_sel.last().cloned();
                        out.selection = Some(rows_sel);
                    }
                }
                Action::Activate(act) => {
                    if let Some(Node::Row(k)) = act.selected.first() {
                        out.activated = Some(k.clone());
                    }
                }
                _ => {}
            }
        }
        state.store(ui, state_id);
        let shown = out.selected.clone().or(current);
        ui.data_mut(|d| d.insert_temp(last_id, shown));
        out.action = action.into_inner();
        out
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

struct Menus<'m, 'a, K, A> {
    row: Option<&'m RefCell<RowMenu<'a, K, A>>>,
    group: Option<&'m RefCell<GroupMenu<'a, A>>>,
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

fn build_level<K>(rows: &[ListRow<K>], q: &str, order: ListOrder) -> Level {
    let mut idx: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].matches(q)).collect();
    if order == ListOrder::ByLabel {
        idx.sort_by(|&a, &b| crate::macro_meta::cmp_display_name(&rows[a].label, &rows[b].label));
    }
    let mut root = Level::default();
    for i in idx {
        let mut level = &mut root;
        let mut path = String::new();
        for seg in rows[i]
            .group
            .as_deref()
            .unwrap_or("")
            .split('/')
            .filter(|s| !s.is_empty())
        {
            if !path.is_empty() {
                path.push('/');
            }
            path.push_str(seg);
            let pos = match level.groups.iter().position(|g| g.path == path) {
                Some(p) => p,
                None => {
                    level.groups.push(Group {
                        path: path.clone(),
                        label: seg.to_owned(),
                        level: Level::default(),
                    });
                    level.groups.len() - 1
                }
            };
            level = &mut level.groups[pos].level;
        }
        level.rows.push(i);
    }
    if order == ListOrder::ByLabel {
        root.sort_groups();
    }
    root
}

impl Level {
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
        rows: &[ListRow<K>],
        is_open: &dyn Fn(&str) -> bool,
        out: &mut Vec<Node<K>>,
    ) {
        for g in &self.groups {
            out.push(Node::Group(g.path.clone()));
            if is_open(&g.path) {
                g.level.visible_nodes(rows, is_open, out);
            }
        }
        out.extend(self.rows.iter().map(|&i| Node::Row(rows[i].key.clone())));
    }

    fn build<K: ListKey, A>(
        &self,
        builder: &mut TreeViewBuilder<'_, Node<K>>,
        rows: &[ListRow<K>],
        row_h: f32,
        menus: &Menus<'_, '_, K, A>,
    ) {
        for g in &self.groups {
            let count = g.level.row_count();
            let label = g.label.clone();
            let mut node = NodeBuilder::dir(Node::Group(g.path.clone()))
                .default_open(true)
                .height(row_h)
                .label_ui(move |ui| {
                    ui.add(
                        egui::Label::new(egui::RichText::new(&label).strong()).selectable(false),
                    );
                    crate::layout::count_suffix(ui, count);
                });
            if let Some(menu) = menus.group {
                let path = g.path.clone();
                let out = menus.out;
                node = node.context_menu(move |ui| {
                    if let Some(a) = (menu.borrow_mut())(ui, &path) {
                        *out.borrow_mut() = Some(a);
                        ui.close();
                    }
                });
            }
            builder.node(node);
            g.level.build(builder, rows, row_h, menus);
            builder.close_dir();
        }
        for &i in &self.rows {
            let row = &rows[i];
            let mut node = NodeBuilder::leaf(Node::Row(row.key.clone()))
                .activatable(true)
                .height(row_h)
                .label_ui(move |ui| paint_row(ui, row, row_h));
            if let Some(menu) = menus.row {
                let out = menus.out;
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

fn paint_row<K: ListKey>(ui: &mut egui::Ui, row: &ListRow<K>, row_h: f32) {
    let rect = ui.max_rect();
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
    let trailing_w = row.trailing.as_deref().map_or(0.0, |t| {
        crate::text::text_width(ui, t, egui::TextStyle::Body) + ui.spacing().item_spacing.x
    });
    let budget = (ui.available_width() - trailing_w).max(0.0);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let elided = crate::text::elide::elide_to_width(ui, &row.label, budget, font);
    ui.add(egui::Label::new(&elided.text).selectable(false));
    if let Some(t) = &row.trailing {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(egui::RichText::new(t).weak()).selectable(false));
        });
    }
    let tip = match (elided.elided, &row.hover) {
        (true, Some(h)) => Some(format!("{}\n\n{h}", row.label)),
        (true, None) => Some(row.label.clone()),
        (false, Some(h)) => Some(h.clone()),
        (false, None) => None,
    };
    if let Some(tip) = tip {
        // Hover-only: a click sense would steal the tree's selection clicks.
        let id = ui.id().with(("list_row_hover", &row.key));
        let _ = ui
            .interact(rect, id, egui::Sense::hover())
            .on_hover_text(tip);
    }
    match row.badge {
        Some(RowBadge::Warn) => crate::widgets::warn_badge(ui, rect),
        Some(RowBadge::Error) => crate::widgets::error_badge(ui, rect),
        None => {}
    }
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
        let mut out = Vec::new();
        level.visible_nodes(rows, &|_| true, &mut out);
        out
    }

    #[test]
    fn groups_nest_and_sort_before_rows() {
        let rows = rows();
        let level = build_level(&rows, "", ListOrder::ByLabel);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("tools".into()),
                Node::Group("tools/sub".into()),
                Node::Row(2),
                Node::Row(1),
                Node::Row(4),
                Node::Row(3),
            ]
        );
    }

    #[test]
    fn given_order_keeps_caller_order() {
        let rows = vec![ListRow::new(1, "z"), ListRow::new(2, "a")];
        let level = build_level(&rows, "", ListOrder::Given);
        assert_eq!(keys(&level, &rows), vec![Node::Row(1), Node::Row(2)]);
    }

    #[test]
    fn filter_hides_empty_groups_and_matches_keywords() {
        let rows = rows();
        let level = build_level(&rows, "hidden", ListOrder::ByLabel);
        assert_eq!(keys(&level, &rows), vec![Node::Row(4)]);
        let level = build_level(&rows, "alp", ListOrder::ByLabel);
        assert_eq!(
            keys(&level, &rows),
            vec![
                Node::Group("tools".into()),
                Node::Group("tools/sub".into()),
                Node::Row(2),
            ]
        );
    }

    #[test]
    fn matched_overrides_label_match() {
        let rows = vec![
            ListRow::new(1, "alpha").matched(false),
            ListRow::new(2, "zzz").matched(true),
        ];
        let level = build_level(&rows, "alpha", ListOrder::Given);
        assert_eq!(keys(&level, &rows), vec![Node::Row(2)]);
    }

    #[test]
    fn closed_group_hides_its_rows_from_visible_order() {
        let rows = rows();
        let level = build_level(&rows, "", ListOrder::ByLabel);
        let mut out = Vec::new();
        level.visible_nodes(&rows, &|p| p != "tools", &mut out);
        assert_eq!(
            out,
            vec![Node::Group("tools".into()), Node::Row(4), Node::Row(3)]
        );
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
