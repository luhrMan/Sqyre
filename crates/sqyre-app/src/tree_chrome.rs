//! Macro tree row chrome: icon badge, pastel pills, swatches.

use crate::icon_cache::IconCache;
use crate::paint_ctx::VarTheme;
use crate::paint_metrics;
use crate::theme::{
    highlight_cursor_fill, highlight_invalid_fill, highlight_owner_fill, highlight_progress_fill,
    paint_galley_centered,
};
use crate::var_pills;
use crate::widgets::elide::{single_line_galley, text_hover_if};
use eframe::egui::{self, Color32, Sense, Stroke, Vec2};
use sqyre_domain::{
    action_type_label, parse_hex_color, Action, ActionId, ActionKind, KnownVariableNames,
};
use sqyre_persist::CatalogView;
use sqyre_ui_model::{action_icon_glyph, action_pastel_color, ActionDisplay, SummaryPill};
use std::collections::HashMap;

mod image_search;
use image_search::paint_image_search_extras;
#[cfg(test)]
pub(crate) use image_search::{
    assert_painted_inclusion, inclusion_demo_catalog, inclusion_test_input,
};
pub(crate) use image_search::{
    cached_sorted_image_search_targets, image_search_tag_filter_strip_height,
    image_search_tip_tag_groups, paint_image_search_inclusion, paint_image_search_tag_filter_strip,
    paint_image_search_tooltip_thumbs_pub, ImageSearchInclusion,
};

use paint_metrics::{ICON_SIZE, PILL_OUTER_RADIUS};
/// Pill inner padding (4×2).
const PILL_MARGIN_X: i8 = crate::theme::SPACE_4 as i8;
const PILL_MARGIN_Y: i8 = crate::theme::SPACE_2 as i8;
const PILL_RADIUS: f32 = PILL_OUTER_RADIUS;
/// Item thumbnail max height — match action cell so rows stay uniform.
const TARGET_THUMB_MAX_H: f32 = ICON_SIZE;
/// Cap very wide icons so a row cannot grow unboundedly.
const TARGET_THUMB_MAX_W: f32 =
    crate::theme::SPACE_12 + crate::theme::SPACE_8 + crate::theme::SPACE_8 + crate::theme::SPACE_2;
/// Tight gap between image-search thumbs (default item_spacing leaves them sparse).
const TARGET_THUMB_GAP: f32 = crate::theme::SPACE_2;

/// Row height for a painted tree label (item thumbs fit in the standard band).
pub fn action_row_height(_action: &Action, interact_y: f32) -> f32 {
    paint_metrics::default_row_height(interact_y)
}

fn type_badge_side(ui: &egui::Ui) -> f32 {
    ui.text_style_height(&egui::TextStyle::Small).max(ICON_SIZE)
}

/// Right-click entry: show an Else folder on an action that can own one.
pub(crate) const MENU_ADD_ELSE: &str = "Add else";
/// Right-click entry: skip the action when the macro runs.
pub(crate) const MENU_DISABLE: &str = "Disable";
/// Right-click entry: run a disabled action again.
pub(crate) const MENU_ENABLE: &str = "Enable";
/// Disabled rows stay in the tree at this opacity.
pub(crate) const DISABLED_ROW_OPACITY: f32 = 0.45;

/// True when this row should paint grayed — own Disable flag or a disabled ancestor.
pub(crate) fn row_visually_disabled(action_disabled: bool, ancestor_disabled: bool) -> bool {
    action_disabled || ancestor_disabled
}

/// Entry picked from a tree row's right-click menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowAction {
    #[default]
    None,
    Edit,
    Logs,
    Delete,
    /// Show the Else folder on this action.
    AddElse,
    /// Flip [`sqyre_domain::Action::disabled`].
    ToggleDisabled,
    /// Hide the Else folder without deleting its children.
    HideElse,
}

/// Menu body for an Else folder row.
pub(crate) fn else_folder_menu(ui: &mut egui::Ui) -> RowAction {
    if crate::widgets::menu_item(ui, MENU_DISABLE, true) {
        RowAction::HideElse
    } else {
        RowAction::None
    }
}

/// Execution / related-selection highlight overlay for a tree row.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum RowHighlight {
    #[default]
    None,
    Cursor,
    Fill(f32),
    /// Parent of the selected Else folder, or the opposite key/click press —
    /// softer than TreeView selection.
    Owner,
}

/// Row hover / click signals for the action tooltip state machine.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowInteraction {
    pub action: RowAction,
    pub hovered: bool,
    /// Pointer over the row, treating non-interactable tooltip layers as transparent
    /// (view tip clickthrough) but not other windows covering the tree.
    pub pointer_in_row: bool,
    pub double_clicked: bool,
    /// Middle button released over the row. Opens the edit tooltip.
    pub middle_clicked: bool,
    pub primary_clicked: bool,
    /// Primary button went down over the row this frame (press, not release).
    pub primary_pressed: bool,
    /// Label content rect (for execution highlight follow / scroll).
    pub row_rect: egui::Rect,
    /// Type icon `[0]` and trailing grip `[1]`. Tree DnD starts only when the
    /// press origin is inside one of these (kept disjoint so pills / empty
    /// space stay free for scroll and tip hover).
    pub drag_handle_rects: [egui::Rect; 2],
}

impl Default for RowInteraction {
    fn default() -> Self {
        Self {
            action: RowAction::None,
            hovered: false,
            pointer_in_row: false,
            double_clicked: false,
            middle_clicked: false,
            primary_clicked: false,
            primary_pressed: false,
            row_rect: egui::Rect::NOTHING,
            drag_handle_rects: [egui::Rect::NOTHING; 2],
        }
    }
}

