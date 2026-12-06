//! Left macro list panel and delete confirmation.

use crate::SqyreApp;
use eframe::egui::{self, TextureHandle};
use sqyre_domain::Macro;
use sqyre_hotkeys::format_hotkey;
use sqyre_persist::CatalogView;
use sqyre_ui::help_text as ht;
use sqyre_ui::icon_cache::IconCache;
use sqyre_ui::text::elide::{elide_to_width, text_hover_if};
use sqyre_ui::widgets::image_view::PROCESS_ICON_SIDE;
use sqyre_ui::widgets::status_banner::{StatusBanner, PREFIX_LOAD_ERROR, PREFIX_SAVE_ERROR};
use sqyre_ui::widgets::tags::{
    filters_cover_path, normalize_tag_path, program_icon_for_tag, tag_pill, tag_pill_width,
};
use std::collections::{BTreeMap, HashMap};

/// Empty-string group key for macros with no tags.
const UNTAGGED_KEY: &str = "";
/// Horizontal offset for one level of nested tag groups (fixed — density gaps
/// change row spacing, not tree indentation).
/// Left macro-list panel: open flag, filter text, and pending delete confirm.
#[derive(Debug)]
pub struct MacroListPanel {
    pub open: bool,
    pub filter: String,
    pub pending_delete: Option<String>,
}

impl Default for MacroListPanel {
    fn default() -> Self {
        Self {
            open: true,
            filter: String::new(),
            pending_delete: None,
        }
    }
}

/// Absolute collapsing id so expand/collapse-all (on the search row) can target
/// the same state as each tag header inside the scroll list.
fn macro_list_tag_collapse_id(path: &str) -> egui::Id {
    egui::Id::new(("macro_list_tag", path))
}

/// One node in the `/`-nested tag tree for the macrolist.
#[derive(Debug, Default)]
struct TagTreeNode {
    /// Macro indices with this exact normalized path (leaf placement only).
    macros: Vec<usize>,
    /// Child segments → nodes (BTreeMap keeps alphabetical order).
    children: BTreeMap<String, TagTreeNode>,
}

impl TagTreeNode {
    fn subtree_macro_count(&self) -> usize {
        self.macros.len()
            + self
                .children
                .values()
                .map(TagTreeNode::subtree_macro_count)
                .sum::<usize>()
    }

    fn insert_macro(&mut self, segments: &[&str], macro_idx: usize) {
        let Some((head, rest)) = segments.split_first() else {
            self.macros.push(macro_idx);
            return;
        };
        self.children
            .entry((*head).to_string())
            .or_default()
            .insert_macro(rest, macro_idx);
    }
}

/// Macro name on the first line; hotkey as a weak small hint below when set.
/// Each line is shown in full when it fits `max_text_width`, otherwise elided with `…`.
/// When `validation_error` is set, the name is tinted and callers should attach hover text.
fn macro_list_item_text(
    ui: &egui::Ui,
    m: &Macro,
    max_text_width: f32,
    validation_error: Option<&str>,
) -> (egui::WidgetText, bool) {
    let style = ui.style();
    let name_font = egui::FontSelection::Default.resolve(style);
    let name = elide_to_width(ui, &m.name, max_text_width, name_font);
    let name_color = if validation_error.is_some() {
        sqyre_ui::theme::tokens().danger
    } else {
        style.visuals.text_color()
    };

    if m.hotkey.is_empty() {
        return (
            egui::RichText::new(name.text).color(name_color).into(),
            name.elided,
        );
    }

    let hotkey_font = egui::TextStyle::Small.resolve(style);
    let hotkey = elide_to_width(ui, &format_hotkey(&m.hotkey), max_text_width, hotkey_font);
    let elided = name.elided || hotkey.elided;

    let mut job = egui::text::LayoutJob::default();
    egui::RichText::new(name.text).color(name_color).append_to(
        &mut job,
        style,
        egui::FontSelection::Default,
        egui::Align::LEFT,
    );
    egui::RichText::new(format!("\n{}", hotkey.text))
        .small()
        .color(style.visuals.weak_text_color())
        .append_to(
            &mut job,
            style,
            egui::FontSelection::Default,
            egui::Align::LEFT,
        );
    (job.into(), elided)
}

