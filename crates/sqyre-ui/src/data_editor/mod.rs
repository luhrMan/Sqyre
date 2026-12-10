//! Data Editor shell surface: Programs (Overlay) / Items (Masks) / Coordinates / Tools.

pub(crate) mod collection_capture;
mod dialogs;
mod entity_drafts;
pub(crate) mod form_fields;
mod form_state;
mod forms;
pub mod helpers;
mod jobs;
mod lists;
pub(crate) mod mask_preview;
mod match_check;
pub mod nav;
mod overlay;
mod persist;
pub(crate) mod preview;
mod preview_state;
mod programs_panel;
mod running_programs;
mod tabs;
mod toolbar;
mod variants;

use crate::editor_programs::is_editor_listed_program;
use crate::icons::cache::IconCache;
use crate::paint_ctx::CatalogPaint;
use crate::pickers::PickerResult;
use crate::preview_tooltip::PreviewTooltipCache;
use crate::widgets::status_banner::StatusBanner;
use dialogs::{ConfirmSubject, EditorPrompts, PendingConfirm};
use egui;
use form_fields::FormDrafts;
use jobs::BackgroundJobs;
use nav::EditorNav;
use preview_state::PreviewState;
use sqyre_domain::RefHolder;
use sqyre_domain::{Macro, ProgramEntityKind};
use sqyre_hotkeys::ScreenClickBridge;
use sqyre_persist::{
    CatalogView, Database, Library, OverlayButtonConfig, ProgramCatalog, UserSettings,
};
pub use tabs::EditorTab;

/// Mutable session host for Data Editor persist/jobs.
/// Paint and list code take [`CatalogView`] / [`CatalogPaint`] instead.
pub struct DataEditorCtx<'a> {
    pub ctx: &'a egui::Context,
    pub db: &'a mut Database,
    /// The macros and program catalog.
    pub library: &'a mut Library,
    pub icons: &'a mut IconCache,
    pub screen_click: &'a ScreenClickBridge,
    pub settings: &'a mut UserSettings,
    /// Live hotkey tag selection. A program rename rewrites name tags here too.
    pub hotkey_tag_filters: &'a mut Vec<String>,
}

#[derive(Default)]
pub struct DataEditor {
    /// Window open state, tab, search/scope, selection, and list cache.
    pub nav: EditorNav,
    /// Editable form buffers for the currently selected entity.
    drafts: FormDrafts,
    /// Confirm / variant-name / icon-picker / window-picker modals.
    prompts: EditorPrompts,
    pub status_banner: StatusBanner,
    /// Zoom/pan, refresh, and mask-grid state for the form previews.
    previews: PreviewState,
    /// ScreenCap / collection / running-program jobs and related one-shot flags.
    jobs: BackgroundJobs,
    match_check: match_check::MatchCheckTool,
}

impl DataEditor {
    /// Take the one-shot flag set when a program rename rewrote name tags.
    pub fn take_hotkey_refresh(&mut self) -> bool {
        self.jobs.take_hotkey_refresh()
    }