fn rgba(c: [u8; 4]) -> Color32 {
    crate::theme::rgba(c)
}

/// Foreground that contrasts with a pastel/solid fill (relative luminance).
pub(crate) use crate::theme::contrast_fg;

/// Grab hand over a reorder spot; closed hand while that reorder drag is active.
///
/// A scroll or swipe that is already dragging keeps the default cursor, even
/// if the pointer crosses a spot. A covering window or menu does too.
pub(crate) fn set_drag_handle_cursor(ui: &egui::Ui, handles: &[egui::Rect], reorder_drag: bool) {
    if reorder_drag {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        return;
    }
    let (pos, dragging) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.is_decidedly_dragging()));
    let Some(pos) = pos else {
        return;
    };
    if dragging {
        return;
    }
    if ui
        .ctx()
        .layer_id_at(pos)
        .is_some_and(|top| top != ui.layer_id())
    {
        return;
    }
    if handles.iter().any(|rect| rect.contains(pos)) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
    }
}

/// Trailing grip that marks the row as reorderable.
fn paint_drag_grip(ui: &mut egui::Ui) -> egui::Response {
    let tip = crate::help_text::ACTION_ROW_DRAG;
    let size = Vec2::splat(type_badge_side(ui));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let font = egui::TextStyle::Small.resolve(ui.style());
    let fg = ui.visuals().weak_text_color();
    crate::theme::paint_text_centered(
        ui,
        rect,
        egui_phosphor::regular::DOTS_SIX_VERTICAL,
        font,
        fg,
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, tip.to_owned()));
    resp.on_hover_text(tip)
}

/// Paint the pastel type badge with a glyph.
pub fn paint_action_icon(
    ui: &mut egui::Ui,
    action: &Action,
    is_dark: bool,
    visually_disabled: bool,
) -> egui::Response {
    let type_key = action.type_key();
    let label = action_type_label(type_key);
    let pastel = rgba(action_pastel_color(type_key, is_dark));
    let font = egui::TextStyle::Small.resolve(ui.style());
    let size = Vec2::splat(type_badge_side(ui));
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        5.0,
        pastel,
        Stroke::new(1.0, pastel.gamma_multiply(0.7)),
        egui::StrokeKind::Outside,
    );
    let fg = contrast_fg(pastel);
    let access = if visually_disabled {
        format!("{label} (disabled)")
    } else {
        label.to_owned()
    };
    let hover = if action.disabled {
        format!("{label} — disabled. Right-click to enable.")
    } else if visually_disabled {
        format!("{label} — nested under a disabled action.")
    } else {
        label.to_owned()
    };
    let side = crate::widgets::action_icon_side(font.size).min(rect.width() - 2.0);
    if let Some(icon) = crate::widgets::VectorIcon::for_action(action) {
        let icon_rect = egui::Rect::from_center_size(rect.center(), Vec2::splat(side));
        icon.paint(ui.painter(), icon_rect, fg);
    } else {
        let glyph_font = crate::widgets::action_glyph_font(side, font.family);
        crate::theme::paint_text_centered(ui, rect, action_icon_glyph(action), glyph_font, fg);
    }
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, access.clone()));
    resp.on_hover_text(hover)
}

pub(crate) fn paint_pill_pub(ui: &mut egui::Ui, text: &str, fill: Color32) -> egui::Response {
    paint_pill(ui, text, fill, true)
}

pub(crate) fn paint_pill_tip(ui: &mut egui::Ui, text: &str, fill: Color32) -> egui::Response {
    let fg = contrast_fg(fill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let full = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let pad = Vec2::new(PILL_MARGIN_X as f32 * 2.0, PILL_MARGIN_Y as f32 * 2.0);
    if full.size().x + pad.x > ui.available_width() {
        return egui::Frame::new()
            .fill(fill)
            .corner_radius(egui::CornerRadius::same(PILL_RADIUS as u8))
            .inner_margin(egui::Margin::symmetric(PILL_MARGIN_X, PILL_MARGIN_Y))
            .show(ui, |ui| {
                ui.add(egui::Label::new(egui::RichText::new(text).color(fg)).wrap())
            })
            .response;
    }
    paint_pill(ui, text, fill, false)
}

fn paint_pill(ui: &mut egui::Ui, text: &str, fill: Color32, show_hover: bool) -> egui::Response {
    // Allocate through the parent layout (unlike Frame::show, which top-aligns in
    // available_rect and ignores Align::Center — that drifted pills below the tree icon).
    let fg = contrast_fg(fill);
    let font = egui::TextStyle::Small.resolve(ui.style());
    let pad = Vec2::new(PILL_MARGIN_X as f32 * 2.0, PILL_MARGIN_Y as f32 * 2.0);
    let max_width = (ui.clip_rect().right() - ui.cursor().left() - pad.x).max(0.0);
    let full = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), fg);
    let galley = if full.size().x > max_width {
        single_line_galley(ui, text, font, fg, max_width)
    } else {
        full
    };
    let size = galley.size() + pad;
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        PILL_RADIUS,
        fill,
        Stroke::NONE,
        egui::StrokeKind::Inside,
    );
    let was_elided = galley.elided;
    paint_galley_centered(ui, rect, galley, fg);
    text_hover_if(response, text, show_hover && was_elided)
}

