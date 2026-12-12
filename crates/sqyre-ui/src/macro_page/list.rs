//! Macro list: the macro page's right panel (search + new macro on top, the
//! tag-grouped list in the middle, status and the hotkey-tag summary below)
//! and its delete confirmation. Paints from [`MacroListCtx`] and reports
//! [`MacroListIntent`]s for the host to apply.

use crate::help::chrome as ht;
use crate::icons::cache::IconCache;
use crate::layout::{ListRow, ListView};
use crate::widgets::status_banner::{StatusBanner, PREFIX_LOAD_ERROR, PREFIX_SAVE_ERROR};
use crate::widgets::tags::{
    filters_cover_path, normalize_tag_path, program_icon_for_tag, tag_pill,
};
use sqyre_domain::EntityTarget;
use sqyre_domain::Macro;
use sqyre_hotkeys::format_hotkey;
use sqyre_persist::{BrokenEntry, CatalogView, EntityOp, Library};
use std::collections::{BTreeMap, HashMap};

/// Macro list state: filter text and pending delete confirm.
#[derive(Debug, Default)]
pub struct MacroListPanel {
    pub filter: String,
    delete: crate::layout::ConfirmState<MacroDelete>,
    /// The selected macro's rename onto a taken name, waiting for its answer.
    replace: crate::layout::ConfirmState<crate::layout::ReplaceConfirm>,
}

/// A macro waiting for its delete to be confirmed, with the references the
/// delete changes.
#[derive(Debug)]
struct MacroDelete {
    name: String,
    refs: Vec<String>,
}

/// What the list reads.
pub struct MacroListCtx<'a> {
    /// The macros, the entries that do not load, and the catalog.
    pub library: &'a Library,
    pub selected: usize,
    /// The broken entry open in the YAML Builder; its row shows selected.
    pub open_broken: Option<&'a str>,
    /// Hotkey tag filters (empty = hotkeys off).
    pub hotkey_tag_filters: &'a [String],
    pub icons: &'a mut IconCache,
    pub compact_program_headers: bool,
}

/// Workspace status shown under the list.
pub struct MacroListStatus<'a> {
    pub load_error: Option<&'a str>,
    pub platform_warning: Option<&'a str>,
    pub save_error: Option<&'a str>,
}

/// What the user asked for; the host applies it after painting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MacroListIntent {
    /// New macro (top-bar + or the empty-state button).
    Create,
    /// Row selected (also clears the action selection and tip).
    Select(usize),
    /// Broken entry selected: open its YAML in the YAML Builder.
    OpenBroken(String),
    /// Duplicate the macro at this index.
    Duplicate(usize),
    /// Confirmed delete of the named macro.
    Delete(String),
    /// Confirmed rename of the selected macro onto a taken name.
    RenameOnto {
        new_name: String,
        replace: sqyre_persist::Replace,
    },
    /// Toggle a tag in the hotkey filter.
    ToggleTag(String),
}

/// The references deleting the macro `name` changes (the Run Macro actions
/// that call it, the overlay buttons that go with it), from the library's
/// preview of the delete.
fn delete_refs(library: &Library, name: &str) -> Vec<String> {
    let op = EntityOp::Delete {
        target: EntityTarget::Macro(name.to_string()),
    };
    match library.preview(&[op], &[]) {
        Ok(report) => report.edits.iter().map(ToString::to_string).collect(),
        // The delete itself reports why it can't run.
        Err(_) => Vec::new(),
    }
}

/// The macro list's [`ListView`] id (open / closed tag groups, expand-all).
fn macro_list_id() -> egui::Id {
    egui::Id::new("macro_list")
}

/// Stable id of the macro-list search field (focus queries across panel slots).
fn macro_list_search_id() -> egui::Id {
    egui::Id::new("macro_list_search")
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

/// A macro-list row: a macro by index, or a broken entry by its index in
/// name order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum RowKey {
    Macro(usize),
    Broken(usize),
}

