//! Data Editor panel chrome: the right panel's entity-list bar (search,
//! expand/collapse, item sort) and the left panel's program bar (search,
//! add running programs, new program, list scope).

use super::tabs::{EditorTab, SearchScope};
use super::{DataEditor, DataEditorCtx};
use crate::icons::cache::IconCache;
use egui;
use sqyre_persist::{CatalogView, ProgramCatalog, UserSettings};

impl DataEditor {
    /// Entity-list chrome for the shell right panel: search toggle, expand /
    /// collapse, item sort, and the query field. The Programs tab has no
    /// entity list, so no chrome.
    pub(super) fn ui_list_chrome(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &ProgramCatalog,
        icons: &mut IconCache,
        settings: &mut UserSettings,
    ) {
        if matches!(self.nav.tab, EditorTab::Programs) {
            return;
        }
        ui.horizontal(|ui| {
            let tip = if self.nav.search_open {
                "Hide search"
            } else {
                "Search this tab's list"
            };
            let just_opened = search_toggle(ui, &mut self.nav.search_open, tip);
            self.paint_list_expand_collapse(ui, CatalogView::new(catalog));
            self.ui_items_sort(ui, catalog, icons, settings);
            if self.nav.search_open {
                let hint = format!("Search {}…", self.nav.tab.label());
                let changed = search_field(
                    ui,
                    &mut self.nav.search,
                    &hint,
                    egui::Id::new("de_header_search"),
                    just_opened,
                );
                if changed && self.nav.selected_program.is_some() {
                    // A newly-visible selection can scroll into view after filter edits.
                    self.nav.scroll_entities_to_selection = true;
                }
            }
        });
    }

    /// Shell left top bar: program search toggle, Add running programs, New
    /// program, list scope, and the query field.
    pub fn paint_program_bar(&mut self, ui: &mut egui::Ui, env: &mut DataEditorCtx<'_>) {
        ui.horizontal(|ui| {
            let tip = if self.nav.program_search_open {
                "Hide search"
            } else {
                "Search programs"
            };
            let just_opened = search_toggle(ui, &mut self.nav.program_search_open, tip);
            if crate::host::get().has_capture() {
                self.ui_add_running_programs(ui);
            }
            if ui.add(crate::widgets::Button::add("New program")).clicked() {
                self.new_program(env);
            }
            self.ui_list_scope(ui);
            if self.nav.program_search_open {
                search_field(
                    ui,
                    &mut self.nav.program_search,
                    "Search programs…",
                    egui::Id::new("de_program_search"),
                    just_opened,
                );
            }
        });
    }

    /// Funnel for which programs the entity list covers. Programs has no
    /// entity list, so no scope choice.
    fn ui_list_scope(&mut self, ui: &mut egui::Ui) {
        if matches!(self.nav.tab, EditorTab::Programs) {
            return;
        }
        // Tinted while a non-default scope is active since the icon can't show the selection.
        let scope_btn = ui.add(
            crate::widgets::Button::icon(egui_phosphor::regular::FUNNEL, "List scope").tone(
                crate::widgets::ButtonTone::accent_if(
                    self.nav.search_scope != SearchScope::SelectedProgram,
                ),
            ),
        );
        let mut scope = self.nav.search_scope;
        crate::widgets::context_menu_popup(
            ui,
            scope_btn.id.with("scope_menu"),
            scope_btn.clicked(),
            Some(scope_btn.rect),
            |ui| {
                for &s in SearchScope::ALL {
                    ui.radio_value(&mut scope, s, s.label());
                }
            },
        );
        if scope != self.nav.search_scope {
            self.nav.search_scope = scope;
            // Same as a tab switch: open + scroll to the selected program's group.
            self.nav.scroll_entities_to_selection = self.nav.selected_program.is_some();
        }
    }

    /// Adds one catalog entry per open window, with a spinner while the
    /// window list is loading.
    fn ui_add_running_programs(&mut self, ui: &mut egui::Ui) {
        let pending = self.jobs.running_programs_pending.is_some();
        if pending {
            crate::widgets::brand_spinner(ui);
        }
        if ui
            .add_enabled(
                !pending,
                crate::widgets::Button::icon(
                    egui_phosphor::regular::PERSON_SIMPLE_RUN,
                    crate::help::chrome::ED_ADD_ALL_PROGRAMS,
                )
                .tone(crate::widgets::ButtonTone::Start),
            )
            .clicked()
        {
            self.start_add_running_programs();
        }
    }