/// Leading program/window icon + summary pill, vertically centered in a `band_h` cell.
///
/// `ui.horizontal` alone starts at `interact_size.y`; when the pill is taller, the
/// parent row grows after the first cell and later cells center lower (wrapped
/// tooltip rows) or overflow the row clip (tree rows).
#[expect(
    clippy::too_many_arguments,
    reason = "summary pill cell carries rendering context and layout options"
)]
pub(crate) fn paint_summary_pill_cell(
    ui: &mut egui::Ui,
    action: &Action,
    pill: &SummaryPill,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    theme: VarTheme<'_>,
    band_h: f32,
    view_tip: bool,
) -> egui::Response {
    let prev_h = ui.spacing().interact_size.y;
    crate::widgets::with_interact_height(ui, band_h, |ui| {
        crate::widgets::wrap_unit(ui, |ui| {
            crate::widgets::with_interact_height(ui, prev_h, |ui| {
                if let ActionKind::FocusWindow {
                    process_path,
                    window_title,
                    previous: false,
                } = &action.kind
                {
                    crate::icon_cache::paint_leading_process_icon(
                        ui,
                        icons,
                        process_path,
                        window_title,
                    );
                } else {
                    crate::icon_cache::paint_leading_program_icon(ui, catalog, icons, &pill.text);
                }
                if view_tip {
                    var_pills::paint_summary_pill_tip(
                        ui,
                        action.type_key(),
                        pill,
                        theme.known_vars,
                        theme.is_dark,
                    )
                } else {
                    let budget = (ui.clip_rect().right() - ui.cursor().left()).max(0.0);
                    var_pills::paint_summary_pill_limited(
                        ui,
                        action.type_key(),
                        pill,
                        theme.known_vars,
                        theme.is_dark,
                        budget,
                        false,
                    )
                }
            })
        })
        .response
    })
}