fn tag_header_label(tag: &str) -> &str {
    if tag.is_empty() {
        "Untagged"
    } else {
        tag
    }
}

/// Normalized tag path → process icons of every Program whose Macro tags include it.
/// Programs without a process icon are skipped.
fn program_tag_icons(
    ctx: &egui::Context,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
) -> HashMap<String, Vec<TextureHandle>> {
    let mut out: HashMap<String, Vec<TextureHandle>> = HashMap::new();
    let names: Vec<String> = catalog.program_names().cloned().collect();
    for prog in names {
        let tags = catalog.program_macro_tags(&prog);
        let Some(tex) = icons.for_program(ctx, catalog, &prog) else {
            continue;
        };
        for tag in tags {
            let path = normalize_tag_path(&tag);
            if !path.is_empty() {
                out.entry(path).or_default().push(tex.clone());
            }
        }
    }
    out
}

/// Build a nested tag tree from filtered macros. Untagged macros are a separate root entry.
fn build_tag_tree(macros: &[Macro], filter: &str) -> (TagTreeNode, Vec<usize>) {
    let mut root = TagTreeNode::default();
    let mut untagged = Vec::new();
    for (i, m) in macros.iter().enumerate() {
        if !sqyre_ui::pickers::query_matches_name_or_tags(filter, &m.name, &m.tags) {
            continue;
        }
        if m.tags.is_empty() {
            untagged.push(i);
            continue;
        }
        for tag in &m.tags {
            let path = normalize_tag_path(tag);
            if path.is_empty() {
                continue;
            }
            let segments: Vec<&str> = path.split('/').collect();
            root.insert_macro(&segments, i);
        }
    }
    (root, untagged)
}

/// What a macro row asked for this frame (click or right-click menu entry).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MacroRowAction {
    Select(usize),
    Duplicate(usize),
    Delete(usize),
}

/// One-shot keyboard effects targeting the selected row this frame.
#[derive(Debug, Default, Clone, Copy)]
struct RowNav {
    /// Scroll the selected row into view.
    scroll: bool,
    /// Move egui focus onto the selected row (Enter from the filter field).
    focus: bool,
}

/// Macro indices in painted order — groups render rows only when expanded.
///
/// Header ids must match `paint_tag_node` ([`macro_list_tag_collapse_id`]), or
/// the open-state lookup always misses and the order silently collapses to empty.
fn visible_macro_order(ui: &egui::Ui, tree: &TagTreeNode, untagged: &[usize]) -> Vec<usize> {
    let mut out = Vec::new();
    for (seg, child) in &tree.children {
        collect_open_group(ui, seg, child, &mut out);
    }
    if group_is_open(ui, UNTAGGED_KEY) {
        out.extend_from_slice(untagged);
    }
    out
}

fn group_is_open(ui: &egui::Ui, path: &str) -> bool {
    let id = macro_list_tag_collapse_id(path);
    egui::collapsing_header::CollapsingState::load(ui.ctx(), id).is_some_and(|s| s.is_open())
}

/// Every tag-group path in `tree`, depth-first, for expand/collapse-all.
fn collect_tag_collapse_paths(node: &TagTreeNode, path: &str, out: &mut Vec<String>) {
    for (seg, child) in &node.children {
        let child_path = if path.is_empty() {
            seg.clone()
        } else {
            format!("{path}/{seg}")
        };
        out.push(child_path.clone());
        collect_tag_collapse_paths(child, &child_path, out);
    }
}

fn collect_open_group(ui: &egui::Ui, path: &str, node: &TagTreeNode, out: &mut Vec<usize>) {
    if !group_is_open(ui, path) {
        return;
    }
    out.extend_from_slice(&node.macros);
    for (seg, child) in &node.children {
        let child_path = if path.is_empty() {
            seg.clone()
        } else {
            format!("{path}/{seg}")
        };
        collect_open_group(ui, &child_path, child, out);
    }
}

