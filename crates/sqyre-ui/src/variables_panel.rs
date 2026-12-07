//! Macro variable declarations panel.

use crate::help;
use crate::help::chrome as ht;
use crate::layout::{ListOrder, ListRow, ListView};
use crate::widgets::status_banner::StatusBanner;
use crate::widgets::{FieldLabel, TextWidth};
use egui;
use sqyre_domain::{builtin_variable_catalog, Macro, VariableDecl, VariableType};
use sqyre_ports::SharedRuntimeVars;
use sqyre_validate::validate_variable_assignment_name;

/// Default bottom-pane share when declared + runtime/builtins split the body.
const BOTTOM_SHARE: f32 = 0.38;
/// Soft floors for the split (height shares the compact floater ladder).
const MIN_BOTTOM_H: f32 = crate::layout::FLOATER_MIN_COMPACT[1] - (8.0 * 2.0 + 4.0);
const MIN_TOP_H: f32 = crate::layout::FLOATER_MIN_COMPACT[1];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum BottomTab {
    #[default]
    Runtime,
    Builtins,
}

#[derive(Debug, Default)]
pub struct VariablesPanelUi {
    pub open: bool,
    /// Index into `macro_.variable_decls` being edited, or `None` for add-new.
    editing: Option<EditState>,
    status_banner: StatusBanner,
    synced_macro: String,
    bottom_tab: BottomTab,
    /// Cached display count for the Built-ins tab (avoids opening X11 every frame).
    cached_monitor_count: Option<usize>,
    declared_filter: String,
    runtime_filter: String,
    /// Painted height of each bottom tab section, measured last frame so the
    /// declared list can reclaim whatever the bottom does not need.
    runtime_section_h: Option<f32>,
    builtins_section_h: Option<f32>,
}

#[derive(Debug, Clone)]
struct EditState {
    /// `None` = adding a new decl; `Some(i)` = editing decls[i].
    index: Option<usize>,
    name: String,
    type_: VariableType,
    initial_value: String,
    description: String,
    /// Snapshot at open for dirty Save enablement.
    baseline_name: String,
    baseline_type: VariableType,
    baseline_initial: String,
    baseline_description: String,
}

impl EditState {
    fn save_enabled(&self) -> bool {
        self.name != self.baseline_name
            || self.type_ != self.baseline_type
            || self.initial_value != self.baseline_initial
            || self.description != self.baseline_description
    }
}

impl VariablesPanelUi {
    pub fn open_for_tests(&mut self, builtins: bool) {
        self.open = true;
        self.bottom_tab = if builtins {
            BottomTab::Builtins
        } else {
            BottomTab::Runtime
        };
    }

    pub(crate) fn sync_macro(&mut self, macro_name: &str) {
        if self.synced_macro == macro_name {
            return;
        }
        self.synced_macro = macro_name.to_string();
        self.editing = None;
        self.status_banner.clear();
        self.declared_filter.clear();
        self.runtime_filter.clear();
    }

    /// Cached display count for the Built-ins tab (queries capture once).
    fn resolve_monitor_count(&mut self) -> usize {
        *self
            .cached_monitor_count
            .get_or_insert_with(|| crate::host::get().monitors().count())
    }