fn paint_color_swatch(ui: &mut egui::Ui, hex: &str) -> Option<egui::Response> {
    let c = parse_hex_color(hex)?;
    let fill = rgba(c);
    let size = Vec2::splat(16.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect(
        rect,
        3.0,
        fill,
        crate::theme::inner_stroke(),
        egui::StrokeKind::Outside,
    );
    Some(resp)
}

/// Full tree-row label content. Tooltip show/hide is handled by `action_tooltip`.
#[expect(
    clippy::too_many_arguments,
    reason = "row paint: catalog, theme, highlight, pills cache, and chrome flags"
)]
pub fn paint_action_row(
    ui: &mut egui::Ui,
    action: &Action,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    known_vars: &KnownVariableNames,
    is_dark: bool,
    highlight: RowHighlight,
    pills_cache: &mut HashMap<ActionId, (u64, Vec<SummaryPill>)>,
    paint_revision: u64,
    validation_error: Option<&str>,
    show_logs: bool,
    ancestor_disabled: bool,
) -> RowInteraction {
    let mut tip_hovered = false;
    let visually_disabled = row_visually_disabled(action.disabled, ancestor_disabled);
    // Match TreeView node height.
    let interact_y = paint_metrics::row_height(ui);
    let row_h = action_row_height(action, interact_y);

    // egui_ltreeview remembers a content-based min width, so `available_width` can stay
    // wider than the visible panel after the user shrinks the window. Cap the row to the
    // clip rect so chrome stays on-screen. Floating scrollbars overlay the edge (see
    // `theme::scroll_style`) — do not reserve a gutter that reads as gray padding.
    let spacing = ui.spacing().item_spacing.x;
    let visible_end = ui.clip_rect().right();
    let row_start = ui.cursor().min.x;
    let max_visible_w = (visible_end - row_start).max(0.0);
    let row_w = ui.available_width().min(max_visible_w);

    let mut drag_handle_rects = [egui::Rect::NOTHING; 2];
    let row = ui.allocate_ui_with_layout(
        Vec2::new(row_w, row_h),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            let content_w = ui.available_width().max(0.0);
            let (content_rect, _) =
                ui.allocate_exact_size(Vec2::new(content_w, row_h), Sense::hover());
            // new_child (not scope_builder): clipped overflow must not expand the row width.
            {
                let mut content = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(content_rect)
                        .layout(egui::Layout::right_to_left(egui::Align::Center)),
                );
                content.set_clip_rect(content_rect.intersect(ui.clip_rect()));
                if visually_disabled {
                    content.set_opacity(DISABLED_ROW_OPACITY);
                }
                let row_gap = Vec2::new(spacing, content.spacing().item_spacing.y);
                crate::widgets::with_item_spacing(&mut content, row_gap, |content| {
                    // Grip first in RTL so it sits on the right edge.
                    content.allocate_ui_with_layout(
                        Vec2::new(type_badge_side(content), row_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            drag_handle_rects[1] = paint_drag_grip(ui).rect;
                        },
                    );

                    // Remaining width: type icon + summary pills (LTR).
                    content.allocate_ui_with_layout(
                        Vec2::new(content.available_width().max(0.0), row_h),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            crate::widgets::with_item_spacing(ui, row_gap, |ui| {
                                // Same vertical center as the summary pills. `top_down` packs the
                                // badge to the top of a row that is taller than the icon.
                                ui.allocate_ui_with_layout(
                                    Vec2::new(type_badge_side(ui), row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        drag_handle_rects[0] = paint_action_icon(
                                            ui,
                                            action,
                                            is_dark,
                                            visually_disabled,
                                        )
                                        .rect;
                                    },
                                );

                                let pills_id = ui.id().with(("action_row_pills", action.id));
                                let pills_overflow = ui
                                    .ctx()
                                    .data(|d| d.get_temp::<bool>(pills_id))
                                    .unwrap_or(false);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(ui.available_width().max(0.0), row_h),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        // Same pills as before when they fit. A row that ran past the
                                        // clip last frame scrolls inside this slot so the tree width
                                        // stays capped (egui_ltreeview ratchets on content min-width).
                                        let mut paint = |ui: &mut egui::Ui| {
                                            crate::widgets::with_item_spacing(ui, row_gap, |ui| {
                                                let pills = {
                                                    let rev = paint_revision;
                                                    let id = action.id;
                                                    let stale = pills_cache
                                                        .get(&id)
                                                        .map(|(cached_rev, _)| *cached_rev != rev)
                                                        .unwrap_or(true);
                                                    if stale {
                                                        pills_cache.insert(
                                                            id,
                                                            (rev, action.tree_summary_pills()),
                                                        );
                                                    }
                                                    pills_cache
                                                        .get(&id)
                                                        .map(|(_, p)| p.as_slice())
                                                        .unwrap_or(&[])
                                                };
                                                for pill in pills {
                                                    let resp = paint_summary_pill_cell(
                                                        ui,
                                                        action,
                                                        pill,
                                                        catalog,
                                                        icons,
                                                        VarTheme {
                                                            known_vars,
                                                            is_dark,
                                                        },
                                                        row_h,
                                                        false,
                                                    );
                                                    if resp.hovered() {
                                                        tip_hovered = true;
                                                    }
                                                }

                                                if let ActionKind::FindPixel(d) = &action.kind {
                                                    let _ = paint_color_swatch(ui, &d.target_color);
                                                }
                                                if matches!(action.kind, ActionKind::ImageSearch(_))
                                                    && paint_image_search_extras(
                                                        ui, action, catalog, icons, is_dark,
                                                    )
                                                {
                                                    tip_hovered = true;
                                                }

                                                if let Some(err) = validation_error {
                                                    let badge = crate::widgets::error_icon(ui, err);
                                                    if badge.hovered() {
                                                        tip_hovered = true;
                                                    }
                                                }
                                            });
                                        };
                                        let overflow_now = if pills_overflow {
                                            let width = ui.available_width().max(1.0);
                                            let out =
                                                crate::widgets::show_dialog_scroll_mod(
                                                    ui,
                                                    width,
                                                    row_h,
                                                    |scroll| {
                                                        scroll
                                                .id_salt(pills_id)
                                                .scroll_source(
                                                    crate::widgets::SCROLL_SOURCE_NO_DRAG,
                                                )
                                                .min_scrolled_width(1.0)
                                                    },
                                                    |ui| {
                                                        ui.with_layout(
                                                egui::Layout::left_to_right(egui::Align::Center),
                                                |ui| {
                                                    crate::widgets::enable_dense_row_extend(ui);
                                                    paint(ui);
                                                },
                                            );
                                                    },
                                                );
                                            out.content_size.x > width + 8.0
                                        } else {
                                            paint(ui);
                                            ui.min_rect().right() > ui.max_rect().right() + 8.0
                                        };
                                        ui.ctx()
                                            .data_mut(|d| d.insert_temp(pills_id, overflow_now));
                                    },
                                );
                            });
                        },
                    );
                });
            }
        },
    );

    if validation_error.is_some() {
        ui.painter()
            .rect_filled(row.response.rect, 0.0, highlight_invalid_fill());
    }
    paint_row_highlight(ui, row.response.rect, highlight);

    let sense_rect = row.response.rect;

    // Hover-only: a Sense::click overlay would steal TreeView selection clicks.
    // Primary/secondary/middle/double are read geometrically (with layer_id_at)
    // so they still fire when a view tip covers the row — clickthrough for overlays.
    let sense = ui.interact(
        sense_rect,
        ui.id().with(("action_row_sense", action.id)),
        Sense::hover(),
    );

    // Geometric hit through non-interactable tooltip layers (view tip is
    // interactable(false), so layer_id_at skips it) — keeps hover/clicks alive
    // when edge-constrain slides the tip over the row. Still blocked when
    // another Window/Area covers the tree (Settings, Data Editor, etc.).
    let our_layer = ui.layer_id();
    let pointer_in_row = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| sense_rect.contains(p) && ui.ctx().layer_id_at(p) == Some(our_layer));

    let menu_id = egui::Id::new(("action_row_menu", our_layer, action.id));
    let action_click =
        crate::widgets::rect_context_menu(ui, menu_id, sense_rect, Some(&sense), |ui| {
            if crate::widgets::menu_item(ui, "Edit", true) {
                return RowAction::Edit;
            }
            if show_logs && crate::widgets::menu_item(ui, "Logs", true) {
                return RowAction::Logs;
            }
            if action.has_else_folder()
                && !action.else_folder_visible()
                && crate::widgets::menu_item(ui, MENU_ADD_ELSE, true)
            {
                return RowAction::AddElse;
            }
            let enable_label = if action.disabled {
                MENU_ENABLE
            } else {
                MENU_DISABLE
            };
            if crate::widgets::menu_item(ui, enable_label, true) {
                return RowAction::ToggleDisabled;
            }
            if crate::widgets::menu_item_danger(ui, "Delete", true) {
                return RowAction::Delete;
            }
            RowAction::None
        })
        .unwrap_or_default();

    let over_row = pointer_in_row && action_click == RowAction::None;
    let primary_clicked = over_row && ui.input(|i| i.pointer.primary_clicked());
    let primary_pressed =
        over_row && ui.input(|i| i.pointer.button_pressed(egui::PointerButton::Primary));
    let middle_clicked =
        over_row && ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Middle));
    let double_clicked = over_row
        && ui.input(|i| {
            i.pointer
                .button_double_clicked(egui::PointerButton::Primary)
        });

    let hovered = row.response.hovered() || tip_hovered || sense.hovered() || pointer_in_row;
    RowInteraction {
        action: action_click,
        hovered: hovered && action_click == RowAction::None,
        pointer_in_row: over_row,
        double_clicked,
        middle_clicked,
        primary_clicked,
        primary_pressed,
        row_rect: row.response.rect,
        drag_handle_rects,
    }
}