    /// Item sort for the Items and Match Check tabs. Stays beside the list
    /// controls; it is not part of the collapsible search field.
    fn ui_items_sort(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &ProgramCatalog,
        icons: &mut IconCache,
        settings: &mut UserSettings,
    ) {
        if !matches!(self.nav.tab, EditorTab::Items | EditorTab::MatchCheck) {
            return;
        }
        use sqyre_domain::CatalogItemSort as Sort;
        let sort_btn = ui.add(
            crate::widgets::Button::icon(egui_phosphor::regular::SORT_ASCENDING, "Sort items")
                .tone(crate::widgets::ButtonTone::accent_if(
                    settings.ui.data_editor_items_sort != Sort::NameAsc,
                )),
        );
        // `Popup` (not `Menu`) kind + `parent_popup`: picking a radio,
        // editing the tag chips, clicking a tag suggestion, or using a
        // chip's right-click menu must not dismiss it — those nested
        // popups live on their own egui layers, which `CloseOnClickOutside`
        // counts as outside. It still closes on a true outside click or
        // Escape. Temp-data bool, not `open_memory`: the chip context menus
        // hold the single `Memory::popups` slot while open.
        let sort_menu_id = sort_btn.id.with("sort_menu");
        let mut open = ui
            .ctx()
            .data(|d| d.get_temp::<bool>(sort_menu_id.with("open")))
            .unwrap_or(false);
        if sort_btn.clicked() {
            open = !open;
        }
        let mut sort_changed = false;
        crate::widgets::button_parent_popup(&sort_btn, sort_menu_id, &mut open, |ui| {
            for &s in Sort::ALL {
                if ui
                    .radio_value(&mut settings.ui.data_editor_items_sort, s, s.label())
                    .changed()
                {
                    sort_changed = true;
                }
            }
            if settings.ui.data_editor_items_sort == Sort::Tags {
                crate::layout::stroke_separator(ui);
                crate::layout::Section::sub("Tag priority").header(ui);
                let suggestions =
                    crate::editor_programs::collect_all_item_tags(CatalogView::from(catalog));
                let program_icons = icons.program_name_icons(ui.ctx(), CatalogView::from(catalog));
                let edit = crate::widgets::tag_chip_editor(
                    ui,
                    &mut settings.ui.data_editor_items_tag_priority,
                    &mut self.nav.items_tag_priority_draft,
                    &suggestions,
                    crate::widgets::TagChipOptions {
                        enabled: true,
                        show_add_button: true,
                        label_name: None,
                        draft_hover: Some(
                            "Drag chips to set priority. Unmatched items sort by name after.",
                        ),
                        draft_hint: Some("Priority tag…"),
                        reorderable: true,
                        signed_filters: false,
                        single_row: false,
                        locked: &[],
                        locked_hover: None,
                        program_icons: Some(&program_icons),
                        draft_width: None,
                        draft_id: None,
                    },
                );
                if edit.changed {
                    sort_changed = true;
                }
            }
        });
        ui.ctx()
            .data_mut(|d| d.insert_temp(sort_menu_id.with("open"), open));
        if sort_changed {
            crate::settings::save_to_banner(settings, &mut self.status_banner, "item sort");
        }
    }
}

/// Magnifier toggle for a panel's query field; returns true on the click that
/// opened it (so the caller can focus the freshly-shown field).
fn search_toggle(ui: &mut egui::Ui, open: &mut bool, tip: &str) -> bool {
    let tone = crate::widgets::ButtonTone::accent_if(*open);
    let toggle = ui.add(
        crate::widgets::Button::icon(egui_phosphor::regular::MAGNIFYING_GLASS, tip).tone(tone),
    );
    let just_opened = toggle.clicked() && !*open;
    if toggle.clicked() {
        *open = !*open;
    }
    just_opened
}

/// The query field shown by a search toggle. The query is kept (and keeps
/// filtering only while visible) when the field hides. `stable_id` keeps
/// keyboard focus while the field toggles. Returns whether the query changed.
fn search_field(
    ui: &mut egui::Ui,
    query: &mut String,
    hint: &str,
    stable_id: egui::Id,
    just_opened: bool,
) -> bool {
    // Hug the query text (plus the eraser slot) but stay clear of the
    // buttons. The magnifier toggle beside it already marks the field, so
    // the pair is bare.
    let width = (crate::widgets::name_edit_width(ui, query, hint)
        + crate::widgets::search_slot_width(ui))
    .min((ui.available_width() * 0.45).max(80.0));
    let height = ui.spacing().interact_size.y;
    let out = ui
        .allocate_ui(egui::vec2(width, height), |ui| {
            crate::widgets::search_field(
                ui,
                query,
                crate::widgets::SearchFieldOpts {
                    hint,
                    clearable: true,
                    stable_id: Some(stable_id),
                    bare: true,
                    ..Default::default()
                },
            )
        })
        .inner;
    if just_opened {
        out.response.request_focus();
    }
    out.changed
}