fn paint_macro_rows(
    ui: &mut egui::Ui,
    app: &SqyreApp,
    list_w: f32,
    indices: &[usize],
    row_action: &mut Option<MacroRowAction>,
    nav: &mut RowNav,
) {
    for &i in indices {
        let Some(m) = app.workspace.macros.get(i) else {
            continue;
        };
        let validation_err = sqyre_validate::validate_macro(m)
            .err()
            .map(|e| e.to_string());
        let (mut resp, label_elided) = sqyre_ui::layout::list_selectable_row(ui, |ui, width| {
            let width = width.min(list_w);
            let text_width = sqyre_ui::layout::content_width_after_button_pad(ui, width);
            let (label, label_elided) =
                macro_list_item_text(ui, m, text_width, validation_err.as_deref());
            let resp = ui.add(
                egui::Button::selectable(app.workspace.selected_macro == i, label)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .min_size(sqyre_ui::layout::row_min_size(ui, width)),
            );
            (resp, label_elided)
        });
        let full_text = if m.hotkey.is_empty() {
            m.name.clone()
        } else {
            format!("{}\n{}", m.name, format_hotkey(&m.hotkey))
        };
        let hover_text = match (label_elided, validation_err.as_deref()) {
            (true, Some(err)) => Some(format!("{full_text}\n\nValidation: {err}")),
            (true, None) => Some(full_text.clone()),
            (false, Some(err)) => Some(format!("Validation: {err}")),
            (false, None) => None,
        };
        if let Some(hover_text) = hover_text {
            resp = resp.on_hover_text(hover_text);
        } else {
            resp = text_hover_if(resp, &full_text, label_elided);
        }
        if validation_err.is_some() {
            sqyre_ui::widgets::error_badge(ui, resp.rect);
        }
        if i == app.workspace.selected_macro {
            if nav.scroll {
                ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
                nav.scroll = false;
            }
            if nav.focus {
                resp.request_focus();
                nav.focus = false;
            }
        }
        if resp.clicked() {
            *row_action = Some(MacroRowAction::Select(i));
        }
        // Multi-tag macros paint once per tag; the row id keeps each copy's menu separate.
        if let Some(action) = sqyre_ui::widgets::response_context_menu(ui, &resp, |ui| {
            if ui
                .add_enabled(true, egui::Button::new("Duplicate"))
                .clicked()
            {
                return Some(MacroRowAction::Duplicate(i));
            }
            if sqyre_ui::widgets::menu_item_danger(ui, "Delete", true) {
                return Some(MacroRowAction::Delete(i));
            }
            None
        })
        .flatten()
        {
            *row_action = Some(action);
        }
    }
}

struct PaintTagCtx<'a> {
    app: &'a SqyreApp,
    list_w: f32,
    row_action: &'a mut Option<MacroRowAction>,
    clicked_tag: &'a mut Option<String>,
    /// One-shot keyboard effects toward the selected row.
    nav: &'a mut RowNav,
    /// Program icons per tag path (see [`program_tag_icons`]).
    tag_icons: &'a HashMap<String, Vec<TextureHandle>>,
    /// Appearance → compact program headers: icon-only when a tag has program icons.
    compact: bool,
}

fn paint_tag_node(
    ui: &mut egui::Ui,
    ctx: &mut PaintTagCtx<'_>,
    path: &str,
    label: &str,
    node: &TagTreeNode,
) {
    let id = macro_list_tag_collapse_id(path);
    paint_tag_group(ui, ctx, id, path, label, node);
}

