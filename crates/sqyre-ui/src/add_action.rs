//! Add Action: a list of blank actions grouped by category. Hover a row ~1s
//! for a **view** tip of that type’s defaults. Pencil (or right-click a row)
//! opens **edit** (persisted in user settings). Click or Enter inserts a clone
//! into the tree.

use crate::action_tooltip::{show_action_view_tip, ActionEditSession};
use crate::layout::{ListOrder, ListRow, ListView};
use crate::model::templates_by_category;
use crate::paint_ctx::{CatalogPaint, EditFieldsCtx, TipUiCtx};
use crate::pickers::ActivePicker;
use crate::widgets::ConfirmCancel;
use egui::{self, Key, Modifiers, Vec2};
use sqyre_domain::{action_templates, blank_action, Action, ActionType};
use sqyre_persist::UserSettings;
use sqyre_serialize::{action_from_map, action_to_map};
use sqyre_validate::validate_action_persist;
use std::cell::Cell;
use std::collections::HashMap;
use web_time::{Duration, Instant};

/// How long a tile must be hovered before the defaults **view** tip opens.
const DEFAULTS_HOVER_DELAY: Duration = Duration::from_secs(1);

/// Tip for the hover-preview help glyph. Keep in sync with [`DEFAULTS_HOVER_DELAY`].
const HOVER_DELAY_HINT: &str = "Hover an action ~1s to preview its defaults";

/// Tip / AccessKit name for the Edit-defaults chrome control.
const EDIT_DEFAULTS_TIP: &str =
    "Edit the selected action's default fields (also right-click a row)";

/// State for the blank-action picker. While open it takes over the macro
/// page's right panel (see `app_shell::picker_panel`).
#[derive(Debug, Default)]
pub struct AddActionPicker {
    /// Shown in the right panel; Esc on an empty filter or × closes it.
    open: bool,
    /// Overrides for blank templates keyed by action type.
    defaults: HashMap<ActionType, Action>,
    /// `settings.runtime.action_defaults` snapshot `defaults` was loaded from — a
    /// Settings-side reset drifts it and triggers a reload.
    synced_action_defaults: std::collections::BTreeMap<String, serde_yaml::Mapping>,
    /// View / edit tip for a type’s default prototype.
    tip: Option<DefaultsTip>,
    /// Row currently under the pointer, waiting for [`DEFAULTS_HOVER_DELAY`].
    hover_pending: Option<HoverPending>,
    /// Filter over action labels / types.
    filter: String,
    /// Row the arrow keys moved to (Enter picks it, the pencil edits it).
    selected: Option<ActionType>,
}

#[derive(Debug, Clone)]
struct HoverPending {
    action_type: ActionType,
    anchor: egui::Pos2,
    since: Instant,
}

#[derive(Debug, Clone)]
struct DefaultsEdit {
    action_type: ActionType,
    session: ActionEditSession,
}

#[derive(Debug, Clone)]
enum DefaultsTip {
    View {
        action_type: ActionType,
        action: Box<Action>,
    },
    Edit(Box<DefaultsEdit>),
}

impl DefaultsTip {
    fn is_editing(&self) -> bool {
        matches!(self, Self::Edit { .. })
    }
}

impl AddActionPicker {
    /// True while the defaults edit tip has a picker open.
    pub fn picker_open(&self) -> bool {
        matches!(&self.tip, Some(DefaultsTip::Edit(edit)) if edit.session.picker.is_open())
    }