    /// Paint into the shell right panel. Returns true when the caller should
    /// persist the macro. Esc closes the panel after inline edits cancel.
    /// Variables of `macro_` (the selected macro; `None` when there are none).
    /// Returns whether the macro changed and should be persisted.
    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        macro_: Option<&mut Macro>,
        enabled: bool,
        runtime_vars: &SharedRuntimeVars,
        running: bool,
    ) -> bool {
        let Some(macro_) = macro_ else {
            ui.label("No macros yet");
            return false;
        };
        if !self.open {
            return false;
        }
        self.sync_macro(&macro_.name);
        let num_monitors = self.resolve_monitor_count();
        let mut persist = false;

        // Split remaining height between declared list (top) and Runtime/Built-ins.
        // Two `section_separator` hairlines + egui `item_spacing` + the tab row.
        let tab_chrome = 2.0 * ui.spacing().item_spacing.y
            + ui.spacing().interact_size.y
            + ui.spacing().item_spacing.y;
        /// Compact Runtime strip when there is no snapshot to list
        /// (heading + two-line empty state); the declared list takes
        /// the leftover instead of leaving a dead band at the bottom.
        const RUNTIME_EMPTY_H: f32 = 84.0;
        let runtime_snap = matches!(self.bottom_tab, BottomTab::Runtime)
            .then(|| runtime_vars.snapshot())
            .unwrap_or_default();
        let runtime_empty =
            matches!(self.bottom_tab, BottomTab::Runtime) && runtime_snap.is_empty();
        // The bottom tab hugs its measured height (capped at the share
        // it used to claim); the declared list absorbs the slack, so a
        // short bottom section no longer leaves a dead band above the
        // window edge.
        let measured_bottom = match self.bottom_tab {
            BottomTab::Runtime => self.runtime_section_h,
            BottomTab::Builtins => self.builtins_section_h,
        };
        let avail = ui.available_height();
        let need = tab_chrome + MIN_BOTTOM_H + MIN_TOP_H;
        let (top_h, bottom_h) = if runtime_empty {
            let cap = RUNTIME_EMPTY_H.min((avail - tab_chrome - MIN_TOP_H).max(1.0));
            let bottom = measured_bottom.map(|h| h.min(cap)).unwrap_or(cap);
            ((avail - tab_chrome - bottom).max(1.0), bottom)
        } else if avail >= need {
            let cap = ((avail - tab_chrome) * BOTTOM_SHARE).max(MIN_BOTTOM_H);
            let bottom = measured_bottom.map(|h| h.min(cap)).unwrap_or(cap);
            ((avail - tab_chrome - bottom).max(MIN_TOP_H), bottom)
        } else {
            let body = (avail - tab_chrome).max(1.0);
            let bottom = (body * BOTTOM_SHARE).max(1.0);
            let top = (body - bottom).max(1.0);
            (top, bottom)
        };

        ui.add_enabled_ui(enabled, |ui| {
            persist |= self.body(ui, macro_, top_h);
        });
        crate::layout::section_separator(ui);
        crate::layout::show_overflow(ui, "var_tabs", 1.0, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.bottom_tab, BottomTab::Runtime, "Runtime")
                    .on_hover_text(help::VAR_TAB_RUNTIME);
                ui.selectable_value(&mut self.bottom_tab, BottomTab::Builtins, "Built-ins")
                    .on_hover_text(help::VAR_TAB_BUILTINS);
            });
        });
        crate::layout::section_separator(ui);
        let section_h = match self.bottom_tab {
            BottomTab::Runtime => self.show_runtime(ui, runtime_snap, running, bottom_h),
            BottomTab::Builtins => self.show_builtins(ui, num_monitors, bottom_h),
        };
        let slot = match self.bottom_tab {
            BottomTab::Runtime => &mut self.runtime_section_h,
            BottomTab::Builtins => &mut self.builtins_section_h,
        };
        // Converge the split on the real painted height (one frame lag,
        // like the edit tip's `fields_height`).
        if slot.map(|h| (h - section_h).abs() > 1.0).unwrap_or(true) {
            *slot = Some(section_h);
            ui.ctx().request_repaint();
        }

        // Esc after body so inline edits cancel first.
        if crate::widgets::consume_escape(ui) {
            self.open = false;
        }
        if running {
            ui.ctx().request_repaint();
        }
        persist
    }

    /// Paints the Runtime section; returns its painted height (chrome plus the
    /// scroll's real content height, not the claimed viewport).
    fn show_runtime(
        &mut self,
        ui: &mut egui::Ui,
        mut snap: Vec<(String, String)>,
        running: bool,
        max_h: f32,
    ) -> f32 {
        let start = ui.cursor().min.y;
        snap.sort_by(|(a, _), (b, _)| crate::macro_page::meta::cmp_display_name(a, b));
        crate::layout::heading_with_count(
            ui,
            if running {
                "Live runtime"
            } else {
                "Last runtime"
            },
            snap.len(),
        );
        if snap.is_empty() {
            let (title, body) = if running {
                ("Waiting for variables…", None)
            } else {
                (
                    "No runtime values yet",
                    Some("Run a macro to capture them."),
                )
            };
            let _ = crate::widgets::empty_state(ui, title, body, None, None);
            return ui.cursor().min.y - start;
        }
        crate::widgets::search_field(
            ui,
            &mut self.runtime_filter,
            crate::widgets::SearchFieldOpts {
                hint: "Filter runtime variables…",
                focus_id: None,
                clearable: true,
                stable_id: Some(egui::Id::new("runtime_vars_filter")),
                trailing: None,
            },
        );
        let chrome = ui.cursor().min.y - start;
        let q = self.runtime_filter.trim().to_owned();
        let rows: Vec<ListRow<String>> = snap
            .into_iter()
            .map(|(name, value)| {
                ListRow::new(name.clone(), name)
                    .keywords([value.clone()])
                    .trailing(value)
            })
            .collect();
        let shown = rows.iter().filter(|r| r.matches_query(&q)).count();
        let list_h = hug_height(ui, shown, max_h - chrome);
        ui.allocate_ui(egui::vec2(crate::layout::visible_width(ui), list_h), |ui| {
            ListView::<String>::new(egui::Id::new("runtime_vars"), "variables")
                .order(ListOrder::Given)
                .query(&q)
                .show(ui, &rows);
        });
        chrome + list_h
    }

    /// Paints the Built-ins section; returns its painted height like
    /// [`show_runtime`]. Descriptions are fixed prose, so they wrap — the
    /// Extend+H-scroll treatment is only for user data rows.
    fn show_builtins(&self, ui: &mut egui::Ui, num_monitors: usize, max_h: f32) -> f32 {
        let start = ui.cursor().min.y;
        ui.label(
            egui::RichText::new(
                "Set automatically by the runtime or certain actions. Names are fixed.",
            )
            .weak(),
        );
        let catalog = builtin_variable_catalog(num_monitors);
        let chrome = ui.cursor().min.y - start;
        let rows: Vec<ListRow<String>> = catalog
            .iter()
            .map(|info| {
                ListRow::new(
                    info.name.clone(),
                    format!("{} — {}", info.name, info.description),
                )
            })
            .collect();
        let list_h = hug_height(ui, rows.len(), max_h - chrome);
        ui.allocate_ui(egui::vec2(crate::layout::visible_width(ui), list_h), |ui| {
            ListView::<String>::new(egui::Id::new("builtin_vars"), "built-in variables")
                .order(ListOrder::Given)
                .show(ui, &rows);
        });
        chrome + list_h
    }

    fn body(&mut self, ui: &mut egui::Ui, macro_: &mut Macro, max_h: f32) -> bool {
        let mut persist = false;

        let pane = crate::layout::visible_width(ui);
        let count = crate::layout::count_text(macro_.variable_decls.len());
        let need = crate::text::text_width(ui, "Declared variables", egui::TextStyle::Heading)
            + crate::text::text_width(ui, &count, egui::TextStyle::Body)
            + crate::text::text_width(ui, "+ Add", egui::TextStyle::Button)
            + ui.spacing().button_padding.x * 2.0
            + ui.spacing().item_spacing.x * 4.0
            + 16.0;
        if need <= pane {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.set_max_width(pane);
                ui.horizontal(|ui| {
                    crate::help::tip(ui.heading("Declared variables"), crate::help::VARS_DECLARED);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(crate::widgets::Button::add("Add variable"))
                            .clicked()
                        {
                            self.editing = Some(EditState {
                                index: None,
                                name: String::new(),
                                type_: VariableType::Auto,
                                initial_value: String::new(),
                                description: String::new(),
                                baseline_name: String::new(),
                                baseline_type: VariableType::Auto,
                                baseline_initial: String::new(),
                                baseline_description: String::new(),
                            });
                            self.status_banner.clear();
                        }
                        crate::layout::count_suffix(ui, macro_.variable_decls.len());
                    });
                });
            });
        } else {
            crate::layout::show_overflow(ui, "var_declared_header", 1.0, |ui| {
                ui.horizontal(|ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    crate::help::tip(ui.heading("Declared variables"), crate::help::VARS_DECLARED);
                    crate::layout::count_suffix(ui, macro_.variable_decls.len());
                    if ui
                        .add(crate::widgets::Button::add("Add variable"))
                        .clicked()
                    {
                        self.editing = Some(EditState {
                            index: None,
                            name: String::new(),
                            type_: VariableType::Auto,
                            initial_value: String::new(),
                            description: String::new(),
                            baseline_name: String::new(),
                            baseline_type: VariableType::Auto,
                            baseline_initial: String::new(),
                            baseline_description: String::new(),
                        });
                        self.status_banner.clear();
                    }
                });
            });
        }
        crate::widgets::search_field(
            ui,
            &mut self.declared_filter,
            crate::widgets::SearchFieldOpts {
                hint: "Filter declared variables…",
                focus_id: None,
                clearable: true,
                stable_id: Some(egui::Id::new("declared_vars_filter")),
                trailing: None,
            },
        );
        crate::layout::section_separator(ui);

        let mut remove_idx: Option<usize> = None;
        let mut start_edit: Option<usize> = None;

        // Reserve space for optional edit form / status below the list.
        let edit_reserve = if self.editing.is_some() { 168.0 } else { 0.0 };
        let status_reserve = if self.status_banner.is_set() {
            24.0
        } else {
            0.0
        };
        let list_h =
            (max_h - crate::layout::metrics::MIN_EDITOR_BODY_H - edit_reserve - status_reserve)
                .max(crate::layout::metrics::MIN_EDITOR_BODY_H);
        let list_w = crate::layout::visible_width(ui);
        let rows: Vec<ListRow<usize>> = macro_
            .variable_decls
            .iter()
            .enumerate()
            .map(|(i, d)| {
                let mut trailing = d.type_.as_str().to_owned();
                if !d.initial_value.trim().is_empty() {
                    trailing.push_str(&format!(" = {}", d.initial_value));
                }
                let hover = if d.description.trim().is_empty() {
                    ht::VARS_ROW_MENU.to_owned()
                } else {
                    format!("{}\n\n{}", d.description, ht::VARS_ROW_MENU)
                };
                ListRow::new(i, d.name.clone())
                    .keywords([d.description.clone()])
                    .trailing(trailing)
                    .hover(hover)
            })
            .collect();
        let editing = self.editing.as_ref().and_then(|e| e.index);
        let q = self.declared_filter.trim().to_owned();
        let out = ui
            .allocate_ui(egui::vec2(list_w.max(1.0), list_h.max(1.0)), |ui| {
                ListView::<usize, DeclaredAction>::new(
                    egui::Id::new("declared_vars"),
                    "declared variables",
                )
                .order(ListOrder::Given)
                .query(&q)
                .selected(editing)
                .row_menu(|ui, &i| {
                    if crate::widgets::menu_item(ui, "Edit", true) {
                        return Some(DeclaredAction::Edit(i));
                    }
                    crate::widgets::menu_item_danger(ui, "Remove", true)
                        .then_some(DeclaredAction::Remove(i))
                })
                .show(ui, &rows)
            })
            .inner;
        // Clicking a row edits it; the row menu also offers Remove.
        match out.action {
            Some(DeclaredAction::Edit(i)) => start_edit = Some(i),
            Some(DeclaredAction::Remove(i)) => remove_idx = Some(i),
            None => start_edit = out.clicked.or(start_edit),
        }

        if let Some(i) = start_edit {
            if let Some(d) = macro_.variable_decls.get(i).cloned() {
                self.editing = Some(EditState {
                    index: Some(i),
                    name: d.name.clone(),
                    type_: d.type_,
                    initial_value: d.initial_value.clone(),
                    description: d.description.clone(),
                    baseline_name: d.name,
                    baseline_type: d.type_,
                    baseline_initial: d.initial_value,
                    baseline_description: d.description,
                });
                self.status_banner.clear();
            }
        }
        if let Some(i) = remove_idx {
            if i < macro_.variable_decls.len() {
                let name = macro_.variable_decls[i].name.clone();
                macro_.remove_variable_decl(&name);
                self.editing = None;
                self.status_banner.set_ok(format!("Removed {name}"));
                persist = true;
            }
        }

        if let Some(edit) = self.editing.clone() {
            crate::layout::section_separator(ui);
            ui.heading(if edit.index.is_some() {
                "Edit variable"
            } else {
                "New variable"
            });
            persist |= self.edit_form(ui, macro_, edit);
        }

        self.status_banner.paint(ui);

        persist
    }

    fn edit_form(&mut self, ui: &mut egui::Ui, macro_: &mut Macro, mut edit: EditState) -> bool {
        let mut persist = false;

        crate::widgets::text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", help::VAR_NAME),
            &mut edit.name,
            TextWidth::Fixed(160.0),
        );
        crate::layout::pair_labeled(ui, egui_phosphor::regular::LIST_BULLETS, "Type", |ui| {
            for (label, ty) in [
                ("auto", VariableType::Auto),
                ("text", VariableType::Text),
                ("number", VariableType::Number),
            ] {
                if ui
                    .add(crate::widgets::Button::chip(label, edit.type_ == ty).tip(help::VAR_TYPE))
                    .clicked()
                {
                    edit.type_ = ty;
                }
            }
        });
        crate::widgets::num_text_field(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::FUNCTION,
                "Initial",
                help::VAR_INITIAL,
            ),
            &mut edit.initial_value,
            crate::widgets::NumFieldOpts {
                width: 220.0,
                range: i32::MIN..=i32::MAX,
            },
        );
        crate::widgets::text_field(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::CHAT_TEXT,
                "Description",
                help::VAR_DESC,
            ),
            &mut edit.description,
            TextWidth::Fixed(280.0),
        );

        match crate::widgets::save_row(ui, edit.save_enabled()) {
            crate::widgets::ConfirmCancel::Cancel => {
                self.editing = None;
                self.status_banner.clear();
                return false;
            }
            crate::widgets::ConfirmCancel::None => {
                self.editing = Some(edit);
                return false;
            }
            crate::widgets::ConfirmCancel::Confirm => {}
        }

        let trimmed = edit.name.trim().to_string();
        match validate_variable_assignment_name(&trimmed) {
            Ok(()) => {
                let collision = macro_.variable_decls.iter().enumerate().any(|(i, d)| {
                    d.name.eq_ignore_ascii_case(&trimmed)
                        && edit.index.map(|ei| ei != i).unwrap_or(true)
                });
                if collision {
                    self.status_banner
                        .set_err(format!("variable {trimmed:?} already exists"));
                    self.editing = Some(edit);
                } else {
                    if let Some(i) = edit.index {
                        if let Some(old) = macro_.variable_decls.get(i) {
                            if !old.name.eq_ignore_ascii_case(&trimmed) {
                                macro_.remove_variable_decl(&old.name.clone());
                            }
                        }
                    }
                    macro_.upsert_variable(VariableDecl {
                        name: trimmed.clone(),
                        type_: edit.type_,
                        initial_value: edit.initial_value.clone(),
                        description: edit.description.clone(),
                    });
                    self.editing = None;
                    self.status_banner.set_ok(format!("Saved {trimmed}"));
                    persist = true;
                }
            }
            Err(e) => {
                self.status_banner.set_err(e.to_string());
                self.editing = Some(edit);
            }
        }

        persist
    }
}

