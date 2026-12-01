//! Add Action picker dialog.
//!
//! Hover a tile ~1s for a **view** tip of that type’s defaults. Pencil (or
//! right-click a tile) opens **edit** (persisted in user settings). Left-click
//! inserts a clone into the tree.

use crate::action_tooltip::{
    apply_picker_result, paint_action_edit_header, paint_edit_fields, show_action_view_tip,
};
use crate::paint_ctx::{CatalogPaint, EditFieldsCtx, RecordBridges, TipUiCtx};
use crate::pickers::{self, ActivePicker};
use crate::widgets::SaveCancel;
use eframe::egui::{
    self, Color32, CornerRadius, Key, Modifiers, Sense, Vec2, WidgetInfo, WidgetType,
};
use sqyre_domain::{
    action_templates, action_type_label, blank_action, Action, ActionId, ActionTemplate,
};
use sqyre_persist::UserSettings;
use sqyre_serialize::{action_from_map, action_to_map};
use sqyre_ui_model::{
    action_icon_glyph, action_pastel_color, ordered_action_templates, ActionPickerSort,
};
use sqyre_validate::validate_action_persist;
use std::collections::HashMap;
use web_time::{Duration, Instant};

/// How long a tile must be hovered before the defaults **view** tip opens.
const DEFAULTS_HOVER_DELAY: Duration = Duration::from_secs(1);

/// Tip for the hover-preview help glyph. Keep in sync with [`DEFAULTS_HOVER_DELAY`].
const HOVER_DELAY_HINT: &str = "Hover a tile ~1s to preview its defaults";

/// Tip / AccessKit name for the Edit-defaults chrome control.
const EDIT_DEFAULTS_TIP: &str =
    "Edit the selected action's default fields (also right-click a tile)";

/// Modal state for the blank-action picker grid.
#[derive(Debug, Default)]
pub struct AddActionPicker {
    pub open: bool,
    /// Overrides for blank templates keyed by action type.
    defaults: HashMap<String, Action>,
    /// `settings.runtime.action_defaults` snapshot `defaults` was loaded from — a
    /// Settings-side reset drifts it and triggers a reload.
    synced_action_defaults: std::collections::BTreeMap<String, serde_yaml::Mapping>,
    /// View / edit tip for a type’s default prototype.
    tip: Option<DefaultsTip>,
    /// Tile currently under the pointer, waiting for [`DEFAULTS_HOVER_DELAY`].
    hover_pending: Option<HoverPending>,
    /// Filter over action labels / types.
    filter: String,
    /// Focus the filter field the next time [`Self::show`] paints it.
    focus_search: bool,
    /// Index into the filtered flat tile list for ↑↓ / Enter.
    selected: usize,
    /// Grid tile order (kept across opens).
    sort: ActionPickerSort,
}

#[derive(Debug, Clone)]
struct HoverPending {
    action_type: String,
    anchor: egui::Pos2,
    since: Instant,
}

#[derive(Debug, Clone)]
struct DefaultsEdit {
    action_type: String,
    draft: Action,
    baseline: Action,
    error: Option<String>,
    anchor: egui::Pos2,
    picker: ActivePicker,
}

impl DefaultsEdit {
    fn save_enabled(&self) -> bool {
        self.draft != self.baseline
    }
}