    /// Paint the defaults tip's open picker into the right panel and apply a
    /// Save onto its draft.
    pub fn paint_picker(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        macros: &[(String, Vec<String>)],
        compact_program_headers: bool,
    ) {
        if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
            edit.session
                .paint_picker(ui, paint, macros, compact_program_headers);
        }
    }

    /// Show the picker with a fresh filter.
    pub fn open(&mut self) {
        self.open = true;
        self.reset();
    }

    /// Hide the picker and any defaults tip it owns.
    pub fn close(&mut self) {
        self.open = false;
        self.tip = None;
        self.hover_pending = None;
        self.reset();
    }

    /// True while the picker takes over the right panel.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Fresh filter and selection (on showing, and after a pick).
    fn reset(&mut self) {
        self.filter.clear();
        self.selected = None;
    }

    /// Reload per-type prototypes when `action_defaults` changed elsewhere
    /// (e.g. a Settings-side reset). Cheap enough to call every frame.
    pub fn sync_from_settings(&mut self, settings: &UserSettings) {
        if self.synced_action_defaults != settings.runtime.action_defaults {
            self.load_from_settings(settings);
        }
    }

    pub fn load_from_settings(&mut self, settings: &UserSettings) {
        self.synced_action_defaults = settings.runtime.action_defaults.clone();
        self.defaults.clear();
        for (ty, map) in &settings.runtime.action_defaults {
            match action_from_map(map) {
                Ok(action) => {
                    self.defaults.insert(action.action_type(), action);
                }
                Err(e) => {
                    // Corrupt/incompatible default in user settings; skip it
                    // rather than fail the whole load.
                    crate::host::log::warn(format_args!(
                        "dropping invalid action default for {ty:?}: {e}"
                    ));
                }
            }
        }
    }

    pub fn store_into_settings(&self, settings: &mut UserSettings) {
        settings.runtime.action_defaults.clear();
        for (ty, action) in &self.defaults {
            if let Ok(map) = action_to_map(action) {
                settings
                    .runtime
                    .action_defaults
                    .insert(ty.key().to_string(), map);
            }
        }
    }

    /// Fresh action for insert: cloned default (new UID) or built-in blank.
    pub fn create_action(&self, action_type: ActionType) -> Action {
        if let Some(proto) = self.defaults.get(&action_type) {
            let mut a = proto.clone();
            a.reassign_uids();
            return a;
        }
        blank_action(action_type)
    }

    fn prototype_for(&self, action_type: ActionType) -> Action {
        if let Some(proto) = self.defaults.get(&action_type) {
            return proto.clone();
        }
        blank_action(action_type)
    }

    fn open_view(&mut self, action_type: ActionType) {
        let action = self.prototype_for(action_type);
        self.tip = Some(DefaultsTip::View {
            action_type,
            action: Box::new(action),
        });
        self.hover_pending = None;
    }

    fn open_edit(&mut self, action_type: ActionType, anchor: egui::Pos2) {
        let draft = self.prototype_for(action_type);
        self.tip = Some(DefaultsTip::Edit(Box::new(DefaultsEdit {
            action_type,
            session: ActionEditSession::new(draft, anchor),
        })));
        self.hover_pending = None;
    }

    /// Apply a chord onto an open defaults draft. Returns true when applied.
    pub fn apply_recorded_chord(
        &mut self,
        recorded: Vec<String>,
        target: crate::record::target::ChordRecordTarget,
    ) -> bool {
        let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
            return false;
        };
        edit.session.apply_recorded_chord(recorded, target)
    }

    /// Apply a hex color from the Find Pixel screen dropper onto a defaults draft.
    pub fn apply_recorded_color(&mut self, recorded: String) {
        let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
            return;
        };
        edit.session.apply_recorded_color(recorded);
    }

    /// Surface a dropper/sample failure on the open defaults dialog (no-op otherwise).
    pub fn note_recorded_color_error(&mut self, msg: String) {
        if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
            edit.session.error = Some(msg);
        }
    }

    /// Paint the picker into the shell right panel. Returns a freshly constructed
    /// blank [`Action`] when the user picks a row (caller inserts it into the tree).
    /// Defaults view/edit tips still float over the panel.
    pub fn paint(
        &mut self,
        ui: &mut egui::Ui,
        tip: &mut TipUiCtx<'_>,
        macros: &[(String, Vec<String>)],
        mut on_defaults_saved: impl FnMut(&AddActionPicker),
    ) -> Option<Action> {
        let ctx = ui.ctx().clone();
        let mut picked: Option<Action> = None;
        let mut hover_type: Option<(ActionType, egui::Pos2)> = None;
        let mut edit_request: Option<(ActionType, egui::Pos2)> = None;
        let mut dismiss = false;
        let mut close = false;
        let editing = self.tip.as_ref().is_some_and(|t| t.is_editing());

        let focus_id = egui::Id::new("Add Action");
        if !editing {
            // Esc clears a typed filter first, then dismisses.
            dismiss = crate::widgets::escape_clears(ui, &mut self.filter);
        }

        if !dismiss {
            let is_dark = ui.visuals().dark_mode;
            let templates = action_templates();
            let ordered = templates_by_category(&templates);
            // Row badges show each type's saved defaults (custom icons).
            let samples: HashMap<ActionType, Action> = ordered
                .iter()
                .map(|t| (t.action_type, self.prototype_for(t.action_type)))
                .collect();
            let selected = self.selected;
            let mut beside = |ui: &mut egui::Ui| {
                if ui
                    .add(crate::widgets::Button::icon(
                        egui_phosphor::regular::X,
                        "Close",
                    ))
                    .clicked()
                {
                    close = true;
                }
                ui.add(crate::widgets::Button::icon(
                    egui_phosphor::regular::QUESTION,
                    HOVER_DELAY_HINT,
                ));
                if ui
                    .add_enabled(
                        selected.is_some() && !editing,
                        crate::widgets::Button::icon(
                            egui_phosphor::regular::PENCIL_SIMPLE,
                            EDIT_DEFAULTS_TIP,
                        ),
                    )
                    .clicked()
                {
                    if let Some(ty) = selected {
                        edit_request = Some((ty, ui.max_rect().right_top()));
                    }
                }
            };
            let opts = crate::layout::SearchListOpts {
                search: Some(crate::widgets::SearchFieldOpts {
                    hint: "Search actions…",
                    focus_id: Some(focus_id),
                    ..Default::default()
                }),
                beside: Some(&mut beside),
                footer_reserve: 0.0,
                id_salt: Some("add_action_list"),
            };
            let rows: Vec<ListRow<ActionType>> = ordered
                .iter()
                .map(|t| {
                    ListRow::new(t.action_type, t.label)
                        .group(t.action_type.color_category())
                        .keywords([t.action_type.key()])
                        .hover(format!("Add {}", t.label))
                })
                .collect();
            let hovered: Cell<Option<(ActionType, egui::Pos2)>> = Cell::new(None);
            let mut out = None;
            let changed = crate::layout::search_list(ui, &mut self.filter, opts, |ui, q| {
                out = Some(
                    ListView::<ActionType, ActionType>::new(focus_id.with("list"), "actions")
                        .order(ListOrder::Given)
                        .query(q)
                        .selected(selected)
                        // The defaults editor owns the keys while open.
                        .keys(!editing)
                        .row_leading(|ui, ty, side| {
                            if let Some(sample) = samples.get(ty) {
                                paint_action_lead(ui, sample, is_dark, side);
                            }
                        })
                        .row_hover(|_, resp, ty| {
                            if resp.hovered() {
                                hovered.set(Some((*ty, resp.rect.right_top())));
                            }
                        })
                        .row_menu(|ui, ty| {
                            crate::widgets::menu_item(ui, "Edit defaults…", true).then_some(*ty)
                        })
                        .show(ui, &rows),
                );
            });
            if changed {
                self.selected = None;
            }
            hover_type = hovered.get();
            if let Some(out) = out {
                if let Some(ty) = out.action {
                    let anchor = ui.ctx().pointer_interact_pos().unwrap_or_default();
                    edit_request = Some((ty, anchor));
                } else if let Some(ty) = out.clicked.or(out.activated) {
                    picked = Some(self.create_action(ty));
                } else if let Some(ty) = out.selected {
                    self.selected = Some(ty);
                }
            }
        }

        if let Some((ty, anchor)) = edit_request {
            self.open_edit(ty, anchor);
        } else if editing {
            self.hover_pending = None;
        } else if let Some((ty, anchor)) = hover_type {
            let viewing_same = matches!(
                &self.tip,
                Some(DefaultsTip::View { action_type, .. }) if *action_type == ty
            );
            if viewing_same {
                self.hover_pending = None;
            } else {
                let restart = match &self.hover_pending {
                    Some(p) => p.action_type != ty,
                    None => true,
                };
                if restart {
                    self.hover_pending = Some(HoverPending {
                        action_type: ty,
                        anchor,
                        since: Instant::now(),
                    });
                } else if let Some(p) = &mut self.hover_pending {
                    p.anchor = anchor;
                }
            }
        } else {
            self.hover_pending = None;
            if matches!(&self.tip, Some(DefaultsTip::View { .. })) {
                self.tip = None;
            }
        }

        if !editing {
            if let Some(pending) = &self.hover_pending {
                let elapsed = pending.since.elapsed();
                if elapsed >= DEFAULTS_HOVER_DELAY {
                    self.open_view(pending.action_type);
                } else {
                    ctx.request_repaint_after(DEFAULTS_HOVER_DELAY.saturating_sub(elapsed));
                }
            }
        }

        tip.theme.is_dark = ctx.global_style().visuals.dark_mode;
        let defaults_saved = match &self.tip {
            Some(DefaultsTip::View { .. }) => {
                self.show_defaults_view(&ctx, tip);
                false
            }
            Some(DefaultsTip::Edit { .. }) => self.show_defaults_edit(&ctx, tip, macros),
            None => false,
        };
        if defaults_saved {
            on_defaults_saved(self);
        }

        if dismiss || close {
            self.close();
        } else if picked.is_some() {
            // The picker stays shown after a pick: type the next filter at once.
            crate::widgets::refocus_search(&ctx, egui::Id::new("Add Action"));
            self.tip = None;
            self.hover_pending = None;
            self.reset();
        }
        picked
    }

    fn show_defaults_view(&self, ctx: &egui::Context, tip: &mut TipUiCtx<'_>) {
        let Some(DefaultsTip::View {
            action_type,
            action,
        }) = &self.tip
        else {
            return;
        };
        show_action_view_tip(
            ctx,
            egui::Id::new(("action_default_view", action_type.key())),
            action,
            &mut tip.paint,
            tip.theme,
            None,
            egui::Vec2::ZERO,
        );
    }

    /// Returns true when defaults were saved this frame.
    fn show_defaults_edit(
        &mut self,
        ctx: &egui::Context,
        tip: &mut TipUiCtx<'_>,
        macros: &[(String, Vec<String>)],
    ) -> bool {
        if !matches!(&self.tip, Some(DefaultsTip::Edit { .. })) {
            return false;
        }

        // Escape: close nested pickers first, then the edit tip.
        // Skip while key / chord / screen recording.
        let owns_escape = match &self.tip {
            Some(DefaultsTip::Edit(edit)) => {
                !matches!(edit.session.picker, ActivePicker::None)
                    || crate::layout::focus_nav::is_top_layer(
                        ctx,
                        egui::LayerId::new(egui::Order::Middle, default_edit_id(edit.action_type)),
                    )
            }
            _ => false,
        };
        if owns_escape
            && !tip.bridges.chord_record.is_open()
            && !tip.bridges.screen_click.is_armed()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
                if edit.session.picker.is_open() {
                    edit.session.escape_picker();
                    return false;
                }
            }
            self.tip = None;
            return false;
        }

        let (action_type, anchor) = match &self.tip {
            Some(DefaultsTip::Edit(edit)) => (edit.action_type, edit.session.anchor),
            _ => return false,
        };
        let label = action_type.label();
        let pastel = crate::theme::action_color(ctx, action_type, tip.theme.is_dark);

        let mut save = false;
        let mut cancel = false;
        let mut open = true;

        let edit_id = default_edit_id(action_type);
        crate::layout::show_floater(
            ctx,
            crate::layout::FloaterOpts::panel(
                format!("Default: {label}"),
                edit_id,
                &mut open,
                crate::layout::FLOATER_MIN_COMPACT,
                [340.0, 360.0],
            )
            .collapsible(false)
            .default_pos(anchor + Vec2::new(8.0, 0.0)),
            |ui| {
                let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
                    return;
                };
                let save_enabled = edit.session.draft.is_dirty();
                match edit.session.paint_header(
                    ui,
                    label,
                    pastel,
                    Some("New actions of this type start with these values"),
                    save_enabled,
                    false,
                ) {
                    ConfirmCancel::Cancel => cancel = true,
                    ConfirmCancel::Confirm => save = true,
                    ConfirmCancel::None => {}
                }
                let list_h = crate::layout::popup_scroll_max_height(ui, 0.0);
                let list_w = crate::layout::visible_width(ui);
                crate::layout::show_dialog_scroll_mod(
                    ui,
                    list_w,
                    list_h,
                    |s| s,
                    |ui| {
                        ui.set_max_width(list_w);
                        let mut fields = EditFieldsCtx::from_tip(tip, None, macros);
                        edit.session.paint_fields(ui, &mut fields);
                    },
                );
            },
        );

        if !open || cancel {
            self.tip = None;
            return false;
        }

        if save {
            let (ty, draft) = match &self.tip {
                Some(DefaultsTip::Edit(edit)) => {
                    (edit.action_type, edit.session.draft.value.clone())
                }
                _ => return false,
            };
            if let Err(e) = validate_action_persist(&draft, None) {
                if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
                    edit.session.error = Some(e.to_string());
                }
                return false;
            }
            self.defaults.insert(ty, draft);
            self.tip = None;
            return true;
        }
        false
    }
}

