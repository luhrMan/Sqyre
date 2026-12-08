//! Right-aligned dialog footers: confirm / cancel, multi-choice, Save, dismiss,
//! and the Esc / Enter rules they share.

use super::button::{Button, ButtonTone};
use super::glow::dirty_action_button;

/// Right-anchored button strip that claims its height and its buttons' width.
///
/// `with_layout(right_to_left)` would report the whole offered width as
/// `min_size`, stretching auto-sized dialogs; the buttons paint into a child
/// anchored to the right edge, and the parent then allocates one row of the
/// buttons' width so an auto-sized dialog grows to include them.
pub(crate) fn right_button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // Clip is paint bound, `max_rect` layout bound.
    let right = ui.max_rect().right().min(ui.clip_rect().right());
    let h = ui.spacing().interact_size.y;
    let top = ui.cursor().min.y;
    let strip = egui::Rect::from_min_max(
        ui.cursor().min,
        egui::pos2(right.max(ui.cursor().min.x + 1.0), top + h),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    add(&mut row);
    let used = row.min_rect();
    ui.allocate_space(egui::vec2(used.width(), used.height().max(h)));
}

/// Outcome of a confirm + cancel row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmCancel {
    None,
    Confirm,
    Cancel,
}

/// Visual role for a confirm-choice button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmKind {
    /// Neutral primary (Overwrite, Yes, Add, …).
    Primary,
    /// Destructive primary (Delete, …).
    Destructive,
}

/// Outcome of a multi-choice confirm row (Cancel + labeled choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConfirmChoice {
    None,
    Cancel,
    /// Index into the choices slice.
    Choice(usize),
}