fn paint_tag_group(
    ui: &mut egui::Ui,
    ctx: &mut PaintTagCtx<'_>,
    id: egui::Id,
    path: &str,
    label: &str,
    node: &TagTreeNode,
) {
    let count = node.subtree_macro_count();
    let filters = ctx.app.workspace.hotkey_tag_filters.as_slice();
    let exact_selected = filters.iter().any(|t| t == path);
    let covered = filters_cover_path(filters, path);
    let parent_covered = covered && !exact_selected;
    // body_unindented: show_body_indented calls expand_to_include_x which widens the panel.
    // Chevron expands/collapses only; Hotkeys is a key icon toggle (outline/fill).
    egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false)
        .show_header(ui, |ui| {
            let hover = if exact_selected {
                "Hotkeys enabled for this tag (multiselect). Click again to remove."
            } else if parent_covered {
                "Hotkeys covered by a parent tag. Deselect the parent to pick this tag alone."
            } else {
                "Include this tag in the hotkey filter (multiselect). Parents include nested tags."
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut hotkeys_on = covered;
                let hotkey_resp = ui
                    .add_enabled(
                        !parent_covered,
                        sqyre_ui::widgets::IconToggle::new(
                            &mut hotkeys_on,
                            "Hotkeys",
                            egui_phosphor::regular::KEY,
                            egui_phosphor::fill::KEY,
                        ),
                    )
                    .on_hover_text(hover)
                    .on_disabled_hover_text(hover);
                if hotkey_resp.changed() {
                    *ctx.clicked_tag = Some(path.to_string());
                }

                // Remaining width: [program icons] + non-selectable title + count
                // (expand via chevron only).
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_max_width(ui.available_width());
                    let prog_icons = ctx.tag_icons.get(path).map_or(&[][..], Vec::as_slice);
                    // Same rule as program headers: hide the name only when an icon shows.
                    let hide_name = ctx.compact && !prog_icons.is_empty();
                    for tex in prog_icons {
                        let icon = ui.add(
                            egui::Image::new((tex.id(), egui::Vec2::splat(PROCESS_ICON_SIDE)))
                                .fit_to_exact_size(egui::Vec2::splat(PROCESS_ICON_SIDE))
                                .maintain_aspect_ratio(true)
                                .sense(egui::Sense::hover()),
                        );
                        if hide_name {
                            icon.on_hover_text(label);
                        }
                    }
                    let font = egui::FontSelection::Default.resolve(ui.style());
                    let count_text = sqyre_ui::layout::count_text(count);
                    if !hide_name {
                        let count_w = ui
                            .painter()
                            .layout_no_wrap(count_text.clone(), font.clone(), egui::Color32::WHITE)
                            .size()
                            .x;
                        let name_budget =
                            (ui.available_width() - count_w - ui.spacing().item_spacing.x).max(0.0);
                        let header_text = elide_to_width(ui, label, name_budget, font);
                        let resp = ui.add(
                            egui::Label::new(egui::RichText::new(header_text.text).strong())
                                .selectable(false),
                        );
                        text_hover_if(resp, label, header_text.elided);
                    }
                    sqyre_ui::layout::count_suffix(ui, count);
                });
            });
        })
        .body_unindented(|ui| {
            ui.set_max_width(ctx.list_w);
            paint_macro_rows(
                ui,
                ctx.app,
                ctx.list_w,
                &node.macros,
                ctx.row_action,
                ctx.nav,
            );
            for (seg, child) in &node.children {
                let child_path = if path.is_empty() {
                    seg.clone()
                } else {
                    format!("{path}/{seg}")
                };
                // Nested headers: slight indent without expand_to_include_x.
                ui.horizontal(|ui| {
                    // Item spacing sits between the indent and the column; leaving it
                    // out overflows the viewport and enables horizontal drag-scroll.
                    let nested_w = (ctx.list_w - 12.0 - ui.spacing().item_spacing.x).max(0.0);
                    ui.vertical(|ui| {
                        ui.set_max_width(nested_w);
                        let mut nested = PaintTagCtx {
                            app: ctx.app,
                            list_w: nested_w,
                            row_action: ctx.row_action,
                            clicked_tag: ctx.clicked_tag,
                            nav: ctx.nav,
                            tag_icons: ctx.tag_icons,
                            compact: ctx.compact,
                        };
                        paint_tag_node(ui, &mut nested, &child_path, seg, child);
                    });
                });
            }
        });
}

