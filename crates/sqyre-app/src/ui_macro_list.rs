//! Macro list (right panel on the macro page) and delete confirmation.

use crate::SqyreApp;
use eframe::egui;
use sqyre_domain::Macro;
use sqyre_hotkeys::format_hotkey;
use sqyre_persist::CatalogView;
use sqyre_ui::help_text as ht;
use sqyre_ui::icon_cache::IconCache;
use sqyre_ui::layout::{ListRow, ListView, RowBadge};
use sqyre_ui::widgets::status_banner::{StatusBanner, PREFIX_LOAD_ERROR, PREFIX_SAVE_ERROR};
use sqyre_ui::widgets::tags::{
    filters_cover_path, normalize_tag_path, program_icon_for_tag, tag_pill, tag_pill_width,
};
use std::collections::HashMap;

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

/// The macro list's [`ListView`] id (open / closed tag groups, expand-all).
fn macro_list_id() -> egui::Id {
    egui::Id::new("macro_list")
}

/// Header label for a tag path; `""` is the Untagged catch-all.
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
) -> HashMap<String, Vec<egui::TextureId>> {
    let mut out: HashMap<String, Vec<egui::TextureId>> = HashMap::new();
    let names: Vec<String> = catalog.program_names().cloned().collect();
    for prog in names {
        let tags = catalog.program_macro_tags(&prog);
        let Some(tex) = icons.for_program(ctx, catalog, &prog) else {
            continue;
        };
        for tag in tags {
            let path = normalize_tag_path(&tag);
            if !path.is_empty() {
                out.entry(path).or_default().push(tex.id());
            }
        }
    }
    out
}

/// One row per (macro, tag leaf); untagged macros have no group and land in
/// the Untagged catch-all. Tags are keywords, so a tag hit shows the macro
/// under every one of its tags.
fn macro_rows(macros: &[Macro]) -> Vec<ListRow<usize>> {
    let mut rows = Vec::new();
    for (i, m) in macros.iter().enumerate() {
        let err = sqyre_validate::validate_macro(m)
            .err()
            .map(|e| e.to_string());
        let base = || {
            let mut row = ListRow::new(i, m.name.clone())
                .keywords(m.tags.iter().cloned())
                .badge(err.as_ref().map(|_| RowBadge::Error));
            if !m.hotkey.is_empty() {
                row = row.trailing(format_hotkey(&m.hotkey));
            }
            if let Some(err) = &err {
                row = row.hover(format!("Validation: {err}"));
            }
            row
        };
        let paths: Vec<String> = m
            .tags
            .iter()
            .map(|t| normalize_tag_path(t))
            .filter(|p| !p.is_empty())
            .collect();
        if paths.is_empty() {
            rows.push(base());
        }
        for path in paths {
            rows.push(base().group(path));
        }
    }
    rows
}

/// What the list asked for this frame (row menu or tag hotkey toggle).
#[derive(Debug, Clone, PartialEq, Eq)]
enum MacroListAction {
    Duplicate(usize),
    Delete(usize),
    ToggleTag(String),
}

