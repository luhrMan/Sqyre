//! Paired widget (sqyre-lite): semantic leading icon + widget + optional
//! trailing action slots in one shared frame.
//!
//! Every widget that renders an editable value goes inside a pair; display-only
//! widgets stay unpaired. Any widget kind is accepted in any slot.
//!
//! Minimal v1 modeled on `sqyre-app`'s `widgets::pair`, but standalone: only
//! `egui` natives, no `sqyre-widgets`. One rounded frame ([`UI_UNIT`] reserved
//! before layout; hover only changes color; width [`UI_UNIT`]),
//! text-edit fill, hairline
//! dividers between slots, inner chrome stripped so the pair reads as one
//! outline. Leading label icons are semantic: hover + AccessKit name = field
//! name. Trailing slots are actions.
//!
//! Paired-icon button: pressing/clicking the leading icon **activates/focuses
//! its paired widget** — `icon_gesture` on `lead_rect` -> `focus_following_widget`
//! (surrender + `FocusDirection::Next`) + `SurrenderFocusOn::Never` around the
//! paired widget, for **every** variant (shared `paint_pair`). Combo-menu
//! re-open not included. Deferred (sqyre-app parity, later): `wrap_unit` reflow
//! so icon + control never split across a wrapped row, `pair_row_height`.

use eframe::egui::{self, Color32, Stroke};

use crate::ui::ui_vars::UI_UNIT;