/// Pinned "Hotkeys:" summary — one pill per selected tag. Pills that cannot
/// fit whole collapse into a `+N` overflow pill (single-row chip rule); each
/// pill carries the tag-chip affordance: right-click removes the tag.
fn paint_hotkey_tag_footer(app: &mut SqyreApp, ui: &mut egui::Ui) {
    if app.workspace.hotkey_tag_filters.is_empty() {
        ui.small("Hotkeys: off");
        return;
    }
    let program_icons = app
        .assets
        .icon_cache
        .program_name_icons(ui.ctx(), CatalogView::from(&app.workspace.catalog));
    let filters = &app.workspace.hotkey_tag_filters;
    let pill_w = |ui: &egui::Ui, text: &str| {
        tag_pill_width(
            ui,
            text,
            program_icon_for_tag(Some(&program_icons), text).is_some(),
        )
    };
    let mut remove: Option<String> = None;
    ui.horizontal(|ui| {
        let header = ui.label(egui::RichText::new("Hotkeys:").small().weak());
        let row_right = ui.max_rect().right().min(ui.clip_rect().right());
        let spacing = ui.spacing().item_spacing.x;
        let widths: Vec<f32> = filters
            .iter()
            .map(|t| pill_w(ui, tag_header_label(t)))
            .collect();
        // Room the "+N" marker needs after the last painted pill. Unless all
        // tags fit, every painted tag must leave this room so hidden tags
        // always keep a visible affordance.
        let marker_w = pill_w(ui, &format!("+{}", filters.len())) + spacing;
        let fits = |reserve: f32| {
            let mut x = ui.cursor().left();
            let mut n = 0;
            for w in &widths {
                if x + w + reserve > row_right {
                    break;
                }
                n += 1;
                x += w + spacing;
            }
            n
        };
        let mut shown = fits(0.0);
        if shown < filters.len() {
            shown = fits(marker_w);
        }
        for (i, tag) in filters.iter().enumerate().take(shown) {
            let label = tag_header_label(tag);
            let resp = tag_pill(ui, label, program_icon_for_tag(Some(&program_icons), label))
                .on_hover_text(ht::MLIST_ROW_OPTIONS);
            if sqyre_ui::widgets::rect_danger_menu(
                ui,
                ui.id().with(("hotkey_tag_pill", i, tag)),
                resp.rect,
                None,
                "Remove",
                true,
            ) {
                remove = Some(tag.clone());
            }
        }
        let overflow = filters.len() - shown;
        if overflow > 0 {
            let count = format!("+{overflow}");
            let hidden = filters[shown..]
                .iter()
                .map(|t| tag_header_label(t))
                .collect::<Vec<_>>()
                .join(", ");
            let tip = format!("{overflow} more: {hidden}");
            if ui.cursor().left() + tag_pill_width(ui, &count, false) <= row_right {
                tag_pill(ui, &count, None).on_hover_text(tip);
            } else {
                header.on_hover_text(tip);
            }
        }
    });
    if let Some(tag) = remove {
        app.toggle_hotkey_tag_filter(tag);
    }
}

fn select_macro_row(app: &mut SqyreApp, i: usize) {
    app.workspace.selected_macro = i;
    app.tree.selected_actions.clear();
    app.tree.tooltip.cancel();
}

/// Macro-list side panel pad: leading/top/bottom chrome; trailing for the V-bar.
#[cfg(test)]
fn macro_list_panel_margin() -> egui::Margin {
    egui::Margin {
        left: 8.0 as i8,
        right: 2,
        top: 2.0 as i8,
        bottom: 8.0 as i8,
    }
}

/// Stable id of the macro-list search field (focus queries across panel slots).
fn macro_list_search_id() -> egui::Id {
    egui::Id::new("macro_list_search")
}