/// Consume Esc only when `ui` is in the top window / popup (or a tooltip), so one
/// press closes one surface instead of whichever window painted first.
pub(crate) fn consume_escape(ui: &mut egui::Ui) -> bool {
    crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Esc that clears a non-empty `query` first. True only for an Esc that found
/// `query` already empty — the caller's next step (close, release focus).
pub(crate) fn escape_clears(ui: &mut egui::Ui, query: &mut String) -> bool {
    if !consume_escape(ui) {
        return false;
    }
    if query.is_empty() {
        return true;
    }
    query.clear();
    false
}

/// Esc → cancel; Enter → confirm when `enter_confirms`, this surface is the top
/// window and no focused widget inside it owns the key. Keys are consumed so
/// they do not leak.
fn poll_confirm_keys(ui: &mut egui::Ui, enter_confirms: bool) -> ConfirmCancel {
    if consume_escape(ui) {
        ConfirmCancel::Cancel
    } else if enter_confirms && consume_window_enter(ui) {
        ConfirmCancel::Confirm
    } else {
        ConfirmCancel::None
    }
}

/// Enter meant for this window's default action: it is the top layer and no
/// widget in it holds the keyboard. Consumed when taken.
fn consume_window_enter(ui: &mut egui::Ui) -> bool {
    crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && !crate::layout::focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
}

/// What a [`save_button`] did this frame.
pub(crate) struct SaveButton {
    pub(crate) response: egui::Response,
    /// Clicked, or Enter while enabled when the button takes Enter.
    pub(crate) save: bool,
}

/// The one Save-style control (Save, Apply): it glows while `enabled`
/// (dirty, valid pending work). With `enter`, Enter also saves while enabled,
/// this window is on top, and no widget in it holds the keyboard. Esc stays
/// with the surface.
pub(crate) fn save_button(
    ui: &mut egui::Ui,
    label: &str,
    enabled: bool,
    enter: bool,
) -> SaveButton {
    let response = dirty_action_button(ui, label, enabled);
    let save = response.clicked() || (enter && enabled && consume_window_enter(ui));
    SaveButton { response, save }
}

fn confirm_button(ui: &mut egui::Ui, label: &str, kind: ConfirmKind) -> egui::Response {
    let tone = match kind {
        ConfirmKind::Primary => ButtonTone::Default,
        ConfirmKind::Destructive => ButtonTone::Danger,
    };
    ui.add(Button::text(label).tone(tone))
}

/// Red `✕` cancel beside a green `✓` confirm at the right edge — the icon pair
/// reads as no / yes. `confirm_label` is the action verb (**Delete**,
/// **Overwrite**, …), kept as the check button's hover text and AccessKit name.
/// `Enter` confirms and `Esc` cancels.
pub(crate) fn confirm_cancel_row(
    ui: &mut egui::Ui,
    confirm_label: &str,
    ready: bool,
) -> ConfirmCancel {
    let mut out = confirm_cancel_buttons(ui, confirm_label, ready);
    if out == ConfirmCancel::None {
        out = poll_confirm_keys(ui, ready);
    }
    out
}

/// [`confirm_cancel_row`] without Enter / Esc, for prompts that record those
/// keys. Confirm is enabled while `ready`.
pub(crate) fn confirm_cancel_buttons(
    ui: &mut egui::Ui,
    confirm_label: &str,
    ready: bool,
) -> ConfirmCancel {
    let mut out = ConfirmCancel::None;
    right_button_row(ui, |ui| {
        ui.add_enabled_ui(ready, |ui| {
            if ui.add(Button::confirm(confirm_label)).clicked() {
                out = ConfirmCancel::Confirm;
            }
        });
        if ui.add(Button::cancel("Cancel")).clicked() {
            out = ConfirmCancel::Cancel;
        }
    });
    out
}

/// Cancel + one or more labeled choice buttons, right-aligned.
///
/// `Esc` → Cancel. `Enter` → `enter_choice` when `Some`.
pub(crate) fn confirm_choice_row(
    ui: &mut egui::Ui,
    choices: &[(&str, ConfirmKind)],
    enter_choice: Option<usize>,
) -> ConfirmChoice {
    let mut out = ConfirmChoice::None;
    right_button_row(ui, |ui| {
        for (i, (label, kind)) in choices.iter().enumerate().rev() {
            if confirm_button(ui, label, *kind).clicked() {
                out = ConfirmChoice::Choice(i);
            }
        }
        if ui.add(Button::cancel("Cancel")).clicked() {
            out = ConfirmChoice::Cancel;
        }
    });
    if out == ConfirmChoice::None {
        let enter_choice = enter_choice.filter(|i| *i < choices.len());
        match poll_confirm_keys(ui, enter_choice.is_some()) {
            ConfirmCancel::Cancel => out = ConfirmChoice::Cancel,
            ConfirmCancel::Confirm => out = enter_choice.map_or(out, ConfirmChoice::Choice),
            ConfirmCancel::None => {}
        }
    }
    out
}

/// Right-aligned [`save_button`] labeled `label`, plus Esc as cancel — every
/// surface that uses this row also has a window ✕ / ◂ Back, so no painted
/// Cancel repeats it. [`ConfirmCancel::Confirm`] means Save.
pub(crate) fn save_row(ui: &mut egui::Ui, label: &str, save_enabled: bool) -> ConfirmCancel {
    paint_save_row(ui, label, save_enabled).0
}

/// Shared paint path for [`save_row`]; also returns the Save rect for tests.
fn paint_save_row(
    ui: &mut egui::Ui,
    label: &str,
    save_enabled: bool,
) -> (ConfirmCancel, egui::Rect) {
    let mut out = ConfirmCancel::None;
    let mut save_rect = egui::Rect::NOTHING;
    let mut add = |ui: &mut egui::Ui| {
        let save = save_button(ui, label, save_enabled, true);
        save_rect = save.response.rect;
        if save.save {
            out = ConfirmCancel::Confirm;
        }
    };
    // A right-to-left row (beside a Close) is joined as is; a left-to-right
    // row gives Save its right end; otherwise Save takes one row of its own.
    match ui.layout().main_dir() {
        egui::Direction::RightToLeft => add(ui),
        egui::Direction::LeftToRight => {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), add);
        }
        egui::Direction::TopDown | egui::Direction::BottomUp => right_button_row(ui, add),
    }
    if out == ConfirmCancel::None && consume_escape(ui) {
        out = ConfirmCancel::Cancel;
    }
    (out, save_rect)
}