    /// Live Overlay-tab form as an on-screen button preview (position, size, icon, style).
    ///
    /// The overlay button selected on the Overlay tab, as stored.
    pub(crate) fn selected_overlay_button<'c>(
        &self,
        catalog: CatalogView<'c>,
    ) -> Option<&'c OverlayButtonConfig> {
        let program = self.nav.selected_program.as_deref()?;
        let name = self.nav.selected_entity.as_deref()?;
        catalog.get(program)?.overlay_buttons.get(name)
    }

    /// True when the selected overlay button is the Quick Access hub.
    pub(crate) fn selected_is_quick_access_hub(&self) -> bool {
        matches!(
            (self.nav.selected_program.as_deref(), self.nav.selected_entity.as_deref()),
            (Some(p), Some(n)) if sqyre_persist::is_quick_access_hub(p, n)
        )
    }

    /// Overlay viewport id of the selected overlay button.
    pub(crate) fn selected_overlay_button_id(&self) -> Option<String> {
        Some(sqyre_persist::overlay_button_id(
            self.nav.selected_program.as_deref()?,
            self.nav.selected_entity.as_deref()?,
        ))
    }

    /// Shown while a button is selected for editing, even before Save is clicked.
    /// Called from `sync_macro_overlay` for live overlay buttons while the
    /// editor page is showing. Keeps the stored identity, so it replaces the
    /// saved button's viewport.
    pub fn overlay_edit_preview(&self) -> Option<OverlayButtonConfig> {
        if !matches!(
            self.nav.tab,
            EditorTab::Entity(ProgramEntityKind::OverlayButton)
        ) {
            return None;
        }
        let name = self.nav.selected_entity.as_ref()?;
        let mut btn = OverlayButtonConfig::new(
            name.clone(),
            self.nav.selected_program.clone().unwrap_or_default(),
        );
        btn.enabled = self.drafts.overlay.enabled;
        btn.icon = self.drafts.overlay.icon.clone();
        btn.point = self.drafts.overlay.point.clone();
        btn.x = self.drafts.overlay.x;
        btn.y = self.drafts.overlay.y;
        btn.size = self.drafts.overlay.size;
        btn.visibility_gate = self.drafts.overlay.gate.to_config();
        self.drafts.overlay.apply_style_to_config(&mut btn);
        if btn.is_quick_access_hub() {
            sqyre_persist::repair_quick_access_hub(&mut btn);
            btn.visibility_gate = Default::default();
            btn.corner_radius = sqyre_persist::bounds::OVERLAY_CORNER_RADIUS.clamp(btn.size * 0.5);
        }
        Some(btn)
    }

    /// True on the Overlay tab (drag-to-relocate mode while the page shows).
    pub fn overlay_relocate_mode(&self) -> bool {
        matches!(
            self.nav.tab,
            EditorTab::Entity(ProgramEntityKind::OverlayButton)
        )
    }

    /// Program whose overlay buttons are shown while relocate mode is active.
    ///
    /// `None` when the Overlay tab is closed, or open with no program selected
    /// (then no settings-backed buttons are hosted for drag).
    pub fn overlay_relocate_program(&self) -> Option<&str> {
        if self.overlay_relocate_mode() {
            self.nav.selected_program.as_deref()
        } else {
            None
        }
    }

    /// Apply desktop positions from overlay drag-relocate; clears catalog
    /// point refs. Returns `true` when a button moved (the caller saves the
    /// catalog).
    pub fn apply_overlay_relocations(
        &mut self,
        catalog: &mut ProgramCatalog,
        moves: impl IntoIterator<Item = (String, i32, i32)>,
    ) -> bool {
        let selected = self
            .overlay_relocate_mode()
            .then(|| self.selected_overlay_button_id())
            .flatten();
        let mut moved = false;
        for (id, x, y) in moves {
            let (xf, yf) = (x as f32, y as f32);
            if let Some(btn) = catalog.overlay_button_mut(&id) {
                btn.point.clear();
                btn.x = xf;
                btn.y = yf;
                moved = true;
            }
            if selected.as_deref() == Some(id.as_str()) {
                self.drafts.overlay.point.clear();
                self.drafts.overlay.x = xf;
                self.drafts.overlay.y = yf;
            }
        }
        moved
    }

    fn clear_entity_selection(&mut self) {
        self.nav.selected_entity = None;
        self.prompts.clear_entity_prompts();
    }

    fn switch_tab(&mut self, tab: EditorTab, catalog: CatalogView<'_>, settings: &UserSettings) {
        if self.nav.tab != tab {
            self.nav.tab = tab;
            self.clear_entity_selection();
            self.nav.scroll_entities_to_selection = self.nav.selected_program.is_some();
            if tab == EditorTab::ScreenCap {
                self.reset_item_param_fields();
            }
        }
        self.load_form(catalog, settings);
    }

    /// Switch to `tab`, selecting a program when the tab needs one (the caller
    /// shows [`Page::DataEditor`]).
    pub fn open_tab(&mut self, tab: EditorTab, catalog: &ProgramCatalog, settings: &UserSettings) {
        self.switch_tab(tab, CatalogView::from(catalog), settings);
        self.ensure_program_for_tab(CatalogView::from(catalog), settings);
    }

    /// Prefer the focused application when creating a new model, if known.
    pub fn set_focused_program_hint(&mut self, program: Option<String>) {
        self.nav.focused_program_hint = program.filter(|p| is_editor_listed_program(p));
    }

    /// Select [`Self::focused_program_hint`] when creating under an entity tab.
    pub fn prefer_focused_program_for_new(
        &mut self,
        catalog: CatalogView<'_>,
        settings: &UserSettings,
    ) {
        if matches!(self.nav.tab, EditorTab::Programs) {
            return;
        }
        let Some(name) = self.nav.focused_program_hint.clone() else {
            return;
        };
        if catalog.get(&name).is_none() {
            return;
        }
        if self.nav.selected_program.as_deref() == Some(name.as_str()) {
            return;
        }
        self.select_program(&name, catalog, settings);
    }

    /// Open on `tab`, ensure a program is selected, then create a new entity.
    pub fn open_new(&mut self, tab: EditorTab, env: &mut DataEditorCtx<'_>) {
        self.open_tab(tab, env.library.catalog(), env.settings);
        self.prefer_focused_program_for_new(CatalogView::new(env.library.catalog()), env.settings);
        self.drafts.name.clear();
        self.on_new(env);
    }

    pub fn open_program(&mut self, name: &str, catalog: &ProgramCatalog, settings: &UserSettings) {
        self.switch_tab(EditorTab::Programs, CatalogView::from(catalog), settings);
        self.select_program(name, CatalogView::from(catalog), settings);
    }

    pub fn open_entity(
        &mut self,
        tab: EditorTab,
        program: &str,
        entity: &str,
        catalog: &ProgramCatalog,
        settings: &UserSettings,
    ) {
        self.switch_tab(tab, CatalogView::from(catalog), settings);
        self.select_entity(program, entity, CatalogView::from(catalog), settings);
    }

    /// Shell left middle: the program list.
    pub fn paint_programs(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &ProgramCatalog,
        icons: &mut IconCache,
        settings: &UserSettings,
    ) {
        self.draw_programs(ui, CatalogView::new(catalog), icons, settings);
    }

    /// Shell left bottom bar: the editor tabs, grouped by section.
    pub fn paint_tabs(
        &mut self,
        ui: &mut egui::Ui,
        catalog: &ProgramCatalog,
        settings: &UserSettings,
    ) {
        self.draw_tabs(ui, CatalogView::new(catalog), settings);
    }

    /// Toolbar middle: screen-click status while a record is armed (the
    /// shell paints [`Self::status_banner`] after it).
    pub fn paint_toolbar(ui: &mut egui::Ui, screen_click: Option<&str>) {
        if let Some(msg) = screen_click {
            ui.colored_label(crate::theme::tokens().accent, msg);
            ui.ctx().request_repaint();
        }
    }

    /// Shell right: the selected program's entities + list chrome for the
    /// active tab (empty on Programs: its list is the left panel).
    pub fn paint_entities(
        &mut self,
        ui: &mut egui::Ui,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        self.ui_list_chrome(ui, env.library.catalog(), env.icons, env.settings);
        let enable = self.draw_entities(
            ui,
            CatalogView::new(env.library.catalog()),
            env.icons,
            previews,
            env.settings,
        );
        if let Some(lists::OverlayEnable { id, enabled }) = enable {
            if self.set_overlay_button_enabled(env.library.catalog_mut(), &id, enabled) {
                if let Err(e) = self.persist_library(env.db, env.library) {
                    self.status_banner.set_err(e.to_string());
                }
            }
        }
    }

    /// Shell middle: form / preview + save chrome. Esc leaves the page.
    pub fn paint_form(
        &mut self,
        ui: &mut egui::Ui,
        env: &mut DataEditorCtx<'_>,
        selected_macro: usize,
        previews: &mut PreviewTooltipCache,
    ) -> crate::layout::PageExit {
        self.ensure_program_for_tab(CatalogView::new(env.library.catalog()), env.settings);
        self.ui_form_pane(ui, env, selected_macro, previews);
        self.consume_delete_selection(ui);
        // Esc clears a shown query first (entities, then programs), then
        // leaves the page. Programs shows no entity search.
        let entity_search_shown = self.nav.tab != EditorTab::Programs;
        let leave = if entity_search_shown && !self.nav.search.is_empty() {
            crate::widgets::escape_clears(ui, &mut self.nav.search)
        } else {
            crate::widgets::escape_clears(ui, &mut self.nav.program_search)
        };
        if leave {
            crate::layout::PageExit::Back
        } else {
            crate::layout::PageExit::Stay
        }
    }

    /// Another page is showing: drop the open confirm, variant / icon prompts
    /// and the form's picker. Capture polls keep running ([`Self::show_modals`]).
    pub fn close_page_popups(&mut self) {
        self.prompts.confirm.close();
        self.prompts.clear_entity_prompts();
        self.prompts.window_picker = crate::pickers::ActivePicker::None;
    }

    /// Floating confirms / pickers / capture polls (shell hosts the body).
    /// Runs on every page: quick-access Screen Cap records without the page.
    pub fn show_modals(&mut self, env: &mut DataEditorCtx<'_>, previews: &mut PreviewTooltipCache) {
        if self
            .nav
            .selected_program
            .as_deref()
            .is_some_and(|n| !is_editor_listed_program(n))
        {
            self.nav.selected_program = None;
            self.clear_entity_selection();
        }
        self.poll_screen_click(env, previews);
        let ctx = env.ctx;
        if let Some((name, source)) = self.prompts.draw_variant_name_prompt(ctx) {
            self.add_icon_variant(
                CatalogView::new(env.library.catalog()),
                env.icons,
                env.settings,
                &name,
                &source,
            );
        }
        if matches!(
            self.prompts.confirm.subject(),
            Some(PendingConfirm::Delete { refs: None, .. })
        ) {
            let lines =
                self.delete_ref_lines(env.library.catalog(), env.library.macros(), env.settings);
            if let Some(PendingConfirm::Delete { refs, .. }) = self.prompts.confirm.subject_mut() {
                *refs = Some(lines);
            }
        }
        let subject = ConfirmSubject {
            program: self.nav.selected_program.as_deref(),
            entity: self.nav.selected_entity.as_deref(),
        };
        if let Some(confirmed) = self.prompts.draw_confirm(
            ctx,
            CatalogView::new(env.library.catalog()),
            env.icons,
            subject,
        ) {
            self.apply_confirm(confirmed, env, previews);
        }
        self.draw_overlay_icon_picker(ctx, env.settings);
        self.poll_screen_cap(ctx);
        if self.jobs.screen_cap_new_item {
            self.jobs.screen_cap_new_item = false;
            self.create_item_from_screen_cap(env, previews);
        }
        self.poll_collection_capture(ctx, env.library.catalog_mut(), env.icons);
        self.poll_match_check(ctx, env.library.catalog(), previews);
        self.poll_running_programs(env);
    }

    /// True while a form picker is open (it owns the right panel).
    pub fn picker_open(&self) -> bool {
        self.prompts.window_picker.is_open()
    }

    /// Paint the open form picker into the right panel and apply a Save to
    /// the form drafts.
    pub fn paint_form_picker(
        &mut self,
        ui: &mut egui::Ui,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        if !self.prompts.window_picker.is_open() {
            return;
        }
        let macro_opts: Vec<(String, Vec<String>)> = env
            .library
            .macros()
            .iter()
            .map(|m| (m.name.clone(), m.tags.clone()))
            .collect();
        match crate::pickers::paint_picker_panel(
            ui,
            &mut self.prompts.window_picker,
            &mut CatalogPaint {
                catalog: sqyre_persist::CatalogView::new(env.library.catalog()),
                icons: env.icons,
                previews,
            },
            &macro_opts,
            env.settings.ui.compact_program_headers,
        ) {
            PickerResult::Window {
                process_path,
                window_title,
            } => {
                self.drafts.program.process_path = process_path;
                self.drafts.program.window_title = window_title;
            }
            PickerResult::Point(coord) => {
                if let Ok((x, y)) = env
                    .library
                    .catalog()
                    .resolve_point(&coord, &Macro::new("", 0, vec![]))
                {
                    self.drafts.overlay.x = x as f32;
                    self.drafts.overlay.y = y as f32;
                }
                self.drafts.overlay.point = coord.0;
                if matches!(
                    self.nav.tab,
                    EditorTab::Entity(ProgramEntityKind::OverlayButton)
                ) {
                    if let Some(id) = self.selected_overlay_button_id() {
                        if let Some(btn) = env.library.catalog_mut().overlay_button_mut(&id) {
                            btn.point = self.drafts.overlay.point.clone();
                            btn.x = self.drafts.overlay.x;
                            btn.y = self.drafts.overlay.y;
                            if let Err(e) = self.persist_library(env.db, env.library) {
                                self.status_banner.set_err(e.to_string());
                            }
                        }
                    }
                }
            }
            PickerResult::SearchArea(coord)
                if matches!(
                    self.nav.tab,
                    EditorTab::ScreenCap
                        | EditorTab::MatchCheck
                        | EditorTab::Entity(ProgramEntityKind::OverlayButton)
                ) =>
            {
                if matches!(
                    self.nav.tab,
                    EditorTab::Entity(ProgramEntityKind::OverlayButton)
                ) {
                    self.drafts.overlay.gate.search_area = coord.0;
                } else if matches!(self.nav.tab, EditorTab::MatchCheck) {
                    // Keep the selected item; only retarget the preview bounds.
                    if self
                        .apply_search_area_bounds(CatalogView::new(env.library.catalog()), &coord)
                    {
                        self.match_check.invalidate();
                    }
                } else {
                    self.apply_screen_cap_reference(CatalogView::new(env.library.catalog()), coord);
                }
            }
            PickerResult::Items {
                targets,
                target_tags: _,
            } if matches!(
                self.nav.tab,
                EditorTab::Entity(ProgramEntityKind::OverlayButton)
            ) =>
            {
                self.drafts.overlay.gate.targets = targets;
            }
            _ => {}
        }
    }

    fn poll_screen_click(
        &mut self,
        env: &mut DataEditorCtx<'_>,
        previews: &mut PreviewTooltipCache,
    ) {
        let mut captured = false;
        if let Some((x, y)) = env.screen_click.take_point() {
            let live = helpers::sync_live_monitor_rects(env.library.catalog_mut());
            let (monitor, rx, ry) = sqyre_persist::absolute_point_to_relative(&live, x, y);
            self.drafts.monitor = monitor;
            self.drafts.point.x = rx.to_string();
            self.drafts.point.y = ry.to_string();
            previews.invalidate_entity(self.drafts.name.trim());
            self.status_banner
                .set_ok(format!("Recorded point monitor {monitor} ({rx}, {ry})."));
            captured = true;
        }
        if let Some((px, py, ax, ay, bx, by)) = env.screen_click.take_search_area() {
            let live = helpers::sync_live_monitor_rects(env.library.catalog_mut());
            let (monitor, lx, ty, rx, by) =
                sqyre_persist::absolute_area_to_relative(&live, px, py, ax, ay, bx, by);
            self.drafts.monitor = monitor;
            self.drafts.rect.load_displays(
                lx.to_string(),
                ty.to_string(),
                rx.to_string(),
                by.to_string(),
            );
            previews.invalidate_entity(self.drafts.name.trim());
            self.status_banner.set_ok(format!(
                "Recorded search area monitor {monitor} ({lx},{ty})–({rx},{by})."
            ));
            captured = true;
        }
        if env.screen_click.take_cancelled() {
            self.jobs.save_after_record = false;
            self.status_banner.set_ok("Recording cancelled.");
        }
        if captured && self.jobs.save_after_record {
            self.jobs.save_after_record = false;
            self.on_update(env, previews);
            if !self.status_banner.status_error {
                self.status_banner.set_ok("Recorded and saved.");
            }
        }
    }

    /// Form pane for the shell middle (entity list lives in the right panel).
    fn ui_form_pane(
        &mut self,
        ui: &mut egui::Ui,
        env: &mut DataEditorCtx<'_>,
        selected_macro: usize,
        previews: &mut PreviewTooltipCache,
    ) {
        // Status lives in the shared top toolbar, not the form-pane header.
        if env.screen_click.status_label().is_some() {
            ui.ctx().request_repaint();
        }

        let (tag_submit, body_rect) = crate::layout::page_body(ui, "data_editor_form", |ui| {
            let form_w = (ui.available_width() - 1.0).max(1.0);
            ui.set_max_width(form_w);
            let macros: &[Macro] = env.library.macros();
            self.draw_form(
                ui,
                &mut CatalogPaint {
                    catalog: sqyre_persist::CatalogView::new(env.library.catalog()),
                    icons: env.icons,
                    previews,
                },
                env.screen_click,
                macros,
                macros.get(selected_macro),
                env.settings,
            )
        });

        if !matches!(self.nav.tab, EditorTab::ScreenCap | EditorTab::MatchCheck) {
            crate::layout::float_bottom_right(ui, body_rect, |ui| {
                let dirty = self.is_dirty(CatalogView::new(env.library.catalog()), env.settings);
                let valid = self.form_valid(env.library.macros().get(selected_macro));
                let save_enabled = dirty && valid;
                let owns_enter = self.owns_page_key(ui);
                let save = crate::widgets::save_button(ui, "Save", save_enabled, owns_enter).save;
                if save || (tag_submit && save_enabled) {
                    self.on_update(env, previews);
                }
                // New / delete program live in the left panel.
                if self.nav.tab == EditorTab::Programs {
                    return;
                }
                let new_tip = self
                    .nav
                    .tab
                    .entity_noun()
                    .map(|noun| format!("New {noun}"))
                    .unwrap_or_else(|| "New".to_owned());
                if ui.add(crate::widgets::Button::add(&new_tip)).clicked() {
                    self.on_new(env);
                }
                let delete_tip = self
                    .nav
                    .tab
                    .entity_noun()
                    .map(|noun| format!("Delete {noun}"))
                    .unwrap_or_else(|| "Delete".to_owned());
                if ui
                    .add_enabled(
                        self.selected_delete_label().is_some(),
                        crate::widgets::Button::remove(&delete_tip),
                    )
                    .clicked()
                {
                    self.request_delete_selected();
                }
            });
        }
    }

    /// `{subject} “{name}”` for the delete confirm when the current selection
    /// is deletable on this tab; `None` on Tools tabs or with nothing selected.
    fn selected_delete_label(&self) -> Option<String> {
        let subject = self.nav.tab.entity_noun()?;
        let name = if self.nav.tab == EditorTab::Programs {
            self.nav.selected_program.as_deref().unwrap_or("")
        } else if self
            .nav
            .selected_program
            .as_deref()
            .is_none_or(str::is_empty)
        {
            ""
        } else {
            self.nav.selected_entity.as_deref().unwrap_or("")
        };
        if name.is_empty() {
            return None;
        }
        Some(format!("{subject} “{name}”"))
    }

    /// The change deleting the selected program / entity makes.
    pub(crate) fn selected_delete_change(&self) -> Option<sqyre_domain::EntityChange> {
        use sqyre_domain::{EntityChange, EntityTarget};
        let program = self.nav.selected_program.clone()?;
        if self.nav.tab == EditorTab::Programs {
            return Some(EntityChange::Deleted(EntityTarget::Program(program)));
        }
        let kind = self.nav.tab.entity_kind()?;
        let name = self.nav.selected_entity.clone()?;
        Some(EntityChange::Deleted(EntityTarget::of(kind, program, name)))
    }

    /// What deleting the selection would also clear, one line per reference:
    /// the same edits the delete makes, run on copies.
    fn delete_ref_lines(
        &self,
        catalog: &ProgramCatalog,
        macros: &[Macro],
        settings: &UserSettings,
    ) -> Vec<String> {
        let Some(change) = self.selected_delete_change() else {
            return Vec::new();
        };
        let mut edits = catalog.preview(&change);
        for m in macros {
            edits.extend(m.preview(&change));
        }
        edits.extend(settings.preview(&change));
        edits.iter().map(ToString::to_string).collect()
    }

    /// Ask to delete the selected program / entity (list row right-click → Delete).
    pub(crate) fn request_delete_selected(&mut self) {
        if let Some(label) = self.selected_delete_label() {
            self.prompts
                .confirm
                .open(PendingConfirm::Delete { label, refs: None });
        }
    }

    /// Delete key activates the same remove as the footer button, when this
    /// window is in front and a text field is not using the key.
    fn consume_delete_selection(&mut self, ui: &mut egui::Ui) {
        if !self.owns_delete_key(ui) {
            return;
        }
        let pressed = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Delete));
        if pressed {
            self.request_delete_selected();
        }
    }

    /// The editor is in front with no prompt or popup over it.
    fn owns_page_key(&self, ui: &egui::Ui) -> bool {
        !self.prompts.any_open()
            && !ui.ctx().any_popup_open()
            && crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
    }

    fn owns_delete_key(&self, ui: &egui::Ui) -> bool {
        self.owns_page_key(ui) && !ui.ctx().text_edit_focused()
    }

    /// Enter → Update only when no focused widget in this layer takes the key.
    /// Selected program name; sets the UI error and returns `None` when unset.
    pub(crate) fn selected_program_or_err(&mut self) -> Option<String> {
        let prog = self.nav.selected_program.clone();
        if prog.is_none() {
            self.status_banner.set_err("Select a program first.");
        }
        prog
    }
}