/// Right-panel topbar for the macro list: search + add + expand/collapse-all.
/// `list` slot receives this row's hover tip; New macro creates a macro.
pub fn paint_top(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // Expand/collapse-all trails the search row (picker convention);
    // New macro stays inside the search pair after the clear eraser.
    let (all_tree, all_untagged) = build_tag_tree(&app.workspace.macros, "");
    let mut collapse_paths = Vec::new();
    collect_tag_collapse_paths(&all_tree, "", &mut collapse_paths);
    if !all_untagged.is_empty() {
        collapse_paths.push(UNTAGGED_KEY.to_string());
    }
    let search = sqyre_ui::widgets::fill_row(
        ui,
        |ui| {
            if collapse_paths.is_empty() {
                return;
            }
            let ids = collapse_paths.iter().map(|p| macro_list_tag_collapse_id(p));
            sqyre_ui::pickers::collapse_all_button(ui, ids, |ctx, open| {
                sqyre_ui::pickers::set_collapsing_openness(
                    ctx,
                    collapse_paths.iter().map(|p| macro_list_tag_collapse_id(p)),
                    open,
                );
            });
        },
        |ui| {
            sqyre_ui::widgets::search_field(
                ui,
                &mut app.macro_list.filter,
                sqyre_ui::widgets::SearchFieldOpts {
                    hint: "Search macros or tags…",
                    focus_id: None,
                    clearable: true,
                    stable_id: Some(macro_list_search_id()),
                    trailing: Some(sqyre_ui::widgets::SearchTrailing {
                        glyph: egui_phosphor::regular::PLUS,
                        tip: "New macro",
                        color: Some(sqyre_ui::theme::tokens().run_start),
                    }),
                },
            )
        },
    );
    let _ = search.response.on_hover_text(ht::MLIST_SEARCH_TIP);
    if search.trailing_clicked {
        app.create_macro();
    }
}