/// Cancel-only footer for record / dismiss-only dialogs **without** a title-bar
/// close control (borderless / viewport chrome). Titled `show_floater`
/// windows use the title-bar ✕ plus Esc instead — do not paint a Cancel twin.
///
/// Right-aligned like [`confirm_cancel_row`] (Cancel at the right edge). When
/// `esc_dismisses`, Esc is consumed as Cancel (same path as confirms). Pass
/// `false` when Escape is a recordable key (single-key record modal).
pub(crate) fn dismiss_row(ui: &mut egui::Ui, esc_dismisses: bool) -> bool {
    let mut cancel = false;
    right_button_row(ui, |ui| {
        if ui.add(crate::widgets::Button::cancel("Cancel")).clicked() {
            cancel = true;
        }
    });
    if !cancel && esc_dismisses && consume_escape(ui) {
        cancel = true;
    }
    cancel
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_util::key_down;
    use egui::{Key, RawInput};

    /// First Esc clears the query; the next reports it was already empty.
    #[test]
    fn escape_clears_the_query_before_reporting_empty() {
        let ctx = egui::Context::default();
        let mut query = "abc".to_owned();
        let esc = |query: &mut String| {
            let mut hit = false;
            crate::widgets::test_util::paint(
                &ctx,
                RawInput {
                    events: vec![key_down(Key::Escape)],
                    ..Default::default()
                },
                |ui| hit = escape_clears(ui, query),
            );
            hit
        };
        assert!(!esc(&mut query));
        assert!(query.is_empty());
        assert!(esc(&mut query));
    }

    #[test]
    fn confirm_row_right_aligns_without_inflating_width() {
        let ctx = egui::Context::default();
        let mut min_right = f32::NAN;
        let mut min_bottom = f32::NAN;
        let mut content_right = f32::NAN;
        ctx.run_ui(RawInput::default(), |ui| {
            ui.set_max_width(320.0);
            ui.label("Delete it?");
            assert_eq!(confirm_cancel_row(ui, "Delete", true), ConfirmCancel::None);
            min_right = ui.min_rect().right();
            min_bottom = ui.min_rect().bottom();
            content_right = ui.max_rect().right();
        })
        .drop_without_applying_deltas();
        // The row only claims its height: auto-sized dialogs must not widen to
        // the offered rect just to host right-aligned buttons.
        assert!(
            min_right < content_right - 200.0,
            "row min width must not reach the right edge ({min_right} vs {content_right})"
        );
        let button_right = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .get_layer(egui::LayerId::background())
                .filter(|w| w.sense.senses_click())
                .map(|w| w.rect.right())
                .fold(f32::NEG_INFINITY, f32::max)
        });
        assert!(
            button_right >= content_right - 1.0,
            "confirm button must anchor to the right edge ({button_right} vs {content_right})"
        );
        // ...but it does claim its height, so the dialog grows to hold it.
        let button_bottom = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .get_layer(egui::LayerId::background())
                .filter(|w| w.sense.senses_click())
                .map(|w| w.rect.bottom())
                .fold(f32::NEG_INFINITY, f32::max)
        });
        assert!(
            min_bottom >= button_bottom,
            "row must claim its height ({min_bottom} vs button bottom {button_bottom})"
        );
    }

    #[test]
    fn confirm_cancel_row_enter_confirms_and_escape_cancels() {
        let ctx = egui::Context::default();
        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_cancel_row(ui, "Continue", true),
                ConfirmCancel::Confirm
            );
        })
        .drop_without_applying_deltas();

        let mut escape = RawInput::default();
        escape.events.push(key_down(Key::Escape));
        ctx.run_ui(escape, |ui| {
            assert_eq!(
                confirm_cancel_row(ui, "Continue", true),
                ConfirmCancel::Cancel
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn confirm_choice_row_enter_selects_enter_choice() {
        let choices = [
            ("Overwrite", ConfirmKind::Destructive),
            ("Merge", ConfirmKind::Primary),
        ];
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(0)),
                ConfirmChoice::None
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(0)),
                ConfirmChoice::Choice(0)
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, Some(1)),
                ConfirmChoice::Choice(1)
            );
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(
                confirm_choice_row(ui, &choices, None),
                ConfirmChoice::None,
                "Enter with no enter_choice must not pick a button"
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn save_row_places_save_at_right_edge() {
        let ctx = egui::Context::default();
        let mut save_max_x = f32::NAN;
        let mut content_max_x = f32::NAN;
        ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(320.0);
            let (outcome, save_rect) = paint_save_row(ui, "Save", true);
            assert_eq!(outcome, ConfirmCancel::None);
            save_max_x = save_rect.max.x;
            content_max_x = ui.max_rect().max.x;
        })
        .drop_without_applying_deltas();
        assert!(
            save_max_x >= content_max_x - 1.0,
            "Save ({save_max_x}) must be right-aligned (content max {content_max_x})"
        );
    }

    /// In a column, Save takes one control row, not the rest of the column
    /// (a measured footer below a body would otherwise grow every frame).
    #[test]
    fn save_row_in_a_column_is_one_row_tall() {
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            let top = ui.cursor().min.y;
            let _ = save_row(ui, "Save", true);
            let used = ui.cursor().min.y - top;
            let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            assert!(used <= row + 0.5, "save_row used {used}px, row is {row}px");
        })
        .drop_without_applying_deltas();
    }

    /// `enter: false` (Apply) leaves Enter alone; `enter: true` saves on it.
    #[test]
    fn save_button_takes_enter_only_when_asked() {
        let ctx = egui::Context::default();
        ctx.run_ui(enter_press(), |ui| {
            assert!(!save_button(ui, "Apply", true, false).save);
            assert!(save_button(ui, "Save", true, true).save);
        })
        .drop_without_applying_deltas();
        ctx.run_ui(enter_press(), |ui| {
            assert!(
                !save_button(ui, "Save", false, true).save,
                "a disabled Save ignores Enter"
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn save_row_esc_cancels_enter_saves_when_enabled() {
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |ui| {
            assert_eq!(save_row(ui, "Save", false), ConfirmCancel::None);
        })
        .drop_without_applying_deltas();

        let mut esc = RawInput::default();
        esc.events.push(key_down(Key::Escape));
        ctx.run_ui(esc, |ui| {
            assert_eq!(save_row(ui, "Save", true), ConfirmCancel::Cancel);
        })
        .drop_without_applying_deltas();

        ctx.run_ui(enter_press(), |ui| {
            assert_eq!(save_row(ui, "Save", true), ConfirmCancel::Confirm);
            assert_eq!(save_row(ui, "Save", false), ConfirmCancel::None);
        })
        .drop_without_applying_deltas();
    }

    /// Enter must reach the top window even while a widget in a lower layer
    /// still holds focus (`egui_wants_keyboard_input` is global and used to
    /// swallow the keypress for every surface).
    #[test]
    #[expect(clippy::disallowed_methods, reason = "bare windows stack test layers")]
    fn enter_saves_top_window_despite_background_focus() {
        let ctx = egui::Context::default();
        let mut bg_id = None;
        let mut out = ConfirmCancel::None;
        // Two warmup frames so the widgets exist in `prev_pass.widgets`.
        for _ in 0..2 {
            ctx.run_ui(RawInput::default(), |ui| {
                bg_id = Some(ui.add(crate::widgets::Button::text("background")).id);
                let ctx = ui.ctx().clone();
                egui::Window::new("modal").show(&ctx, |ui| {
                    out = save_row(ui, "Save", true);
                });
            })
            .drop_without_applying_deltas();
        }
        ctx.memory_mut(|m| m.request_focus(bg_id.unwrap()));
        ctx.run_ui(enter_press(), |ui| {
            let _ = ui.add(crate::widgets::Button::text("background"));
            let ctx = ui.ctx().clone();
            egui::Window::new("modal").show(&ctx, |ui| {
                out = save_row(ui, "Save", true);
            });
        })
        .drop_without_applying_deltas();
        assert_eq!(out, ConfirmCancel::Confirm);
    }

    /// A focused widget *inside* the window owns Enter (activation/text), so
    /// the footer must not double-fire.
    #[test]
    #[expect(clippy::disallowed_methods, reason = "bare windows stack test layers")]
    fn enter_does_not_save_while_widget_in_window_is_focused() {
        let ctx = egui::Context::default();
        let mut inside_id = None;
        let mut out = ConfirmCancel::None;
        for _ in 0..2 {
            ctx.run_ui(RawInput::default(), |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("modal").show(&ctx, |ui| {
                    inside_id = Some(ui.add(crate::widgets::Button::text("inside")).id);
                    out = save_row(ui, "Save", true);
                });
            })
            .drop_without_applying_deltas();
        }
        ctx.memory_mut(|m| m.request_focus(inside_id.unwrap()));
        ctx.run_ui(enter_press(), |ui| {
            let ctx = ui.ctx().clone();
            egui::Window::new("modal").show(&ctx, |ui| {
                let _ = ui.add(crate::widgets::Button::text("inside"));
                out = save_row(ui, "Save", true);
            });
        })
        .drop_without_applying_deltas();
        assert_eq!(out, ConfirmCancel::None);
    }

    /// With two overlapping windows, only the top one gets Enter-to-save.
    #[test]
    fn enter_saves_only_the_top_window() {
        #[expect(clippy::disallowed_methods, reason = "bare windows stack test layers")]
        fn frame(ctx: &egui::Context, input: RawInput) -> (ConfirmCancel, ConfirmCancel) {
            let mut hits = (ConfirmCancel::None, ConfirmCancel::None);
            ctx.run_ui(input, |ui| {
                let ctx = ui.ctx().clone();
                egui::Window::new("lower").show(&ctx, |ui| {
                    hits.0 = save_row(ui, "Save", true);
                });
                egui::Window::new("upper").show(&ctx, |ui| {
                    hits.1 = save_row(ui, "Save", true);
                });
            })
            .drop_without_applying_deltas();
            hits
        }

        let ctx = egui::Context::default();
        for _ in 0..3 {
            assert_eq!(
                frame(&ctx, RawInput::default()),
                (ConfirmCancel::None, ConfirmCancel::None)
            );
        }
        assert_eq!(
            frame(&ctx, enter_press()),
            (ConfirmCancel::None, ConfirmCancel::Confirm)
        );
    }

    fn enter_press() -> RawInput {
        let mut input = RawInput::default();
        input.events.push(key_down(Key::Enter));
        input
    }
}
