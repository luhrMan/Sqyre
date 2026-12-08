//! Grouped tree levels: filter, order, and flatten rows under path groups.

use super::*;

/// One tree level: groups (each with its subtree) then rows (indices into the
/// caller's slice), already filtered and ordered.
#[derive(Debug, Default)]
pub(super) struct Level {
    pub(super) groups: Vec<Group>,
    pub(super) rows: Vec<usize>,
}

#[derive(Debug)]
pub(super) struct Group {
    pub(super) path: String,
    pub(super) label: String,
    pub(super) level: Level,
}

pub(super) fn build_level<K>(
    rows: &[ListRow<K>],
    q: crate::text::Query<'_>,
    order: ListOrder,
    declared: &[String],
) -> Level {
    let group_hit = |path: Option<&str>| path.is_some_and(|p| !p.is_empty() && q.matches(p));
    let mut idx: Vec<usize> = (0..rows.len())
        .filter(|&i| rows[i].matches(q) || group_hit(rows[i].group.as_deref()))
        .collect();
    if order == ListOrder::ByLabel {
        idx.sort_by(|&a, &b| {
            crate::macro_page::meta::cmp_display_name(&rows[a].label, &rows[b].label)
        });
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
    pub(super) fn group_mut(&mut self, path: &str) -> &mut Level {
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

    pub(super) fn visible_order<K: Clone>(
        &self,
        rows: &[ListRow<K>],
        is_open: &dyn Fn(&str) -> bool,
    ) -> Vec<Node<K>> {
        let mut out = Vec::new();
        self.visible_nodes("", rows, is_open, &mut out);
        out
    }

    pub(super) fn sort_groups(&mut self) {
        self.groups
            .sort_by(|a, b| crate::macro_page::meta::cmp_display_name(&a.label, &b.label));
        for g in &mut self.groups {
            g.level.sort_groups();
        }
    }

    pub(super) fn row_count(&self) -> usize {
        self.rows.len()
            + self
                .groups
                .iter()
                .map(|g| g.level.row_count())
                .sum::<usize>()
    }

    pub(super) fn for_each_group(&self, f: &mut impl FnMut(&str)) {
        for g in &self.groups {
            f(&g.path);
            g.level.for_each_group(f);
        }
    }

    /// Painted order (groups first, then rows), skipping closed subtrees.
    pub(super) fn visible_nodes<K: Clone>(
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

    pub(super) fn build<K: ListKey, A>(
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
            let node = NodeBuilder::dir(Node::Group(g.path.clone()))
                .default_open((hooks.default_open)(&g.path))
                .drop_allowed(false)
                .height(row_h)
                .label_ui(move |ui| {
                    if let Some(a) = paint_group(ui, label, path, count, &icons, hooks) {
                        *hooks.out.borrow_mut() = Some(a);
                    }
                });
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
                        let mut stroke = ui.visuals().widgets.noninteractive.bg_stroke;
                        stroke.color = stroke
                            .color
                            .gamma_multiply(crate::layout::separators::LIST_SEPARATOR_ALPHA);
                        ui.painter().hline(r.x_range(), r.top(), stroke);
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