/// Right-panel middle for the macro list: scrollable, filtered tag tree.
pub fn paint_list(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let pane_w = ui.available_width();
    // Exact slot + clipped child: overflow from ScrollArea/collapsing headers
    // must not widen the side panel's persisted size. Top/bottom bars are
    // separate panels; the middle fills what remains.
    let list_h = ui.available_height();
    let (list_rect, _) = ui.allocate_exact_size(egui::vec2(pane_w, list_h), egui::Sense::hover());
    let mut list_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    list_ui.set_clip_rect(list_rect.intersect(ui.clip_rect()));
    let search_focused = ui.ctx().memory(|m| m.has_focus(macro_list_search_id()));
    sqyre_ui::layout::sqyre_scroll_area(
        sqyre_ui::layout::ScrollAxis::Both,
        sqyre_ui::layout::DragScroll::Never,
    )
    .max_width((pane_w).max(1.0))
    .max_height((list_h).max(1.0))
    .show(&mut list_ui, |ui| {
        // Full viewport for the bar edge; content chrome stays left of the overlay.
        let list_w = sqyre_ui::layout::visible_content_width(ui).min(pane_w);
        ui.set_max_width(list_w);
        let filter = app.macro_list.filter.trim().to_string();
        let (tree, untagged) = build_tag_tree(&app.workspace.macros, &filter);
        let tag_icons = program_tag_icons(
            ui.ctx(),
            CatalogView::from(&app.workspace.catalog),
            &mut app.assets.icon_cache,
        );
        let compact = app.settings_ui.settings().ui.compact_program_headers;
        let mut row_action: Option<MacroRowAction> = None;
        let mut clicked_tag: Option<String> = None;
        let mut row_nav = RowNav::default();

        // Search-then-navigate: while the filter field owns the keyboard,
        // ↑↓ move the selection across visible rows, Enter hands focus to
        // the row, Esc clears the filter (or releases the field).
        let order = visible_macro_order(ui, &tree, &untagged);
        if search_focused {
            use sqyre_ui::pickers::ListNavAction;
            let nav = sqyre_ui::pickers::poll_list_nav(ui);
            match nav {
                ListNavAction::Up | ListNavAction::Down => {
                    if !order.is_empty() {
                        let down = nav == ListNavAction::Down;
                        let next = match order
                            .iter()
                            .position(|&i| i == app.workspace.selected_macro)
                        {
                            Some(p) if down => (p + 1).min(order.len() - 1),
                            Some(p) => p.saturating_sub(1),
                            None if down => 0,
                            None => order.len() - 1,
                        };
                        select_macro_row(app, order[next]);
                        row_nav.scroll = true;
                    }
                }
                ListNavAction::Activate => {
                    let visible = order.contains(&app.workspace.selected_macro);
                    row_nav.scroll = visible;
                    row_nav.focus = visible;
                }
                ListNavAction::Cancel => {
                    if !app.macro_list.filter.is_empty() {
                        app.macro_list.filter.clear();
                    } else {
                        ui.ctx()
                            .memory_mut(|m| m.surrender_focus(macro_list_search_id()));
                    }
                }
                ListNavAction::None => {}
            }
        }
        let has_visible = !tree.children.is_empty() || !untagged.is_empty();
        if !has_visible {
            if app.workspace.macros.is_empty() {
                let clicked = sqyre_ui::widgets::empty_state(
                    ui,
                    "No macros yet",
                    Some("Create a macro to get started."),
                    Some(sqyre_ui::widgets::EmptyCta::Add("New macro")),
                    None,
                );
                if clicked == sqyre_ui::widgets::EmptyStateAction::Primary {
                    app.create_macro();
                }
            } else {
                sqyre_ui::widgets::list_vacancy(ui, &filter, 0, "macros");
            }
        }
        {
            let mut ctx = PaintTagCtx {
                app,
                list_w,
                row_action: &mut row_action,
                clicked_tag: &mut clicked_tag,
                nav: &mut row_nav,
                tag_icons: &tag_icons,
                compact,
            };
            let mut first_top = true;
            for (seg, child) in &tree.children {
                if !first_top {
                    sqyre_ui::layout::list_item_separator(ui);
                }
                first_top = false;
                paint_tag_node(ui, &mut ctx, seg, seg, child);
            }
            if !untagged.is_empty() {
                if !first_top {
                    sqyre_ui::layout::list_item_separator(ui);
                }
                let untagged_node = TagTreeNode {
                    macros: untagged,
                    children: BTreeMap::new(),
                };
                paint_tag_node(ui, &mut ctx, UNTAGGED_KEY, "Untagged", &untagged_node);
            }
        }

        if let Some(tag) = clicked_tag {
            app.toggle_hotkey_tag_filter(tag);
        }
        match row_action {
            Some(MacroRowAction::Select(i)) => select_macro_row(app, i),
            Some(MacroRowAction::Duplicate(i)) => {
                select_macro_row(app, i);
                app.duplicate_selected_macro();
            }
            Some(MacroRowAction::Delete(i)) => {
                if let Some(m) = app.workspace.macros.get(i) {
                    app.macro_list.pending_delete = Some(m.name.clone());
                }
            }
            None => {}
        }
    });

    if let Some(name) = app.macro_list.pending_delete.clone() {
        let pending = app.viewport_scale.pending;
        let open =
            sqyre_ui::layout::confirm_window(ui.ctx(), "Delete Macro", pending.as_ref(), |ui| {
                ui.label(format!("Delete macro \"{name}\"?"));
                match sqyre_ui::widgets::confirm_cancel_row(ui, "Delete", true) {
                    sqyre_ui::widgets::ConfirmCancel::Cancel => {
                        app.macro_list.pending_delete = None;
                    }
                    sqyre_ui::widgets::ConfirmCancel::Confirm => {
                        app.macro_list.pending_delete = None;
                        app.delete_macro_named(&name);
                    }
                    sqyre_ui::widgets::ConfirmCancel::None => {}
                }
            });
        if !open {
            app.macro_list.pending_delete = None;
        }
    }
}