/// Tag header hotkey toggle (outline / fill key). Parents cover nested tags.
fn tag_hotkey_toggle(ui: &mut egui::Ui, filters: &[String], path: &str) -> bool {
    let exact_selected = filters.iter().any(|t| t == path);
    let covered = filters_cover_path(filters, path);
    let parent_covered = covered && !exact_selected;
    let hover = if exact_selected {
        "Hotkeys enabled for this tag (multiselect). Click again to remove."
    } else if parent_covered {
        "Hotkeys covered by a parent tag. Deselect the parent to pick this tag alone."
    } else {
        "Include this tag in the hotkey filter (multiselect). Parents include nested tags."
    };
    let mut hotkeys_on = covered;
    ui.add_enabled(
        !parent_covered,
        sqyre_ui::widgets::IconToggle::new(
            &mut hotkeys_on,
            "Hotkeys",
            egui_phosphor::regular::KEY,
            egui_phosphor::fill::KEY,
        ),
    )
    .on_hover_text(hover)
    .on_disabled_hover_text(hover)
    .changed()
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
    let has_macros = !app.workspace.macros.is_empty();
    let search = sqyre_ui::widgets::fill_row(
        ui,
        |ui| {
            if has_macros {
                sqyre_ui::layout::expand_collapse_all_button(ui, macro_list_id());
            }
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

/// Right-panel middle for the macro list: the filtered tag tree.
pub fn paint_list(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let pane_w = ui.available_width();
    // Exact slot + clipped child: tree content must not widen the side
    // panel's persisted size. Top/bottom bars are separate panels; the middle
    // fills what remains.
    let list_h = ui.available_height();
    let (list_rect, _) = ui.allocate_exact_size(egui::vec2(pane_w, list_h), egui::Sense::hover());
    let mut list_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(list_rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    list_ui.set_clip_rect(list_rect.intersect(ui.clip_rect()));
    let ui = &mut list_ui;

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
        // Search-then-navigate: while the filter field owns the keyboard, ↑↓
        // move the selection, Enter hands focus to the list, Esc clears the
        // filter (or releases the field).
        let search_focused = ui.ctx().memory(|m| m.has_focus(macro_list_search_id()));
        if search_focused && sqyre_ui::widgets::consume_escape(ui) {
            if app.macro_list.filter.is_empty() {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(macro_list_search_id()));
            } else {
                app.macro_list.filter.clear();
            }
        }
        let filter = app.macro_list.filter.trim().to_string();
        let tag_icons = program_tag_icons(
            ui.ctx(),
            CatalogView::from(&app.workspace.catalog),
            &mut app.assets.icon_cache,
        );
        let rows = macro_rows(&app.workspace.macros);
        let selected = (app.workspace.selected_macro < app.workspace.macros.len())
            .then_some(app.workspace.selected_macro);
        let filters = app.workspace.hotkey_tag_filters.clone();
        let out = ListView::<usize, MacroListAction>::new(macro_list_id(), "macros")
            .query(&filter)
            .selected(selected)
            .keys(search_focused)
            .groups_open(false)
            .ungrouped("Untagged")
            .group_icons(|path| tag_icons.get(path).cloned().unwrap_or_default())
            .compact_groups(app.settings_ui.settings().ui.compact_program_headers)
            .group_trailing(|ui, path| {
                tag_hotkey_toggle(ui, &filters, path)
                    .then(|| MacroListAction::ToggleTag(path.to_owned()))
            })
            .row_menu(|ui, &i| {
                if ui.button("Duplicate").clicked() {
                    return Some(MacroListAction::Duplicate(i));
                }
                sqyre_ui::widgets::menu_item_danger(ui, "Delete", true)
                    .then_some(MacroListAction::Delete(i))
            })
            .show(ui, &rows);

        if let Some(i) = out.selected {
            select_macro_row(app, i);
        }
        if out.activated.is_some() && search_focused {
            sqyre_ui::layout::focus_list(ui.ctx(), macro_list_id());
        }
        match out.action {
            Some(MacroListAction::ToggleTag(tag)) => app.toggle_hotkey_tag_filter(tag),
            Some(MacroListAction::Duplicate(i)) => {
                select_macro_row(app, i);
                app.duplicate_selected_macro();
            }
            Some(MacroListAction::Delete(i)) => {
                if let Some(m) = app.workspace.macros.get(i) {
                    app.macro_list.pending_delete = Some(m.name.clone());
                }
            }
            None => {}
        }
    }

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

    fn groups(rows: &[ListRow<usize>]) -> Vec<(usize, Option<&str>)> {
        rows.iter().map(|r| (r.key, r.group_path())).collect()
    }

    #[test]
    fn nests_slash_tags_leaf_only() {
        let macros = vec![
            m("alpha", &["combat"]),
            m("beta", &["combat/pve"]),
            m("epsilon", &[]),
        ];
        assert_eq!(
            groups(&macro_rows(&macros)),
            vec![(0, Some("combat")), (1, Some("combat/pve")), (2, None)]
        );
    }

    #[test]
    fn multi_tag_appears_under_each_leaf() {
        let macros = vec![m("beta", &["combat/pve", "farm"])];
        assert_eq!(
            groups(&macro_rows(&macros)),
            vec![(0, Some("combat/pve")), (0, Some("farm"))]
        );
    }

    #[test]
    fn tag_hotkey_toggle_reports_a_click() {
        let filters = vec!["combat".to_owned()];
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, clicked: &mut bool| {
                *clicked |= tag_hotkey_toggle(ui, &filters, "farm");
            },
            false,
        );
        sqyre_ui::theme::install_fonts(&harness.ctx, Default::default());
        harness.run();
        use egui_kittest::kittest::Queryable;
        harness.get_by_label("Hotkeys").click();
        harness.run();
        assert!(*harness.state());
    }
}