#[derive(Debug, Clone)]
enum DefaultsTip {
    View {
        action_type: String,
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
    pub fn open(&mut self) {
        self.open = true;
        self.filter.clear();
        self.selected = 0;
        // Re-arm search focus for this open (consumed once in `show`).
        self.focus_search = true;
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
                    self.defaults.insert(ty.clone(), action);
                }
                Err(e) => {
                    // Corrupt/incompatible default in user settings; skip it
                    // rather than fail the whole load.
                    crate::log::warn(format_args!(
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
                settings.runtime.action_defaults.insert(ty.clone(), map);
            }
        }
    }

    /// Fresh action for insert: cloned default (new UID) or built-in blank.
    pub fn create_action(&self, action_type: &str) -> Option<Action> {
        if let Some(proto) = self.defaults.get(action_type) {
            let mut a = proto.clone();
            reassign_uids(&mut a);
            return Some(a);
        }
        blank_action(action_type)
    }

    fn prototype_for(&self, action_type: &str) -> Option<Action> {
        if let Some(proto) = self.defaults.get(action_type) {
            return Some(proto.clone());
        }
        blank_action(action_type)
    }

    fn open_view(&mut self, action_type: String) {
        let Some(action) = self.prototype_for(&action_type) else {
            return;
        };
        self.tip = Some(DefaultsTip::View {
            action_type,
            action: Box::new(action),
        });
        self.hover_pending = None;
    }

    fn open_edit(&mut self, action_type: String, anchor: egui::Pos2) {
        let Some(draft) = self.prototype_for(&action_type) else {
            return;
        };
        self.tip = Some(DefaultsTip::Edit(Box::new(DefaultsEdit {
            action_type,
            baseline: draft.clone(),
            draft,
            error: None,
            anchor,
            picker: ActivePicker::None,
        })));
        self.hover_pending = None;
    }

    /// Apply a key captured by [`KeyRecordUi`] onto a Key-action defaults draft.
    pub fn apply_recorded_key(&mut self, recorded: String) {
        let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
            return;
        };
        crate::recorded_action::apply_recorded_key(&mut edit.draft.kind, recorded);
    }