/// Right-panel bottom bar for the macro list: data/status.
/// Load/save/platform status banners + hotkey summary footer.
pub fn paint_bottom(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // True load failures only (corrupt db / undecodable macros). Per-macro
    // validation issues are shown on the macro rows and action tree.
    // List-scoped: same color/prefix rules as StatusBanner panel footers.
    if let Some(err) = &app.workspace.load_error {
        StatusBanner::paint_prefixed_error(
            ui,
            PREFIX_LOAD_ERROR,
            &sqyre_ui::widgets::status_banner::user_error_detail(err.as_str()),
        );
    }
    if let Some(warn) = &app.workspace.platform_warning {
        StatusBanner::paint_warn(ui, warn);
    }
    if let Some(err) = &app.workspace.save_error {
        StatusBanner::paint_prefixed_error(
            ui,
            PREFIX_SAVE_ERROR,
            &sqyre_ui::widgets::status_banner::user_error_detail(err.as_str()),
        );
    }
    // Hotkeys summary is a small footer; tag pills add their inner margin
    // above/below the Small text line.
    paint_hotkey_tag_footer(app, ui);
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Macro;

    /// Tags that would fill the row to the edge must still leave room for the
    /// "+N" pill — otherwise hidden filters vanish without any affordance.
    #[test]
    fn hotkey_tag_footer_keeps_overflow_pill_in_narrow_pane() {
        let mut app = crate::SqyreApp::for_tests();
        app.workspace.hotkey_tag_filters = vec!["alpha", "beta", "gamma", "delta", "epsilon"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let ctx = egui::Context::default();
        let mut plus = None;
        for _ in 0..3 {
            let out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(120.0, 400.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                paint_hotkey_tag_footer(&mut app, &mut pane_ui);
            });
            plus = plus.or_else(|| {
                out.shapes.iter().find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.job.text.starts_with('+') => {
                        Some((text.galley.job.text.clone(), clipped.clip_rect))
                    }
                    _ => None,
                })
            });
            out.drop_without_applying_deltas();
        }
        let (text, clip) = plus.expect("+N overflow pill was not painted");
        assert!(
            text[1..].parse::<usize>().is_ok(),
            "unexpected pill text {text:?}"
        );
        assert!(
            clip.width() >= 110.0,
            "+N pill painted under a sliver clip: {clip:?}"
        );
    }

    fn m(name: &str, tags: &[&str]) -> Macro {
        let mut macro_ = Macro::new(name, 0, Vec::new());
        macro_.tags = tags.iter().map(|s| (*s).to_string()).collect();
        macro_
    }

    #[test]
    fn panel_margin_uses_trailing_bar_pad() {
        let m = macro_list_panel_margin();
        assert_eq!(m.right, 2);
        assert!(m.left > 0);
        assert!(m.bottom > 0);
    }

    #[test]
    fn nests_slash_tags_leaf_only() {
        let macros = vec![
            m("alpha", &["combat"]),
            m("beta", &["combat/pve"]),
            m("gamma", &["combat/pvp"]),
            m("delta", &["farm"]),
            m("epsilon", &[]),
        ];
        let (tree, untagged) = build_tag_tree(&macros, "");
        assert_eq!(untagged, vec![4]);
        let combat = tree.children.get("combat").expect("combat");
        assert_eq!(combat.macros, vec![0]);
        assert_eq!(combat.children.get("pve").unwrap().macros, vec![1]);
        assert_eq!(combat.children.get("pvp").unwrap().macros, vec![2]);
        assert_eq!(combat.subtree_macro_count(), 3);
        assert_eq!(tree.children.get("farm").unwrap().macros, vec![3]);
    }

    #[test]
    fn filter_hides_empty_branches() {
        let macros = vec![m("alpha", &["combat/pve"]), m("beta", &["farm"])];
        let (tree, untagged) = build_tag_tree(&macros, "farm");
        assert!(untagged.is_empty());
        assert!(!tree.children.contains_key("combat"));
        assert_eq!(tree.children.get("farm").unwrap().macros, vec![1]);
    }

    #[test]
    fn multi_tag_appears_under_each_leaf() {
        let macros = vec![m("beta", &["combat/pve", "farm"])];
        let (tree, _) = build_tag_tree(&macros, "");
        assert_eq!(
            tree.children
                .get("combat")
                .unwrap()
                .children
                .get("pve")
                .unwrap()
                .macros,
            vec![0]
        );
        assert_eq!(tree.children.get("farm").unwrap().macros, vec![0]);
    }
}