/// Leading icon + widget in one shared frame.
///
/// `leading` is a semantic label icon slot (see [`pair_label`]); `widget` is
/// any control. No trailing slots. See [`pair_icon`] / [`pair_slots`] for
/// trailing action slots.
pub fn pair_leading<R>(
    ui: &mut egui::Ui,
    mut leading: impl FnMut(&mut egui::Ui),
    mut widget: impl FnMut(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_slots(ui, &mut leading, &mut widget, &mut [])
}

/// Field icon + widget + field name, in one [`pair_leading`] frame.
///
/// `icon` is a semantic Phosphor/egui glyph standing in for a text label;
/// `name` is shown on hover and exposed as the accessible name. `widget` is
/// any data-input control.
pub fn pair_labeled<R>(
    ui: &mut egui::Ui,
    icon: &str,
    name: &str,
    mut widget: impl FnMut(&mut egui::Ui) -> R,
) -> egui::InnerResponse<R> {
    pair_leading(
        ui,
        |ui| {
            pair_label(ui, icon, name);
        },
        &mut widget,
    )
}

/// Leading slot, widget, and one trailing action slot in one frame.
pub fn pair_icon<R>(
    ui: &mut egui::Ui,
    mut leading: impl FnMut(&mut egui::Ui),
    mut widget: impl FnMut(&mut egui::Ui) -> R,
    mut trailing: impl FnMut(&mut egui::Ui),
) -> egui::InnerResponse<R> {
    let mut slots: [&mut dyn FnMut(&mut egui::Ui); 1] = [&mut trailing];
    pair_slots(ui, &mut leading, &mut widget, &mut slots)
}

/// Leading slot, widget, and any number of trailing action slots in one frame.
///
/// Each trailing closure is its own slot; a hairline sits in the gap before
/// it. Any widget is accepted in any slot.
pub fn pair_slots<R>(
    ui: &mut egui::Ui,
    mut leading: impl FnMut(&mut egui::Ui),
    mut widget: impl FnMut(&mut egui::Ui) -> R,
    trailing: &mut [&mut dyn FnMut(&mut egui::Ui)],
) -> egui::InnerResponse<R> {
    paint_pair(ui, &mut leading, &mut widget, trailing)
}

/// Paired-icon **button**: frameless [`crate::ui::sqyre_frameless_button`]
/// standing in for a field's text label; pressing it activates/focuses the
/// paired widget.
///
/// Hovering shows `name`; the accessible name is `name`; `egui::WidgetType::Button`.
/// Put it in the leading slot of a [`pair_leading`] / [`pair_labeled`] frame
/// so the glyph and the control share one frame.
pub fn pair_label(ui: &mut egui::Ui, icon: &str, name: &str) -> egui::Response {
    // Frameless button: the paired icon is itself a button that
    // activates/focuses its paired widget (see `paint_pair`). Hover + accessible
    // name = `name`. `paint_pair` reads `lead_rect`; no `note_icon_button_took_pointer`.
    super::sqyre_frameless_button(ui, icon, name)
}

fn paint_pair<R>(
    ui: &mut egui::Ui,
    leading: &mut dyn FnMut(&mut egui::Ui),
    widget: &mut dyn FnMut(&mut egui::Ui) -> R,
    trailing: &mut [&mut dyn FnMut(&mut egui::Ui)],
) -> egui::InnerResponse<R> {
    let mut prepared = egui::Frame::new()
        .stroke(Stroke::new(UI_UNIT, Color32::TRANSPARENT))
        .inner_margin(egui::Margin::same(UI_UNIT as i8))
        .begin(ui);
    strip_inner_chrome(&mut prepared.content_ui);

    let mut lead_rect = None;
    let mut widget_rect = egui::Rect::NOTHING;
    let mut trail_rects = Vec::with_capacity(trailing.len());
    let result = prepared
        .content_ui
        .horizontal(|ui| {
            let rect = ui.scope(|ui| leading(ui)).response.rect;
            lead_rect = Some(rect);
            // Paired-icon button -> activate/focus the paired widget.
            let gesture = icon_gesture(ui, rect);
            let saved_surrender = ui.ctx().options(|o| o.input_options.surrender_focus_on);
            if gesture.pressed {
                // Focus the control before it is built; keep it on release.
                focus_following_widget(ui);
            }
            if gesture.pressed || gesture.clicked {
                ui.ctx().options_mut(|o| {
                    o.input_options.surrender_focus_on = egui::SurrenderFocusOn::Never
                });
            }
            let scoped = ui.scope(|ui| widget(ui));
            if gesture.pressed || gesture.clicked {
                ui.ctx()
                    .options_mut(|o| o.input_options.surrender_focus_on = saved_surrender);
            }
            widget_rect = scoped.response.rect;
            let result = scoped.inner;
            for slot in trailing.iter_mut() {
                trail_rects.push(ui.scope(|ui| slot(ui)).response.rect);
            }
            result
        })
        .inner;

    let content_rect = prepared.content_ui.min_rect();
    let frame_rect = prepared.frame.widget_rect(content_rect);
    let enabled = ui.is_enabled();
    let hovered = enabled && ui.rect_contains_pointer(frame_rect);
    let visuals = if !enabled {
        &ui.visuals().widgets.noninteractive
    } else if hovered {
        &ui.visuals().widgets.hovered
    } else {
        &ui.visuals().widgets.inactive
    };
    let stroke = Stroke::new(UI_UNIT, visuals.bg_stroke.color);
    let divider = Stroke::new(UI_UNIT, visuals.bg_stroke.color);
    paint_dividers(ui, lead_rect, widget_rect, &trail_rects, divider);
    prepared.frame = prepared
        .frame
        .corner_radius(visuals.corner_radius)
        .fill(ui.visuals().text_edit_bg_color())
        .stroke(stroke);
    let response = prepared.end(ui);
    egui::InnerResponse::new(result, response)
}

/// Pointer went down, or finished a click, on the paired icon.
#[derive(Clone, Copy, Default)]
struct IconGesture {
    pressed: bool,
    clicked: bool,
}

fn icon_gesture(ui: &egui::Ui, rect: egui::Rect) -> IconGesture {
    if !ui.is_enabled() {
        return IconGesture::default();
    }
    ui.input(|i| {
        let on_icon = i
            .pointer
            .interact_pos()
            .is_some_and(|pos| rect.contains(pos));
        IconGesture {
            pressed: on_icon && i.pointer.primary_pressed(),
            clicked: on_icon && i.pointer.primary_clicked(),
        }
    })
}

/// Move keyboard focus to the next focusable widget painted after this call
/// (the paired widget); release-over-icon then keeps focus.
fn focus_following_widget(ui: &egui::Ui) {
    ui.memory_mut(|mem| {
        if let Some(id) = mem.focused() {
            mem.surrender_focus(id);
        }
        mem.move_focus(egui::FocusDirection::Next);
    });
}

/// Drop inner controls' boxes so the pair frame is the only outline.
fn strip_inner_chrome(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    visuals.text_edit_bg_color = Some(Color32::TRANSPARENT);
    for slot in [
        &mut visuals.widgets.noninteractive,
        &mut visuals.widgets.inactive,
        &mut visuals.widgets.hovered,
        &mut visuals.widgets.active,
        &mut visuals.widgets.open,
    ] {
        slot.bg_fill = Color32::TRANSPARENT;
        slot.weak_bg_fill = Color32::TRANSPARENT;
        slot.bg_stroke = Stroke::NONE;
    }
}

fn paint_dividers(
    ui: &egui::Ui,
    lead: Option<egui::Rect>,
    widget: egui::Rect,
    trail: &[egui::Rect],
    stroke: Stroke,
) {
    if let Some(lead) = lead {
        vline_between(ui, lead, widget, stroke);
    }
    let mut prev = widget;
    for slot in trail {
        vline_between(ui, prev, *slot, stroke);
        prev = *slot;
    }
}

fn vline_between(ui: &egui::Ui, left: egui::Rect, right: egui::Rect, stroke: Stroke) {
    let band = left.union(right);
    if band.height() <= UI_UNIT * 6.0 {
        return;
    }
    let x = (left.right() + right.left()) * 0.5;
    ui.painter().vline(
        x,
        (band.top() + UI_UNIT * 3.0)..=(band.bottom() - UI_UNIT * 3.0),
        stroke,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::ui_vars::UI_UNIT;

    fn run(add: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), add)
    }

    fn texts(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    fn filled_rects(output: &egui::FullOutput) -> usize {
        output
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => rect.fill.a() > 0,
                _ => false,
            })
            .count()
    }

    fn hairlines(output: &egui::FullOutput) -> usize {
        output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::LineSegment { .. }))
            .count()
    }

    #[test]
    fn pair_labeled_paints_semantic_icon_and_widget() {
        let output = run(|ui| {
            pair_labeled(ui, "X", "Name", |ui| {
                ui.label("value");
            });
        });
        let painted = texts(&output);
        assert!(
            painted.iter().any(|t| t.contains("value")),
            "widget content must paint: {painted:?}"
        );
        assert!(
            painted.iter().any(|t| t.contains('X')),
            "semantic icon must paint: {painted:?}"
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn pair_is_one_framed_unit_with_inner_chrome_stripped() {
        let output = run(|ui| {
            pair_labeled(ui, "X", "Name", |ui| {
                let mut text = String::from("editable");
                ui.text_edit_singleline(&mut text);
            });
        });
        assert_eq!(
            filled_rects(&output),
            1,
            "only the shared pair frame may fill; inner widget chrome stripped"
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn pair_icon_renders_trailing_slot_with_hairline() {
        let output = run(|ui| {
            pair_icon(
                ui,
                |ui| {
                    pair_label(ui, "L", "field");
                },
                |ui| {
                    ui.label("value");
                },
                |ui| {
                    ui.label("clear");
                },
            );
        });
        let painted = texts(&output);
        assert!(painted.iter().any(|t| t.contains("clear")), "{painted:?}");
        // One hairline before the trailing slot, one after the leading slot.
        assert!(hairlines(&output) >= 1, "no hairline dividers painted");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn pair_slots_accepts_any_widget_and_any_number_of_trailing_slots() {
        let output = run(|ui| {
            let mut text = String::new();
            let mut checked = false;
            let mut amount = 1.0_f32;
            let mut first = |ui: &mut egui::Ui| {
                ui.label("t1");
            };
            let mut second = |ui: &mut egui::Ui| {
                ui.label("t2");
            };
            let mut trailing: [&mut dyn FnMut(&mut egui::Ui); 2] = [&mut first, &mut second];
            pair_slots(
                ui,
                |ui| {
                    pair_label(ui, "F", "field");
                },
                |ui| {
                    // Any widget kind is accepted; nothing restricts the slot.
                    ui.text_edit_singleline(&mut text);
                    ui.checkbox(&mut checked, "");
                    ui.add(egui::Slider::new(&mut amount, 0.0..=2.0));
                },
                &mut trailing,
            );
        });
        let painted = texts(&output);
        assert!(painted.iter().any(|t| t.contains("t1")), "{painted:?}");
        assert!(painted.iter().any(|t| t.contains("t2")), "{painted:?}");
        assert!(
            hairlines(&output) >= 3,
            "leading + per-trailing hairlines expected, got {}",
            hairlines(&output)
        );
        output.drop_without_applying_deltas();
    }

    #[test]
    fn paired_icon_is_a_frameless_button() {
        let output = run(|ui| {
            pair_label(ui, "X", "field");
        });
        let painted = texts(&output);
        assert!(
            painted.iter().any(|t| t.contains('X')),
            "icon glyph paints: {painted:?}"
        );
        // frameless button paints no resting background of its own
        let filled = output
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => rect.fill.a() > 0,
                _ => false,
            })
            .count();
        assert_eq!(filled, 0, "resting paired icon button has no background");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn icon_gesture_is_idle_without_pointer_on_icon() {
        let ctx = egui::Context::default();
        let mut gesture = IconGesture::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            gesture = icon_gesture(
                ui,
                egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(10.0, 10.0)),
            );
        })
        .drop_without_applying_deltas();
        assert!(
            !gesture.pressed && !gesture.clicked,
            "no pointer on icon ⇒ idle"
        );
    }

    #[test]
    fn frame_stroke_width_tracks_ui_unit() {
        let output = run(|ui| {
            pair_labeled(ui, "X", "Name", |ui| {
                ui.label("v");
            });
        });
        let frame = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) if rect.fill.a() > 0 => Some(rect),
                _ => None,
            })
            .expect("paired frame paints a filled rect");
        assert_eq!(frame.stroke.width, UI_UNIT, "frame stroke width == UI_UNIT");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn divider_stroke_width_tracks_ui_unit() {
        let output = run(|ui| {
            pair_leading(
                ui,
                |ui| {
                    pair_label(ui, "L", "field");
                },
                |ui| {
                    ui.label("value");
                },
            );
        });
        let hairline = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::LineSegment { stroke, .. } => Some(stroke.width),
                _ => None,
            })
            .expect("hairline divider paints a line segment");
        assert_eq!(hairline, UI_UNIT, "hairline width == UI_UNIT");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn pair_leading_without_trailing_paints_leading_hairline() {
        let output = run(|ui| {
            pair_leading(
                ui,
                |ui| {
                    pair_label(ui, "L", "field");
                },
                |ui| {
                    ui.label("value");
                },
            );
        });
        assert!(hairlines(&output) >= 1, "no leading hairline painted");
        output.drop_without_applying_deltas();
    }
}