/// Declared-variable row menu result.
enum DeclaredAction {
    Edit(usize),
    Remove(usize),
}

/// List box height that hugs `rows` compact rows, capped at `max_h`.
fn hug_height(ui: &egui::Ui, rows: usize, max_h: f32) -> f32 {
    let row_h = crate::layout::RowSize::Compact.height(ui);
    (rows.max(1) as f32 * row_h)
        .min(max_h)
        .max(crate::layout::metrics::MIN_SCROLL_BODY_H.min(max_h.max(row_h)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_ports::RuntimeVarSink;

    fn run_panel(
        builtins: bool,
        vars: &[(&str, &str)],
        screen: egui::Vec2,
    ) -> (egui::Rect, Vec<egui::epaint::ClippedShape>) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut panel = VariablesPanelUi::default();
        panel.open_for_tests(builtins);
        let mut macro_ = crate::demo_data::demo_macro();
        let runtime = SharedRuntimeVars::new();
        runtime.publish(
            &vars
                .iter()
                .map(|(n, v)| (n.to_string(), v.to_string()))
                .collect::<Vec<_>>(),
        );
        let mut last = None;
        let mut host = egui::Rect::NOTHING;
        // Extra frames let the measured bottom-section split converge.
        for frame in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::pos2(0.0, 0.0), screen)),
                time: Some(frame as f64 * 0.1),
                predicted_dt: 0.1,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let (rect, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
                let mut host_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(rect)
                        .layout(egui::Layout::top_down(egui::Align::Min)),
                );
                host_ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                host = host_ui.max_rect();
                let _ = panel.paint(&mut host_ui, Some(&mut macro_), true, &runtime, false);
            });
            last = Some(std::mem::take(&mut out.shapes));
            out.drop_without_applying_deltas();
        }
        (host, last.unwrap())
    }

    #[test]
    fn clicking_a_declared_variable_opens_its_edit_form() {
        use egui_kittest::kittest::Queryable;
        struct State {
            panel: VariablesPanelUi,
            macro_: Macro,
            runtime: SharedRuntimeVars,
        }
        let mut macro_ = Macro::new("m", 0, Vec::new());
        macro_.upsert_variable(VariableDecl {
            name: "gold".into(),
            type_: VariableType::Auto,
            initial_value: String::new(),
            description: String::new(),
        });
        let mut panel = VariablesPanelUi::default();
        panel.open_for_tests(false);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(500.0, 600.0))
            .build_ui_state(
                |ui, st: &mut State| {
                    let _ = st
                        .panel
                        .paint(ui, Some(&mut st.macro_), true, &st.runtime, false);
                },
                State {
                    panel,
                    macro_,
                    runtime: SharedRuntimeVars::new(),
                },
            );
        harness.run();
        harness.get_by_label("gold").click();
        harness.run();
        let editing = harness.state().panel.editing.as_ref().and_then(|e| e.index);
        assert_eq!(editing, Some(0));
    }

    #[test]
    fn runtime_filter_uses_fuzzy_subsequence() {
        let rows = [("alpha", "1"), ("beta", "two"), ("gamma", "3")];
        let q = "apha"; // subsequence of "alpha", not a contiguous substring
        let filtered: Vec<_> = rows
            .iter()
            .filter(|(name, value)| {
                crate::text::fuzzy_match_fold(q, name) || crate::text::fuzzy_match_fold(q, value)
            })
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(filtered, vec!["alpha"]);
    }

    /// The bottom tab hugs its content: a couple of runtime rows must not
    /// leave a dead band between the list viewport and the host edge.
    #[test]
    fn short_runtime_list_reaches_window_bottom() {
        let (host, shapes) = run_panel(
            false,
            &[("alpha", "1"), ("beta", "two")],
            egui::vec2(900.0, 700.0),
        );
        // Prefer clips that sit in the lower half of the host (runtime list).
        let bottom = shapes
            .iter()
            .map(|c| c.clip_rect)
            .filter(|r| {
                r.width() > 100.0
                    && r.height() > 20.0
                    && r.min.y > host.center().y
                    && r.max.y <= host.bottom() + 1.0
            })
            .map(|r| r.max.y)
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            bottom.is_finite() && host.bottom() - bottom <= 24.0,
            "bottom section viewport ends {bottom} but host ends {} — dead band below the list",
            host.bottom()
        );
    }

    /// Fixed-prose descriptions wrap instead of overflowing a few px — the
    /// Built-ins list must not paint a horizontal scrollbar.
    #[test]
    fn builtins_list_has_no_horizontal_scrollbar() {
        let (host, shapes) = run_panel(true, &[], egui::vec2(900.0, 700.0));
        let hbar = shapes.iter().any(|c| match &c.shape {
            egui::Shape::Rect(r) => {
                r.rect.height() <= 6.0
                    && r.rect.width() > 60.0
                    && r.rect.width() < host.width()
                    && r.rect.min.y > host.top()
            }
            _ => false,
        });
        assert!(!hbar, "built-ins list painted a horizontal scrollbar");
    }
}