/// One row per (macro, tag leaf); untagged macros have no group and land in
/// the Untagged catch-all. Tags are keywords, so a tag hit shows the macro
/// under every one of its tags. A broken entry has one Untagged row with the
/// Error badge and its load error on hover.
fn macro_rows(macros: &[Macro], broken: &BTreeMap<String, BrokenEntry>) -> Vec<ListRow<RowKey>> {
    let mut rows = Vec::new();
    for (i, m) in macros.iter().enumerate() {
        let err = sqyre_validate::validate_macro(m)
            .err()
            .map(|e| e.to_string());
        let base = || {
            let mut row = ListRow::new(RowKey::Macro(i), m.name.clone())
                .keywords(m.tags.iter().cloned())
                .badge(err.as_ref().map(|_| crate::widgets::Severity::Error));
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
    for (i, (name, entry)) in broken.iter().enumerate() {
        rows.push(
            ListRow::new(RowKey::Broken(i), name.clone())
                .badge(Some(crate::widgets::Severity::Error))
                .hover(format!("Does not load: {}", entry.error)),
        );
    }
    rows
}

/// Row-menu / tag-toggle result inside the list.
#[derive(Debug, Clone, PartialEq, Eq)]
enum RowAction {
    Duplicate(usize),
    Delete(RowKey),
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
        crate::widgets::IconToggle::new(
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
fn paint_hotkey_tag_footer(
    ui: &mut egui::Ui,
    filters: &[String],
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
) -> Option<MacroListIntent> {
    if filters.is_empty() {
        ui.small("Hotkeys: off");
        return None;
    }
    let program_icons = icons.program_name_icons(ui.ctx(), catalog);
    let pill_w = |ui: &egui::Ui, text: &str| {
        crate::widgets::pill::pill_width(
            ui,
            text,
            program_icon_for_tag(Some(&program_icons), text).is_some(),
        )
    };
    let mut remove: Option<String> = None;
    ui.horizontal(|ui| {
        let header = ui.label(crate::text::caption("Hotkeys:"));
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
            if crate::widgets::rect_danger_menu(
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
            if ui.cursor().left() + crate::widgets::pill::pill_width(ui, &count, false) <= row_right
            {
                tag_pill(ui, &count, None).on_hover_text(tip);
            } else {
                header.on_hover_text(tip);
            }
        }
    });
    remove.map(MacroListIntent::ToggleTag)
}

impl MacroListPanel {
    /// Another page is showing (or the library reloaded): drop the confirms.
    pub fn close_page_popups(&mut self) {
        self.delete.close();
        self.replace.close();
    }

    /// Ask how the selected macro's rename onto a taken name replaces the
    /// macro holding it.
    pub fn ask_replace(&mut self, replace: crate::layout::ReplaceConfirm) {
        self.replace.open(replace);
    }

    /// The rename onto a taken name waiting for its answer.
    pub fn pending_replace(&self) -> Option<&crate::layout::ReplaceConfirm> {
        self.replace.subject()
    }

    /// Top bar: expand/collapse-all + search with a New macro button.
    pub fn paint_top(&mut self, ui: &mut egui::Ui, has_macros: bool) -> Option<MacroListIntent> {
        // Expand/collapse-all trails the search row (picker convention);
        // New macro stays inside the search pair after the clear eraser.
        let mut expand = |ui: &mut egui::Ui| {
            if has_macros {
                crate::layout::expand_collapse_all_button(ui, macro_list_id());
            }
        };
        let search = crate::widgets::search_row(
            ui,
            &mut self.filter,
            crate::widgets::SearchFieldOpts {
                hint: "Search macros or tags…",
                clearable: true,
                stable_id: Some(macro_list_search_id()),
                trailing: Some(crate::widgets::SearchTrailing {
                    glyph: egui_phosphor::regular::PLUS,
                    tip: "New macro",
                    tone: crate::widgets::ButtonTone::Start,
                }),
                ..Default::default()
            },
            Some(&mut expand),
        );
        let _ = search.response.on_hover_text(ht::MLIST_SEARCH_TIP);
        search.trailing_clicked.then_some(MacroListIntent::Create)
    }

    /// Middle: the filtered tag tree (or the empty state) and the delete confirm.
    pub fn paint_list(&mut self, ui: &mut egui::Ui, cx: MacroListCtx<'_>) -> Vec<MacroListIntent> {
        let mut intents = Vec::new();
        let macros = cx.library.macros();
        let broken = cx.library.broken();
        let catalog = CatalogView::from(cx.library.catalog());
        if macros.is_empty() && broken.is_empty() {
            let clicked = crate::widgets::empty_state(
                ui,
                "No macros yet",
                Some("Create a macro to get started."),
                Some(crate::widgets::EmptyCta::Add("New macro")),
                None,
            );
            if clicked == crate::widgets::EmptyStateAction::Primary {
                intents.push(MacroListIntent::Create);
            }
        } else {
            // Search-then-navigate: while the filter field owns the keyboard,
            // ↑↓ move the selection, Enter hands focus to the list, Esc clears
            // the filter (or releases the field).
            let search_focused = ui.ctx().memory(|m| m.has_focus(macro_list_search_id()));
            if search_focused && crate::widgets::escape_clears(ui, &mut self.filter) {
                ui.ctx()
                    .memory_mut(|m| m.surrender_focus(macro_list_search_id()));
            }
            let filter = self.filter.clone();
            let tag_icons = program_tag_icons(ui.ctx(), catalog, cx.icons);
            let rows = macro_rows(macros, broken);
            let broken_names: Vec<&String> = broken.keys().collect();
            let selected = match cx.open_broken {
                Some(open) => broken_names
                    .iter()
                    .position(|n| n.as_str() == open)
                    .map(RowKey::Broken),
                None => (cx.selected < macros.len()).then_some(RowKey::Macro(cx.selected)),
            };
            let filters = cx.hotkey_tag_filters;
            let out = ListView::<RowKey, RowAction>::new(macro_list_id(), "macros")
                .query(crate::text::Query::new(&filter))
                .selected(selected)
                .keys(search_focused)
                .groups_open(false)
                .ungrouped("Untagged")
                .group_icons(|path| tag_icons.get(path).cloned().unwrap_or_default())
                .compact_groups(cx.compact_program_headers)
                .group_trailing(|ui, path| {
                    tag_hotkey_toggle(ui, filters, path)
                        .then(|| RowAction::ToggleTag(path.to_owned()))
                })
                .row_menu(|ui, &key| {
                    if let RowKey::Macro(i) = key {
                        if crate::widgets::menu_item(ui, "Duplicate", true) {
                            return Some(RowAction::Duplicate(i));
                        }
                    }
                    crate::widgets::menu_item_danger(ui, "Delete", true)
                        .then_some(RowAction::Delete(key))
                })
                .show(ui, &rows);

            match out.selected {
                Some(RowKey::Macro(i)) => intents.push(MacroListIntent::Select(i)),
                Some(RowKey::Broken(i)) => {
                    if let Some(name) = broken_names.get(i) {
                        intents.push(MacroListIntent::OpenBroken((*name).clone()));
                    }
                }
                None => {}
            }
            if out.activated.is_some() && search_focused {
                crate::layout::focus_list(ui.ctx(), macro_list_id());
            }
            match out.action {
                Some(RowAction::ToggleTag(tag)) => intents.push(MacroListIntent::ToggleTag(tag)),
                Some(RowAction::Duplicate(i)) => {
                    intents.push(MacroListIntent::Select(i));
                    intents.push(MacroListIntent::Duplicate(i));
                }
                Some(RowAction::Delete(key)) => {
                    let name = match key {
                        RowKey::Macro(i) => macros.get(i).map(|m| m.name.clone()),
                        RowKey::Broken(i) => broken_names.get(i).map(|n| (*n).clone()),
                    };
                    if let Some(name) = name {
                        let refs = delete_refs(cx.library, &name);
                        self.delete.open(MacroDelete { name, refs });
                    }
                }
                None => {}
            }
        }

        let answer = self.delete.show(
            ui.ctx(),
            |_| ("Delete Macro", crate::layout::Answers::Verb("Delete")),
            |ui, d| {
                ui.label(format!("Delete macro “{}”? This cannot be undone.", d.name));
                crate::layout::paint_ref_lines(ui, &d.refs);
            },
        );
        if let Some((d, crate::widgets::ConfirmChoice::Choice(0))) = answer {
            intents.push(MacroListIntent::Delete(d.name));
        }
        let answer = self.replace.show(
            ui.ctx(),
            |_| ("Overwrite", crate::layout::REPLACE_ANSWERS),
            |ui, r| r.paint(ui),
        );
        if let Some((r, crate::widgets::ConfirmChoice::Choice(i))) = answer {
            intents.push(MacroListIntent::RenameOnto {
                new_name: r.new_name,
                replace: crate::layout::replace_of(i),
            });
        }
        intents
    }

    /// Bottom bar: load / platform / save status and the hotkey-tag summary.
    pub fn paint_bottom(
        ui: &mut egui::Ui,
        status: MacroListStatus<'_>,
        filters: &[String],
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
    ) -> Option<MacroListIntent> {
        // True load failures only (a corrupt db). A macro that does not load
        // and per-macro validation issues show on the macro rows.
        if let Some(err) = status.load_error {
            StatusBanner::paint_prefixed_error(
                ui,
                PREFIX_LOAD_ERROR,
                &crate::widgets::status_banner::user_error_detail(err),
            );
        }
        if let Some(warn) = status.platform_warning {
            StatusBanner::paint_warn(ui, warn);
        }
        if let Some(err) = status.save_error {
            StatusBanner::paint_prefixed_error(
                ui,
                PREFIX_SAVE_ERROR,
                &crate::widgets::status_banner::user_error_detail(err),
            );
        }
        paint_hotkey_tag_footer(ui, filters, catalog, icons)
    }
}

/// Macro page center when there are no macros: New macro (primary) or Import
/// backup (secondary).
pub fn paint_empty_macros(ui: &mut egui::Ui) -> crate::widgets::EmptyStateAction {
    crate::layout::show_overflow(ui, "empty_macros", 1.0, |ui| {
        crate::widgets::empty_state(
            ui,
            "No macros yet",
            Some("Create a macro or import a backup to get started."),
            Some(crate::widgets::EmptyCta::Add("New macro")),
            Some(crate::widgets::EmptyCta::Import("Import backup")),
        )
    })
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Macro;

    /// Deleting a macro that two others run lists both Run Macro actions
    /// and its overlay buttons, from the delete's preview.
    #[test]
    fn delete_confirm_lists_what_the_delete_changes() {
        let mut cat = sqyre_persist::ProgramCatalog::default();
        for prog in ["Game", "General"] {
            cat.apply(&[sqyre_persist::EntityOp::create_program(prog)])
                .unwrap();
            cat.apply(&[sqyre_persist::EntityOp::create_in(
                prog,
                sqyre_persist::OverlayButtonConfig::new("Farm", ""),
            )])
            .unwrap();
        }
        let caller = |name: &str| {
            let mut m = Macro::new(name, 0, Vec::new());
            m.root = sqyre_domain::root_loop(vec![sqyre_domain::Action::new(
                sqyre_domain::ActionKind::RunMacro {
                    macro_name: "Farm".into(),
                },
            )]);
            m
        };
        let farm = Macro::new("Farm", 0, Vec::new());
        let lib = Library::new(vec![farm, caller("A"), caller("B")], BTreeMap::new(), cat);
        let refs = delete_refs(&lib, "Farm");
        assert_eq!(refs.len(), 4, "{refs:?}");
        for holder in ["“A”", "“B”", "in Game", "in General"] {
            assert!(
                refs.iter().any(|r| r.contains(holder)),
                "{holder}: {refs:?}"
            );
        }
        assert!(delete_refs(&lib, "A").is_empty());
        assert_eq!(lib.macros().len(), 3, "the preview changes nothing");
    }

    #[test]
    fn hotkey_tag_footer_keeps_overflow_pill_in_narrow_pane() {
        let filters: Vec<String> = ["alpha", "beta", "gamma", "delta", "epsilon"]
            .into_iter()
            .map(str::to_owned)
            .collect();
        let catalog = sqyre_persist::ProgramCatalog::default();
        let mut icons = IconCache::new();
        let ctx = egui::Context::default();
        let mut plus = None;
        for _ in 0..3 {
            let out = crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(120.0, 400.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                let _ = paint_hotkey_tag_footer(
                    &mut pane_ui,
                    &filters,
                    CatalogView::from(&catalog),
                    &mut icons,
                );
            });
            plus = plus.or_else(|| {
                out.iter().find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.job.text.starts_with('+') => {
                        Some((text.galley.job.text.clone(), clipped.clip_rect))
                    }
                    _ => None,
                })
            });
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

    fn groups(rows: &[ListRow<RowKey>]) -> Vec<(RowKey, Option<&str>)> {
        rows.iter().map(|r| (r.key, r.group_path())).collect()
    }

    fn no_broken() -> BTreeMap<String, BrokenEntry> {
        BTreeMap::new()
    }

    #[test]
    fn nests_slash_tags_leaf_only() {
        let macros = vec![
            m("alpha", &["combat"]),
            m("beta", &["combat/pve"]),
            m("epsilon", &[]),
        ];
        assert_eq!(
            groups(&macro_rows(&macros, &no_broken())),
            vec![
                (RowKey::Macro(0), Some("combat")),
                (RowKey::Macro(1), Some("combat/pve")),
                (RowKey::Macro(2), None)
            ]
        );
    }

    #[test]
    fn multi_tag_appears_under_each_leaf() {
        let macros = vec![m("beta", &["combat/pve", "farm"])];
        assert_eq!(
            groups(&macro_rows(&macros, &no_broken())),
            vec![
                (RowKey::Macro(0), Some("combat/pve")),
                (RowKey::Macro(0), Some("farm"))
            ]
        );
    }

    #[test]
    fn broken_entries_list_untagged_with_their_error() {
        let mut broken = no_broken();
        broken.insert(
            "bad".into(),
            BrokenEntry {
                key: serde_yaml::Value::String("bad".into()),
                yaml: serde_yaml::Value::Null,
                error: "unknown key \"fn\"".into(),
            },
        );
        let rows = macro_rows(&[m("good", &["farm"])], &broken);
        assert_eq!(
            groups(&rows),
            vec![(RowKey::Macro(0), Some("farm")), (RowKey::Broken(0), None)]
        );
        assert_eq!(
            rows[1].badge_and_hover(),
            (
                Some(crate::widgets::Severity::Error),
                Some("Does not load: unknown key \"fn\"")
            )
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
        crate::theme::install_fonts(&harness.ctx, Default::default());
        harness.run();
        use egui_kittest::kittest::Queryable;
        harness.get_by_label("Hotkeys").click();
        harness.run();
        assert!(*harness.state());
    }
}