    /// Apply a chord onto an open defaults draft. Returns true when applied.
    pub fn apply_recorded_chord(
        &mut self,
        recorded: Vec<String>,
        target: crate::recorded_action::ChordRecordTarget,
    ) -> bool {
        let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
            return false;
        };
        crate::recorded_action::apply_recorded_chord(&mut edit.draft.kind, recorded, target)
    }

    /// Apply a hex color from the Find Pixel screen dropper onto a defaults draft.
    #[cfg(feature = "native-runtime")]
    pub fn apply_recorded_color(&mut self, recorded: String) {
        let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() else {
            return;
        };
        crate::recorded_action::apply_recorded_color(&mut edit.draft.kind, recorded);
    }

    /// Surface a dropper/sample failure on the open defaults dialog (no-op otherwise).
    #[cfg(feature = "native-runtime")]
    pub fn note_recorded_color_error(&mut self, msg: String) {
        if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
            edit.error = Some(msg);
        }
    }

    /// Draw the picker when open. Returns a freshly constructed blank [`Action`] when
    /// the user picks a tile (caller inserts it into the tree).
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        tip: &mut TipUiCtx<'_>,
        macros: &[(String, Vec<String>)],
        mut on_defaults_saved: impl FnMut(&AddActionPicker),
    ) -> Option<Action> {
        if !self.open {
            return None;
        }

        let mut open = self.open;
        let mut picked: Option<Action> = None;
        let mut hover_type: Option<(String, egui::Pos2)> = None;
        let mut edit_request: Option<(String, egui::Pos2)> = None;
        let mut dismiss = false;
        let editing = self.tip.as_ref().is_some_and(|t| t.is_editing());

        crate::widgets::fit_dialog_popup(
            egui::Window::new("Add Action")
                .open(&mut open)
                .collapsible(false)
                .resizable(true)
                .default_size([900.0, 420.0])
                .min_size(crate::widgets::FLOATER_MIN_PICKER),
            ctx,
            egui::Id::new("Add Action"),
            tip.pending_scale,
        )
        .show(ctx, |ui| {
            crate::widgets::fill_resize_body(ui, |ui| {
                let focus_id = egui::Id::new("Add Action");
                let nav = if !editing {
                    pickers::poll_list_nav(ui)
                } else {
                    pickers::ListNavAction::None
                };
                if nav == pickers::ListNavAction::Cancel {
                    dismiss = true;
                    return;
                }

                let is_dark = ui.visuals().dark_mode;
                let templates = action_templates();
                let q = self.filter.trim().to_ascii_lowercase();
                let filtered: Vec<&ActionTemplate> = templates
                    .iter()
                    .filter(|t| {
                        if q.is_empty() {
                            return true;
                        }
                        let label = action_type_label(t.action_type).to_ascii_lowercase();
                        pickers::fuzzy_match_fold(&q, t.action_type)
                            || pickers::fuzzy_match_fold(&q, &label)
                    })
                    .collect();
                let ordered = ordered_action_templates(&filtered, self.sort);
                if pickers::apply_list_nav(&mut self.selected, ordered.len(), nav) {
                    if let Some(t) = ordered.get(self.selected) {
                        picked = self.create_action(t.action_type);
                    }
                }

                let search_out = crate::widgets::search_field(
                    ui,
                    &mut self.filter,
                    crate::widgets::SearchFieldOpts {
                        hint: "Search actions…",
                        focus_id: Some(focus_id),
                        clearable: false,
                        stable_id: None,
                        trailing: None,
                    },
                );
                // One shot per open. Requesting again every frame interrupts IME.
                if self.focus_search {
                    search_out.response.request_focus();
                    self.focus_search = false;
                }
                if search_out.changed {
                    self.selected = 0;
                }
                ui.horizontal_wrapped(|ui| {
                    crate::widgets::icon_button(
                        ui,
                        egui_phosphor::regular::QUESTION,
                        HOVER_DELAY_HINT,
                    );
                    let edit_enabled = !ordered.is_empty() && !editing;
                    if ui
                        .add_enabled(
                            edit_enabled,
                            crate::widgets::IconButton::new(
                                egui_phosphor::regular::PENCIL_SIMPLE,
                                EDIT_DEFAULTS_TIP,
                                None,
                            ),
                        )
                        .clicked()
                    {
                        if let Some(t) = ordered.get(self.selected) {
                            // Anchor near the dialog center-right; exact tile rect is unknown here.
                            let anchor = ui.max_rect().right_top();
                            edit_request = Some((t.action_type.to_string(), anchor));
                        }
                    }
                    crate::widgets::combo_enum(
                        ui,
                        egui_phosphor::regular::SORT_ASCENDING,
                        "Sort",
                        "Order of tiles in this picker.",
                        &mut self.sort,
                        ActionPickerSort::ALL,
                        ActionPickerSort::label,
                    );
                });
                crate::widgets::section_separator(ui);

                let list_h = pickers::popup_scroll_max_height(ui, 0.0);
                let list_w = crate::widgets::visible_width(ui);
                crate::widgets::show_dialog_scroll(ui, list_w, list_h, |ui| {
                    // Bound to the viewport so rows wrap instead of clipping off-screen.
                    ui.set_max_width(list_w);
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                    if ordered.is_empty() {
                        crate::widgets::list_vacancy(ui, &q, 0, "actions");
                        return;
                    }
                    // Uniform tile width: wrapped rows land as an aligned grid
                    // instead of ragged content-sized chips.
                    let font = egui::TextStyle::Small.resolve(ui.style());
                    let icon_side = crate::widgets::action_icon_side(font.size);
                    let lead = icon_side + font.size * 0.5;
                    let tile_w = ordered
                        .iter()
                        .map(|t| {
                            ui.painter()
                                .layout_no_wrap(t.label.to_string(), font.clone(), Color32::WHITE)
                                .size()
                                .x
                        })
                        .fold(0.0f32, f32::max)
                        + lead
                        + PICKER_TILE_PAD_X * 2.0;
                    ui.horizontal_wrapped(|ui| {
                        for (flat_i, tmpl) in ordered.iter().enumerate() {
                            let selected = flat_i == self.selected;
                            let sample = self
                                .prototype_for(tmpl.action_type)
                                .unwrap_or_else(|| tmpl.create());
                            let resp = picker_tile(ui, tmpl, &sample, is_dark, tile_w);
                            if selected {
                                paint_tile_selection(ui.painter(), resp.rect);
                            }
                            if resp.secondary_clicked() {
                                edit_request =
                                    Some((tmpl.action_type.to_string(), resp.rect.right_top()));
                            } else if resp.clicked() {
                                picked = self.create_action(tmpl.action_type);
                            } else if resp.hovered() {
                                hover_type =
                                    Some((tmpl.action_type.to_string(), resp.rect.right_top()));
                            }
                        }
                    });
                });
            });
        });

        if !open || dismiss {
            open = false;
        }
        if let Some((ty, anchor)) = edit_request {
            self.open_edit(ty, anchor);
        } else if editing {
            // Keep edit tip open; ignore hover-driven view changes.
            self.hover_pending = None;
        } else if let Some((ty, anchor)) = hover_type {
            let viewing_same = matches!(
                &self.tip,
                Some(DefaultsTip::View { action_type, .. }) if action_type == &ty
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
            // Left the tile: dismiss view tip (edit stays until Cancel).
            self.hover_pending = None;
            if matches!(&self.tip, Some(DefaultsTip::View { .. })) {
                self.tip = None;
            }
        }

        if !editing {
            if let Some(pending) = &self.hover_pending {
                let elapsed = pending.since.elapsed();
                if elapsed >= DEFAULTS_HOVER_DELAY {
                    let ty = pending.action_type.clone();
                    self.open_view(ty);
                } else {
                    ctx.request_repaint_after(DEFAULTS_HOVER_DELAY.saturating_sub(elapsed));
                }
            }
        }

        tip.theme.is_dark = ctx.global_style().visuals.dark_mode;
        let defaults_saved = match &self.tip {
            Some(DefaultsTip::View { .. }) => {
                self.show_defaults_view(ctx, tip);
                false
            }
            Some(DefaultsTip::Edit { .. }) => self.show_defaults_edit(ctx, tip, macros),
            None => false,
        };
        if defaults_saved {
            on_defaults_saved(self);
        }

        if picked.is_some() {
            open = false;
            self.tip = None;
            self.hover_pending = None;
        }
        self.open = open;
        if !self.open {
            // Tile picks never took the Esc / title-bar path, so re-arm here.
            crate::widgets::reset_focus_search(ctx, egui::Id::new("Add Action"));
            self.tip = None;
            self.hover_pending = None;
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
            egui::Id::new(("action_default_view", action_type.as_str())),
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

        let TipUiCtx {
            paint,
            theme,
            bridges,
            compact_program_headers,
            pending_scale,
        } = tip;

        // Escape: close nested pickers first, then the edit tip.
        // Skip while key / chord / screen recording.
        let owns_escape = match &self.tip {
            Some(DefaultsTip::Edit(edit)) => {
                !matches!(edit.picker, ActivePicker::None)
                    || crate::focus_nav::is_top_layer(
                        ctx,
                        egui::LayerId::new(egui::Order::Middle, default_edit_id(&edit.action_type)),
                    )
            }
            _ => false,
        };
        if owns_escape
            && !bridges.key_record.is_open()
            && !bridges.hotkey_record.is_open()
            && !bridges.screen_click.is_armed()
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
                match &mut edit.picker {
                    p @ ActivePicker::Items { .. }
                    | p @ ActivePicker::Coord { .. }
                    | p @ ActivePicker::Macro { .. }
                    | p @ ActivePicker::Window { .. } => {
                        *p = ActivePicker::None;
                        return false;
                    }
                    ActivePicker::None => {}
                }
            }
            self.tip = None;
            return false;
        }

        let (type_key, anchor) = match &self.tip {
            Some(DefaultsTip::Edit(edit)) => (edit.action_type.clone(), edit.anchor),
            _ => return false,
        };
        let label = action_type_label(&type_key);
        let is_dark = theme.is_dark;
        let pastel = crate::theme::rgba(action_pastel_color(&type_key, is_dark));

        if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
            let result = pickers::show_active_picker(
                ctx,
                &mut edit.picker,
                paint,
                macros,
                *compact_program_headers,
                *pending_scale,
            );
            apply_picker_result(&mut edit.draft, result);
        }

        let mut save = false;
        let mut cancel = false;
        let mut open = true;
        let err_msg = match &self.tip {
            Some(DefaultsTip::Edit(edit)) => edit.error.clone(),
            _ => None,
        };
        let save_enabled =
            matches!(&self.tip, Some(DefaultsTip::Edit(edit)) if edit.save_enabled());

        let edit_id = default_edit_id(&type_key);
        crate::widgets::fit_dialog_popup(
            egui::Window::new(format!("Default: {label}"))
                .open(&mut open)
                .title_bar(true)
                .collapsible(false)
                .resizable(true)
                .default_pos(anchor + Vec2::new(crate::theme::SPACE_8, 0.0))
                .default_size([340.0, 360.0])
                .min_size(crate::widgets::FLOATER_MIN_COMPACT),
            ctx,
            edit_id,
            *pending_scale,
        )
        .show(ctx, |ui| {
            crate::widgets::fill_resize_body(ui, |ui| {
                match paint_action_edit_header(
                    ui,
                    label,
                    pastel,
                    Some("New actions of this type start with these values"),
                    err_msg.as_deref(),
                    save_enabled,
                    false,
                ) {
                    SaveCancel::Cancel => cancel = true,
                    SaveCancel::Save => save = true,
                    SaveCancel::None => {}
                }
                let list_h = pickers::popup_scroll_max_height(ui, 0.0);
                let list_w = crate::widgets::visible_width(ui);
                crate::widgets::show_dialog_scroll(ui, list_w, list_h, |ui| {
                    ui.set_max_width(list_w);
                    if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
                        let mut fields = EditFieldsCtx {
                            paint: CatalogPaint {
                                catalog: paint.catalog,
                                icons: paint.icons,
                                previews: paint.previews,
                            },
                            bridges: RecordBridges {
                                key_record: bridges.key_record,
                                hotkey_record: bridges.hotkey_record,
                                macro_hotkeys: bridges.macro_hotkeys,
                                screen_click: bridges.screen_click,
                            },
                            theme: *theme,
                            macros,
                            active_macro: None,
                        };
                        paint_edit_fields(ui, &mut edit.draft, &mut edit.picker, &mut fields);
                    }
                });
            });
        });

        if !open || cancel {
            self.tip = None;
            return false;
        }

        if save {
            let (ty, draft) = match &self.tip {
                Some(DefaultsTip::Edit(edit)) => (edit.action_type.clone(), edit.draft.clone()),
                _ => return false,
            };
            if let Err(e) = validate_action_persist(&draft, None) {
                if let Some(DefaultsTip::Edit(edit)) = self.tip.as_mut() {
                    edit.error = Some(e.to_string());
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

fn default_edit_id(action_type: &str) -> egui::Id {
    egui::Id::new(("action_default_edit", action_type))
}

fn reassign_uids(action: &mut Action) {
    action.id = ActionId::new();
    if let Some(kids) = action.children_mut() {
        for kid in kids.iter_mut() {
            reassign_uids(kid);
        }
    }
    if let Some(kids) = action.else_children_mut() {
        for kid in kids.iter_mut() {
            reassign_uids(kid);
        }
    }
}

/// Horizontal / vertical padding around the label (content size is the minimum).
const PICKER_TILE_PAD_X: f32 = crate::theme::SPACE_8;
const PICKER_TILE_PAD_Y: f32 = crate::theme::SPACE_4;

/// Selection ring for the focused Add Action tile — always `Inside` so it
/// does not spill into the wrap gap (see `docs/examples/ui/cell-strokes.md`).
fn paint_tile_selection(painter: &egui::Painter, rect: egui::Rect) {
    painter.rect_stroke(
        rect,
        CornerRadius::same(5),
        egui::Stroke::new(1.5, crate::theme::accent()),
        egui::StrokeKind::Inside,
    );
}

fn picker_tile(
    ui: &mut egui::Ui,
    tmpl: &ActionTemplate,
    sample: &Action,
    is_dark: bool,
    width: f32,
) -> egui::Response {
    let pastel = action_pastel_color(tmpl.action_type, is_dark);
    let fill = Color32::from_rgba_unmultiplied(pastel[0], pastel[1], pastel[2], pastel[3]);
    let fg = crate::theme::contrast_fg(fill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let icon_side = crate::widgets::action_icon_side(font.size);
    let lead = icon_side + font.size * 0.5;
    let glyph_font = crate::widgets::action_glyph_font(icon_side, font.family.clone());
    let galley = ui
        .painter()
        .layout_no_wrap(tmpl.label.to_string(), font, fg);
    // Uniform grid width (content + pad is the floor).
    let content = Vec2::new(galley.size().x, galley.size().y.max(icon_side));
    let desired = Vec2::new(
        width.max(content.x + lead + PICKER_TILE_PAD_X * 2.0),
        content.y + PICKER_TILE_PAD_Y * 2.0,
    );
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());

    let visuals = ui.style().interact(&response);
    let bg = if response.hovered() {
        fill.gamma_multiply(1.15)
    } else {
        fill
    };
    ui.painter().rect_filled(rect, CornerRadius::same(5), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(5),
        egui::Stroke::new(1.0, visuals.bg_stroke.color),
        egui::StrokeKind::Inside,
    );

    let icon_rect = egui::Rect::from_center_size(
        egui::pos2(
            rect.left() + PICKER_TILE_PAD_X + icon_side * 0.5,
            rect.center().y,
        ),
        Vec2::splat(icon_side),
    );
    match crate::widgets::VectorIcon::for_action(sample) {
        Some(icon) => icon.paint(ui.painter(), icon_rect, fg),
        None => crate::theme::paint_text_centered(
            ui,
            icon_rect,
            action_icon_glyph(sample),
            glyph_font,
            fg,
        ),
    }
    let text_pos = egui::pos2(
        rect.left() + PICKER_TILE_PAD_X + lead,
        rect.center().y - galley.size().y * 0.5,
    );
    ui.painter().galley(text_pos, galley, Color32::PLACEHOLDER);

    crate::widgets::controls::paint_keyboard_focus_ring(ui, rect, &response);
    let tip = format!("Add {}", tmpl.label);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, tip.clone()));
    response.on_hover_text(tip)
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
            assert_eq!(a.type_key(), t.action_type);
        }
    }

    #[test]
    fn create_action_uses_override_defaults() {
        let mut picker = AddActionPicker::default();
        let mut wait = blank_action("wait").unwrap();
        if let sqyre_domain::ActionKind::Wait { time, .. } = &mut wait.kind {
            *time = sqyre_domain::ScalarValue::Int(777);
        }
        picker.defaults.insert("wait".into(), wait);
        let created = picker.create_action("wait").unwrap();
        match created.kind {
            sqyre_domain::ActionKind::Wait { time, .. } => {
                assert_eq!(time, sqyre_domain::ScalarValue::Int(777));
            }
            other => panic!("unexpected {other:?}"),
        }
        // Fresh UID each create.
        let again = picker.create_action("wait").unwrap();
        assert_ne!(created.id, again.id);
    }

    fn show_picker(ui: &mut egui::Ui, picker: &mut AddActionPicker) {
        let catalog = sqyre_persist::ProgramCatalog::default();
        let mut icons = crate::icon_cache::IconCache::new();
        let mut previews = crate::preview_tooltip::PreviewTooltipCache::without_capture();
        let mut key_record = crate::key_record::KeyRecordUi::default();
        let mut hotkey_record = crate::hotkey_record::HotkeyRecordUi::default();
        let macro_hotkeys = sqyre_hotkeys::MacroHotkeyBridge::new();
        let screen_click = sqyre_hotkeys::ScreenClickBridge::new();
        let known_vars = sqyre_domain::KnownVariableNames::default();
        let mut tip = crate::paint_ctx::TipUiCtx {
            paint: crate::paint_ctx::CatalogPaint {
                catalog: sqyre_persist::CatalogView::from(&catalog),
                icons: &mut icons,
                previews: &mut previews,
            },
            theme: crate::paint_ctx::VarTheme {
                known_vars: &known_vars,
                is_dark: true,
            },
            bridges: crate::paint_ctx::RecordBridges {
                key_record: &mut key_record,
                hotkey_record: &mut hotkey_record,
                macro_hotkeys: &macro_hotkeys,
                screen_click: &screen_click,
            },
            compact_program_headers: false,
            pending_scale: None,
        };
        let _ = picker.show(ui.ctx(), &mut tip, &[], |_| {});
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

        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1100.0, 700.0))
            .build_ui_state(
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

        harness.get_by_label("Add Wait").click();
        harness.run();
        assert!(!harness.state().open, "picking a tile closes the picker");

        harness.state_mut().open();
        harness.run();
        assert!(
            search_input(&harness).is_focused(),
            "search focuses again the next time Add Action opens"
        );
    }

    /// Selection ring must stay inside the tile (cell-strokes), not expand Outside.
    #[test]
    fn selected_tile_stroke_stays_inside_cell() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (rect, _) = ui.allocate_exact_size(egui::vec2(96.0, 28.0), Sense::hover());
            paint_tile_selection(ui.painter(), rect);
        });
        let accent = crate::theme::accent();
        let outside = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent && rect.stroke_kind == egui::StrokeKind::Outside
            }
            _ => false,
        });
        assert!(!outside, "selected tile stroke painted Outside the cell");
        let inside = out.shapes.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => {
                rect.stroke.color == accent
                    && (rect.stroke.width - 1.5).abs() < f32::EPSILON
                    && rect.stroke_kind == egui::StrokeKind::Inside
            }
            _ => false,
        });
        assert!(
            inside,
            "expected an Inside selection stroke on the selected tile"
        );
        out.drop_without_applying_deltas();
    }
}