pub(crate) fn paint_row_highlight(ui: &mut egui::Ui, rect: egui::Rect, highlight: RowHighlight) {
    match highlight {
        RowHighlight::None => {}
        RowHighlight::Cursor => {
            ui.painter().rect_filled(rect, 0.0, highlight_cursor_fill());
        }
        RowHighlight::Fill(frac) => {
            let frac = frac.clamp(0.0, 1.0);
            let mut fill_rect = rect;
            fill_rect.max.x = fill_rect.min.x + fill_rect.width() * frac;
            ui.painter()
                .rect_filled(fill_rect, 0.0, highlight_progress_fill());
        }
        RowHighlight::Owner => {
            ui.painter().rect_filled(rect, 0.0, highlight_owner_fill());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image_view;
    use egui_kittest::kittest::Queryable;
    use sqyre_domain::{ActionKind, CoordinateRef, PressState, ScalarValue};
    use sqyre_persist::{CatalogView, ProgramCatalog};

    fn with_ui(mut f: impl FnMut(&mut egui::Ui)) {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| f(ui))
            .drop_without_applying_deltas();
    }

    #[test]
    fn contrast_fg_picks_dark_on_light_fill() {
        let light = Color32::from_rgb(200, 200, 200);
        let dark = Color32::from_rgb(20, 20, 20);
        assert_eq!(contrast_fg(light), Color32::from_rgb(30, 30, 30));
        assert_eq!(contrast_fg(dark), Color32::from_rgb(240, 240, 240));
    }

    #[test]
    fn row_height_stays_uniform_with_image_search_targets() {
        let interact = 18.0;
        assert_eq!(paint_metrics::default_row_height(interact), ICON_SIZE);

        let wait = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
        assert_eq!(action_row_height(&wait, interact), ICON_SIZE);

        let empty_search = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                search_area: CoordinateRef(String::new()),
                tolerance: 0.9,
                ..Default::default()
            },
        )));
        assert_eq!(action_row_height(&empty_search, interact), ICON_SIZE);

        let with_target = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                targets: vec!["a~b".into()],
                search_area: CoordinateRef(String::new()),
                tolerance: 0.9,
                ..Default::default()
            },
        )));
        assert_eq!(action_row_height(&with_target, interact), ICON_SIZE);
        const { assert!(TARGET_THUMB_MAX_H <= ICON_SIZE) };
    }

    #[test]
    fn thumb_display_size_preserves_aspect() {
        let wide = image_view::fit_icon_thumb(64.0, 32.0, TARGET_THUMB_MAX_W, TARGET_THUMB_MAX_H);
        assert!((wide.x / wide.y - 2.0).abs() < 0.01);
        assert!(wide.y <= TARGET_THUMB_MAX_H + 0.01);

        let tall = image_view::fit_icon_thumb(16.0, 32.0, TARGET_THUMB_MAX_W, TARGET_THUMB_MAX_H);
        assert!((tall.x / tall.y - 0.5).abs() < 0.01);
        assert!((tall.y - TARGET_THUMB_MAX_H).abs() < 0.01);
    }

    #[test]
    fn wrapped_summary_pill_cells_share_vertical_band() {
        let ctx = egui::Context::default();
        crate::settings::SettingsUi::install_fonts(&ctx, &sqyre_persist::UserSettings::default());
        let settings = sqyre_persist::UserSettings {
            ui: sqyre_persist::UiLayout {
                ui_scale: 1.25,
                ui_font_size: 16,
                ..Default::default()
            },
            ..Default::default()
        };
        crate::settings::SettingsUi::apply_appearance(&ctx, &settings);
        let action = Action::new(ActionKind::Click {
            button: "left".into(),
            state: PressState::Tap,
        });
        let catalog = ProgramCatalog::default();
        let mut icons = IconCache::new();
        let known = KnownVariableNames::default();
        let mut cells: Vec<egui::Rect> = Vec::new();
        // Second frame: wrap units have remembered widths.
        for _ in 0..2 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.set_max_width(400.0);
                ui.horizontal_wrapped(|ui| {
                    let band_h = paint_metrics::summary_pill_height(ui);
                    cells = action
                        .tree_summary_pills()
                        .iter()
                        .map(|pill| {
                            let theme = VarTheme {
                                known_vars: &known,
                                is_dark: true,
                            };
                            paint_summary_pill_cell(
                                ui,
                                &action,
                                pill,
                                CatalogView::from(&catalog),
                                &mut icons,
                                theme,
                                band_h,
                                false,
                            )
                            .rect
                        })
                        .collect();
                });
            })
            .drop_without_applying_deltas();
        }
        assert!(cells.len() >= 2, "click shows button + state pills");
        for cell in &cells[1..] {
            assert!(
                (cell.top() - cells[0].top()).abs() < 0.01
                    && (cell.height() - cells[0].height()).abs() < 0.01,
                "cells diverge: {:?} vs {:?}",
                cells[0],
                cell
            );
        }
    }

    #[test]
    fn middle_click_on_action_row_sets_middle_clicked() {
        let ctx = egui::Context::default();
        let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 200.0));
        let mut at = egui::pos2(24.0, 12.0);
        let mut saw_click = false;
        // Frame 0 paints the row (hit-testing uses last frame). Later frames
        // press and release the middle button over that rect.
        for frame in 0..4 {
            let pressed = frame == 2;
            let release = frame == 3;
            let mut events = vec![egui::Event::PointerMoved(at)];
            if pressed || release {
                events.push(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Middle,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(frame as f64 * 0.05),
                predicted_dt: 0.05,
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                let result = paint_test_row(ui, &action, false);
                if frame == 0 {
                    at = result.row_rect.center();
                }
                if release {
                    assert!(result.middle_clicked);
                    assert!(!result.primary_clicked);
                    assert!(!result.double_clicked);
                    assert_eq!(result.action, RowAction::None);
                    saw_click = true;
                }
            });
            out.drop_without_applying_deltas();
        }
        assert!(saw_click);
    }

    #[test]
    fn paint_wait_row_smoke() {
        with_ui(|ui| {
            let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
            let result = paint_test_row(ui, &action, false);
            assert_eq!(result.action, RowAction::None);
        });
    }

    #[test]
    fn paint_action_row_drag_handles_are_icon_and_grip_only() {
        with_ui(|ui| {
            let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
            // Wide row so empty space / pills sit between icon and grip.
            let wide = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
                ui.set_clip_rect(wide);
                let result = paint_test_row(ui, &action, false);
                let [icon, grip] = result.drag_handle_rects;
                assert!(
                    icon.width() > 0.0 && icon.height() > 0.0,
                    "expected type-icon drag handle, got {icon:?}"
                );
                assert!(
                    grip.width() > 0.0 && grip.height() > 0.0,
                    "expected trailing grip drag handle, got {grip:?}"
                );
                assert!(
                    icon.right() < grip.left() - 20.0,
                    "icon and grip must leave a gap for pills/scroll (icon right {}, grip left {})",
                    icon.right(),
                    grip.left()
                );
                assert!(
                    (result.row_rect.right() - grip.right()).abs() <= 2.0,
                    "grip should sit on the right edge (grip right {}, row right {})",
                    grip.right(),
                    result.row_rect.right()
                );
                let mid = egui::pos2(
                    (icon.right() + grip.left()) * 0.5,
                    result.row_rect.center().y,
                );
                assert!(
                    !icon.contains(mid) && !grip.contains(mid),
                    "middle of the row must not be a drag handle"
                );
            });
        });
    }

    #[test]
    fn paint_action_row_grip_exposes_drag_label() {
        let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(400.0, 80.0))
            .build_ui(|ui| {
                let _ = paint_test_row(ui, &action, false);
            });
        harness.run_steps(2);
        assert!(
            harness
                .query_by_label(crate::help_text::ACTION_ROW_DRAG)
                .is_some(),
            "grip must expose AccessKit / hover name"
        );
    }

    #[test]
    fn drag_spots_show_grab_cursor() {
        let action = Action::new(ActionKind::timed_wait(ScalarValue::Int(100)));
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 80.0));
        let wide = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(400.0, 40.0));
        let ctx = egui::Context::default();
        let mut icon = egui::Rect::NOTHING;
        let mut grip = egui::Rect::NOTHING;
        let mut mid = egui::Pos2::ZERO;
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
                    ui.set_clip_rect(wide);
                    let result = paint_test_row(ui, &action, false);
                    [icon, grip] = result.drag_handle_rects;
                    mid = egui::pos2(
                        (icon.right() + grip.left()) * 0.5,
                        result.row_rect.center().y,
                    );
                });
            },
        )
        .drop_without_applying_deltas();
        assert!(icon.contains(icon.center()) && grip.contains(grip.center()));
        assert!(!icon.contains(mid) && !grip.contains(mid));

        let cursor_at = |ctx: &egui::Context,
                         frame: u32,
                         pos: egui::Pos2,
                         press: Option<bool>,
                         reorder_drag: bool|
         -> egui::CursorIcon {
            let mut events = vec![egui::Event::PointerMoved(pos)];
            if let Some(pressed) = press {
                events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let input = egui::RawInput {
                screen_rect: Some(screen),
                time: Some(f64::from(frame) * 0.05),
                predicted_dt: 0.05,
                events,
                ..Default::default()
            };
            let out = ctx.run_ui(input, |ui| {
                ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
                    ui.set_clip_rect(wide);
                    let result = paint_test_row(ui, &action, false);
                    set_drag_handle_cursor(ui, &result.drag_handle_rects, reorder_drag);
                });
            });
            let cursor = out.platform_output.cursor_icon;
            out.drop_without_applying_deltas();
            cursor
        };

        let ctx = egui::Context::default();
        assert_eq!(
            cursor_at(&ctx, 0, grip.center(), None, false),
            egui::CursorIcon::Grab,
            "grip hover"
        );
        assert_eq!(
            cursor_at(&ctx, 1, icon.center(), None, false),
            egui::CursorIcon::Grab,
            "type-icon hover"
        );
        assert_eq!(
            cursor_at(&ctx, 2, mid, None, false),
            egui::CursorIcon::Default,
            "gap between drag spots"
        );

        let ctx = egui::Context::default();
        let _ = cursor_at(&ctx, 0, grip.center(), Some(true), false);
        let away = grip.center() + egui::vec2(40.0, 6.0);
        assert_eq!(
            cursor_at(&ctx, 1, away, None, true),
            egui::CursorIcon::Grabbing,
            "reorder drag"
        );

        let ctx = egui::Context::default();
        let _ = cursor_at(&ctx, 0, mid, Some(true), false);
        assert_eq!(
            cursor_at(&ctx, 1, grip.center(), None, false),
            egui::CursorIcon::Default,
            "scroll that crosses a drag spot"
        );
    }

    #[test]
    fn paint_find_pixel_and_image_search_smoke() {
        with_ui(|ui| {
            let find = Action::new(ActionKind::FindPixel(Box::new(
                sqyre_domain::FindPixelData {
                    name: "red".into(),
                    search_area: CoordinateRef("P~A".into()),
                    target_color: "#ff0000".into(),
                    color_tolerance: 5,
                    ..Default::default()
                },
            )));
            assert_eq!(paint_test_row(ui, &find, true).action, RowAction::None);

            let mut targets = Vec::new();
            for i in 0..10 {
                targets.push(format!("Prog~Item{i}"));
            }
            let search = Action::new(ActionKind::ImageSearch(Box::new(
                sqyre_domain::ImageSearchData {
                    name: "find".into(),
                    targets,
                    search_area: CoordinateRef("P~Box".into()),
                    tolerance: 0.9,
                    ..Default::default()
                },
            )));
            assert_eq!(paint_test_row(ui, &search, false).action, RowAction::None);
        });
    }

    #[test]
    fn image_search_row_keeps_chrome_within_narrow_width() {
        with_ui(|ui| {
            let narrow = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(180.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(narrow), |ui| {
                ui.set_clip_rect(narrow);
                let result = paint_image_search_row(ui);
                assert!(
                    result.row_rect.width() <= narrow.width() + 1.0,
                    "row expanded past available width: {} > {}",
                    result.row_rect.width(),
                    narrow.width()
                );
                assert!(
                    result.row_rect.right() <= narrow.right() + 1.0,
                    "row chrome pushed past clip: {} > {}",
                    result.row_rect.right(),
                    narrow.right()
                );
            });
        });
    }

    #[test]
    fn image_search_row_chrome_visible_when_clip_narrower_than_available() {
        with_ui(|ui| {
            // Simulates egui_ltreeview keeping a wide row while the panel clip shrinks.
            let wide = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(520.0, 40.0));
            let clip = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(180.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
                ui.set_clip_rect(clip);
                let result = paint_image_search_row(ui);
                assert!(
                    result.row_rect.right() <= clip.right() + 1.0,
                    "logs/delete anchored off-screen: row right {} > clip right {}",
                    result.row_rect.right(),
                    clip.right()
                );
            });
        });
    }

    #[test]
    fn row_chrome_fills_to_clip_edge_without_scrollbar_gutter() {
        with_ui(|ui| {
            // Floating bars overlay content (floating_allocated_width == 0); rows
            // must not reserve bar_width as gray padding beside a panel separator.
            assert!(ui.spacing().scroll.floating);
            assert_eq!(ui.spacing().scroll.floating_allocated_width, 0.0);
            let area = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(220.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
                ui.set_clip_rect(area);
                let result = paint_image_search_row(ui);
                assert!(
                    (result.row_rect.right() - area.right()).abs() <= 1.0,
                    "row should fill to clip edge (right {}, clip {})",
                    result.row_rect.right(),
                    area.right()
                );
            });
        });
    }

    #[test]
    fn image_search_row_drag_handles_stay_icon_and_grip() {
        with_ui(|ui| {
            let wide = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(640.0, 40.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(wide), |ui| {
                ui.set_clip_rect(wide);
                let result = paint_image_search_row_with(ui, 30);
                let [icon, grip] = result.drag_handle_rects;
                assert!(icon.width() > 0.0 && grip.width() > 0.0);
                // Thumbs fill the span between icon and grip, but must not enlarge
                // the drag hit area across that middle band.
                assert!(
                    grip.left() - icon.right() > 8.0 * TARGET_THUMB_MAX_W,
                    "wide row should leave a large non-drag span for thumbs (gap {})",
                    grip.left() - icon.right()
                );
                assert!(
                    grip.right() <= result.row_rect.right() + 1.0,
                    "grip spilled past row chrome: {} > {}",
                    grip.right(),
                    result.row_rect.right()
                );
            });
        });
    }

    fn paint_test_row(ui: &mut egui::Ui, action: &Action, is_dark: bool) -> RowInteraction {
        paint_test_row_with(ui, action, is_dark, false)
    }

    fn paint_test_row_with(
        ui: &mut egui::Ui,
        action: &Action,
        is_dark: bool,
        ancestor_disabled: bool,
    ) -> RowInteraction {
        let catalog = ProgramCatalog::default();
        paint_action_row(
            ui,
            action,
            CatalogView::from(&catalog),
            &mut IconCache::new(),
            &KnownVariableNames::default(),
            is_dark,
            RowHighlight::None,
            &mut HashMap::new(),
            0,
            None,
            true,
            ancestor_disabled,
        )
    }

    fn paint_image_search_row(ui: &mut egui::Ui) -> RowInteraction {
        paint_image_search_row_with(ui, 12)
    }

    fn paint_image_search_row_with(ui: &mut egui::Ui, n: usize) -> RowInteraction {
        let mut targets = Vec::new();
        for i in 0..n {
            targets.push(format!("Prog~WideItem{i}"));
        }
        let search = Action::new(ActionKind::ImageSearch(Box::new(
            sqyre_domain::ImageSearchData {
                name: "find".into(),
                targets,
                search_area: CoordinateRef("P~Box".into()),
                tolerance: 0.9,
                ..Default::default()
            },
        )));
        let catalog = ProgramCatalog::default();
        paint_action_row(
            ui,
            &search,
            CatalogView::from(&catalog),
            &mut IconCache::new(),
            &KnownVariableNames::default(),
            true,
            RowHighlight::None,
            &mut HashMap::new(),
            0,
            None,
            true,
            false,
        )
    }

    #[test]
    fn paint_action_icon_smoke() {
        with_ui(|ui| {
            let action = Action::new(ActionKind::Click {
                button: "left".into(),
                state: PressState::Down,
            });
            paint_action_icon(ui, &action, false, false);
        });
    }

    #[test]
    fn nested_under_disabled_ancestor_is_labeled_disabled_but_menu_toggles_own_flag() {
        assert!(row_visually_disabled(false, true));
        assert!(!row_visually_disabled(false, false));

        let child = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        assert!(!child.disabled);
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(480.0, 280.0))
            .build_ui_state(
                |ui, probe: &mut MenuProbe| {
                    let interaction = paint_test_row_with(ui, &probe.action, true, true);
                    if interaction.action != RowAction::None {
                        probe.picked = interaction.action;
                    }
                },
                MenuProbe {
                    action: child,
                    picked: RowAction::None,
                },
            );
        let label = format!("{} (disabled)", action_type_label("wait"));
        open_row_menu(&mut harness, &label);
        assert!(harness.query_by_label(MENU_ENABLE).is_none());
        harness.get_by_label(MENU_DISABLE).click_accesskit();
        harness.run();
        assert_eq!(harness.state().picked, RowAction::ToggleDisabled);
    }

    struct MenuProbe {
        action: Action,
        picked: RowAction,
    }

    fn menu_harness(action: Action) -> egui_kittest::Harness<'static, MenuProbe> {
        egui_kittest::Harness::builder()
            .with_size(egui::vec2(480.0, 280.0))
            .build_ui_state(
                |ui, probe: &mut MenuProbe| {
                    let interaction = paint_test_row(ui, &probe.action, true);
                    if interaction.action != RowAction::None {
                        probe.picked = interaction.action;
                    }
                },
                MenuProbe {
                    action,
                    picked: RowAction::None,
                },
            )
    }

    fn secondary_at(
        harness: &mut egui_kittest::Harness<'_, MenuProbe>,
        pos: egui::Pos2,
        pressed: bool,
    ) {
        let input = harness.input_mut();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn open_row_menu(harness: &mut egui_kittest::Harness<'_, MenuProbe>, label: &str) {
        harness.run_steps(2);
        let pos = harness.get_by_label(label).rect().center();
        secondary_at(harness, pos, true);
        harness.run_steps(1);
        secondary_at(harness, pos, false);
        harness.run_steps(1);
    }

    #[test]
    fn conditional_menu_adds_else_and_disables() {
        let action = Action::new(ActionKind::Conditional {
            condition: sqyre_domain::ConditionBlock::default(),
            subactions: Vec::new(),
            else_actions: Vec::new(),
        });
        let mut harness = menu_harness(action);
        open_row_menu(&mut harness, "If");
        assert!(harness.query_by_label(MENU_ADD_ELSE).is_some());
        assert!(harness.query_by_label(MENU_DISABLE).is_some());
        harness.get_by_label(MENU_ADD_ELSE).click_accesskit();
        harness.run();
        assert_eq!(harness.state().picked, RowAction::AddElse);

        let wait = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        let mut harness = menu_harness(wait);
        open_row_menu(&mut harness, "Wait");
        assert!(harness.query_by_label(MENU_ADD_ELSE).is_none());
        assert!(harness.query_by_label(MENU_DISABLE).is_some());
    }

    #[test]
    fn disabled_row_is_labeled_and_offers_enable() {
        let mut action = Action::new(ActionKind::timed_wait(ScalarValue::Int(1)));
        action.disabled = true;
        let mut harness = menu_harness(action);
        let label = format!("{} (disabled)", action_type_label("wait"));
        open_row_menu(&mut harness, &label);
        assert!(harness.query_by_label(MENU_DISABLE).is_none());
        harness.get_by_label(MENU_ENABLE).click_accesskit();
        harness.run();
        assert_eq!(harness.state().picked, RowAction::ToggleDisabled);
    }

    #[test]
    fn else_folder_menu_hides_the_folder() {
        let mut harness = egui_kittest::Harness::builder()
            .with_size(egui::vec2(320.0, 200.0))
            .build_ui_state(
                |ui, picked: &mut RowAction| {
                    let rect =
                        egui::Rect::from_min_size(egui::pos2(8.0, 8.0), egui::vec2(200.0, 24.0));
                    let anchor = ui.interact(rect, ui.id().with("else"), egui::Sense::click());
                    if let Some(action) = crate::widgets::rect_context_menu(
                        ui,
                        ui.id().with("else-menu"),
                        rect,
                        Some(&anchor),
                        else_folder_menu,
                    ) {
                        if action != RowAction::None {
                            *picked = action;
                        }
                    }
                },
                RowAction::None,
            );
        harness.run_steps(2);
        let pos = egui::pos2(40.0, 16.0);
        let input = harness.input_mut();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
        let input = harness.input_mut();
        input.events.push(egui::Event::PointerMoved(pos));
        input.events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        harness.run_steps(1);
        assert!(harness.query_by_label("Delete").is_none());
        harness.get_by_label(MENU_DISABLE).click_accesskit();
        harness.run();
        assert_eq!(*harness.state(), RowAction::HideElse);
    }
}