fn default_edit_id(action_type: ActionType) -> egui::Id {
    egui::Id::new(("action_default_edit", action_type.key()))
}

/// Leading badge for a row of height `row_h`: the action's icon on its
/// category color, inset like a row image.
fn paint_action_lead(ui: &mut egui::Ui, sample: &Action, is_dark: bool, row_h: f32) {
    let side = (row_h - 4.0).max(1.0);
    let fill = crate::theme::action_color(ui.ctx(), sample.action_type(), is_dark);
    let fg = crate::theme::contrast_fg(fill);
    let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(side), egui::Sense::hover());
    ui.painter().rect_filled(
        rect,
        egui::CornerRadius::same(crate::theme::RADIUS_SM),
        fill,
    );
    let icon_rect = rect.shrink(side * 0.15);
    match crate::icons::action::VectorIcon::for_action(sample) {
        Some(icon) => icon.paint(ui.painter(), icon_rect, fg),
        None => {
            let font = egui::TextStyle::Small.resolve(ui.style());
            crate::theme::paint_text_centered(
                ui,
                icon_rect,
                crate::icons::action::action_icon_glyph(sample),
                crate::icons::action::action_glyph_font(icon_rect.height(), font.family),
                fg,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::action_templates;

    #[test]
    fn hover_delay_hint_documents_delay_and_edit() {
        assert_eq!(
            DEFAULTS_HOVER_DELAY.as_secs(),
            1,
            "update HOVER_DELAY_HINT if DEFAULTS_HOVER_DELAY changes"
        );
        let hint = HOVER_DELAY_HINT.to_ascii_lowercase();
        assert!(hint.contains("~1s"), "hint must name the hover delay");
        assert!(
            hint.contains("preview"),
            "hint must mention defaults preview"
        );
        let edit = EDIT_DEFAULTS_TIP.to_ascii_lowercase();
        assert!(edit.contains("edit"), "edit tip must name the action");
        assert!(
            edit.contains("right-click"),
            "edit tip must mention right-click secondary path"
        );
    }

    #[test]
    fn every_template_has_a_description_or_label() {
        for t in action_templates() {
            assert!(!t.label.is_empty());
            let a = t.create();
            assert_eq!(a.action_type(), t.action_type);
        }
    }

    #[test]
    fn create_action_uses_override_defaults() {
        let mut picker = AddActionPicker::default();
        let mut wait = sqyre_domain::blank_action(sqyre_domain::ActionType::Wait);
        if let sqyre_domain::ActionKind::Wait { time, .. } = &mut wait.kind {
            *time = sqyre_domain::ScalarValue::Int(777);
        }
        picker.defaults.insert(sqyre_domain::ActionType::Wait, wait);
        let created = picker.create_action(sqyre_domain::ActionType::Wait);
        match created.kind {
            sqyre_domain::ActionKind::Wait { time, .. } => {
                assert_eq!(time, sqyre_domain::ScalarValue::Int(777));
            }
            other => panic!("unexpected {other:?}"),
        }
        // Fresh UID each create.
        let again = picker.create_action(sqyre_domain::ActionType::Wait);
        assert_ne!(created.id, again.id);
    }

    fn show_picker(ui: &mut egui::Ui, picker: &mut AddActionPicker) {
        let catalog = sqyre_persist::ProgramCatalog::default();
        let mut icons = crate::icons::cache::IconCache::new();
        let mut previews = crate::preview_tooltip::PreviewTooltipCache::without_capture();
        let mut chord_record = crate::record::chord::ChordRecordUi::default();
        let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        let screen_click = sqyre_hotkeys::ScreenClickBridge::new();
        let known_vars = sqyre_domain::KnownVariableNames::default();
        let mut tip = crate::paint_ctx::TipUiCtx {
            paint: crate::paint_ctx::CatalogPaint {
                catalog: sqyre_persist::CatalogView::from(&catalog),
                icons: &mut icons,
                previews: &mut previews,
            },
            theme: crate::vars::VarTheme {
                known_vars: &known_vars,
                is_dark: true,
            },
            bridges: crate::paint_ctx::RecordBridges {
                chord_record: &mut chord_record,
                macro_hotkeys: &macro_hotkeys,
                screen_click: &screen_click,
            },
        };
        let _ = picker.paint(ui, &mut tip, &[], |_| {});
    }

    fn search_input<'a>(
        harness: &'a egui_kittest::Harness<'_, AddActionPicker>,
    ) -> egui_kittest::Node<'a> {
        use egui_kittest::kittest::Queryable;
        harness.get_by_role(egui::accesskit::Role::TextInput)
    }

    /// Typing is the point of the picker: the filter field takes focus on every open.
    #[test]
    fn search_focuses_when_picker_opens_and_reopens() {
        use egui_kittest::kittest::Queryable;

        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(1100.0, 700.0),
            |ui, picker: &mut AddActionPicker| show_picker(ui, picker),
            {
                let mut picker = AddActionPicker::default();
                picker.open();
                picker
            },
        );
        harness.run();
        assert!(
            search_input(&harness).is_focused(),
            "search focuses when Add Action opens"
        );

        // Re-requesting focus every frame interrupts IME (Android keyboard flicker).
        for _ in 0..3 {
            harness.step();
            let ime = harness.output().platform_output.ime.as_ref();
            assert!(ime.is_some(), "search field should own the IME");
            assert!(
                !ime.is_some_and(|i| i.should_interrupt_composition),
                "focus re-requested while the picker stays open"
            );
        }

        search_input(&harness).type_text("loo");
        harness.run();
        harness.get_by_label("Loop").click();
        harness.run();
        assert!(
            harness.state().filter.is_empty(),
            "picking a row resets the filter"
        );
        assert!(
            search_input(&harness).is_focused(),
            "search focuses again after a pick"
        );
    }

    /// Esc clears a typed filter first, then closes the picker; × closes it too.
    #[test]
    fn escape_on_an_empty_filter_and_close_button_close_the_picker() {
        use egui_kittest::kittest::Queryable;

        let open_picker = || {
            let mut picker = AddActionPicker::default();
            picker.open();
            picker
        };
        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(1100.0, 700.0),
            |ui, picker: &mut AddActionPicker| show_picker(ui, picker),
            open_picker(),
        );
        harness.run();
        search_input(&harness).type_text("wa");
        harness.run();
        crate::widgets::test_util::press_key(&mut harness, egui::Key::Escape);
        harness.run();
        assert!(harness.state().is_open(), "first Esc clears the filter");
        assert!(harness.state().filter.is_empty());
        crate::widgets::test_util::press_key(&mut harness, egui::Key::Escape);
        harness.run();
        assert!(!harness.state().is_open(), "Esc on an empty filter closes");

        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(1100.0, 700.0),
            |ui, picker: &mut AddActionPicker| show_picker(ui, picker),
            open_picker(),
        );
        harness.run();
        harness.get_by_label("Close").click();
        harness.run();
        assert!(!harness.state().is_open(), "× closes the picker");
    }

    /// Actions are rows of one list, grouped by category in picker order.
    #[test]
    fn actions_are_list_rows_grouped_by_category() {
        use egui_kittest::kittest::Queryable;

        let mut harness = crate::widgets::test_util::harness_ui(
            egui::vec2(600.0, 2000.0),
            |ui, picker: &mut AddActionPicker| show_picker(ui, picker),
            {
                let mut picker = AddActionPicker::default();
                picker.open();
                picker
            },
        );
        harness.run();
        // "Wait" names both a category and an action; check the others.
        let templates = action_templates();
        let headers: Vec<(&str, f32)> = crate::model::ACTION_PICKER_CATEGORIES
            .iter()
            .filter(|c| !templates.iter().any(|t| t.label == **c))
            .map(|c| (*c, harness.get_by_label(c).rect().top()))
            .collect();
        assert!(
            headers.windows(2).all(|w| w[0].1 < w[1].1),
            "category groups follow picker order: {headers:?}"
        );
        for t in &templates {
            let Some(at) = headers
                .iter()
                .position(|(c, _)| *c == t.action_type.color_category())
            else {
                continue;
            };
            let y = harness.get_by_label(t.label).rect().top();
            assert!(y > headers[at].1, "{} above its group", t.label);
            if let Some((_, next)) = headers.get(at + 1) {
                assert!(y < *next, "{} below the next group", t.label);
            }
        }
    }
}
