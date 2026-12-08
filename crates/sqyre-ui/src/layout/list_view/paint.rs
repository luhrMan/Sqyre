//! Group header and row painting with the per-row hooks.

use super::*;

/// Per-show painting hooks shared by every node.
pub(super) struct Hooks<'m, 'a, K, A> {
    pub(super) row: Option<&'m RefCell<RowMenu<'a, K, A>>>,
    pub(super) trailing: Option<&'m RefCell<GroupMenu<'a, A>>>,
    pub(super) icons: Option<&'m GroupIconsFn<'a>>,
    pub(super) row_leading: Option<&'m RefCell<RowLeadingFn<'a, K>>>,
    pub(super) row_trailing: Option<&'m RefCell<RowTrailingFn<'a, K, A>>>,
    pub(super) row_hover: Option<&'m RefCell<RowHoverFn<'a, K>>>,
    pub(super) compact: bool,
    pub(super) default_open: &'m dyn Fn(&str) -> bool,
    pub(super) separators: bool,
    pub(super) row_h: f32,
    pub(super) out: &'m RefCell<Option<A>>,
}

/// Group header: [icons] + strong label (elided) + count, trailing widgets right.
pub(super) fn paint_group<K, A>(
    ui: &mut egui::Ui,
    label: &str,
    path: &str,
    count: usize,
    icons: &[egui::TextureId],
    hooks: &Hooks<'_, '_, K, A>,
) -> Option<A> {
    // The tree never lays out narrower than its widest frame; bound the
    // header to the visible pane so a narrowed pane re-elides it.
    crate::layout::clamp_row_right_to_clip(ui);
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
pub(super) fn paint_row<K: ListKey, A>(
    ui: &mut egui::Ui,
    row: &ListRow<K>,
    hooks: &Hooks<'_, '_, K, A>,
) -> Option<A> {
    // As for group headers: trailing text and widgets stay inside the
    // visible pane however wide the tree once was. Before the leading icon:
    // `set_max_width` returns the cursor to the row's left edge.
    crate::layout::clamp_row_right_to_clip(ui);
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
    if let Some(severity) = row.badge {
        crate::widgets::status_badge(ui, rect, severity);
    }
    action
}
