use super::searchable::searchable_combo;
use super::*;
use crate::widgets::{FieldLabel, TextWidth};
use egui;

#[test]
fn fill_row_keeps_trailing_inside_pane_and_parent_unwidened() {
    const PANE_W: f32 = 300.0;
    let ctx = egui::Context::default();
    ctx.run_ui(egui::RawInput::default(), |ui| {
        let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(PANE_W, 200.0));
        let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
        let mut text = String::new();
        let mut button = egui::Rect::NOTHING;
        let field = fill_row(
            &mut pane_ui,
            |ui| button = ui.add(crate::widgets::Button::text("Refresh")).rect,
            |ui| {
                ui.add(
                    crate::widgets::TextEdit::singleline(&mut text)
                        .width(crate::widgets::TextWidth::Fixed(f32::INFINITY)),
                )
                .rect
            },
        );
        assert!(
            button.right() <= pane.right() + 0.5,
            "{button:?} past {pane:?}"
        );
        assert!(
            field.right() <= button.left(),
            "{field:?} overlaps {button:?}"
        );
        assert!(
            pane_ui.min_rect().width() <= PANE_W + 0.5,
            "row widened parent to {}",
            pane_ui.min_rect().width()
        );
    })
    .drop_without_applying_deltas();
}

#[test]
fn searchable_combo_focuses_search_once_and_keeps_query() {
    use egui_kittest::kittest::Queryable;

    let options = vec!["apple".to_string(), "banana".to_string()];
    let mut harness = egui_kittest::Harness::new_ui_state(
        |ui, value: &mut String| {
            searchable_combo(
                ui,
                "fruit",
                value,
                SearchableComboOpts {
                    options: &options,
                    empty_text: "Pick",
                    none_label: None,
                    width: None,
                    on_option_hover: None,
                    option_icon: None,
                    closed_icon: true,
                    option_label: None,
                },
            );
        },
        String::new(),
    );
    harness.run();
    harness.get_by_role(egui::accesskit::Role::ComboBox).click();
    harness.run();

    // Re-requesting focus every frame interrupts IME, which flickers the Android keyboard.
    for _ in 0..3 {
        harness.step();
        let ime = harness.output().platform_output.ime.as_ref();
        assert!(ime.is_some(), "search field should own the IME");
        assert!(
            !ime.is_some_and(|i| i.should_interrupt_composition),
            "focus re-requested while the popup stays open"
        );
    }

    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("ban");
    harness.run();
    assert!(harness.query_by_label("banana").is_some());
    assert!(
        harness.query_by_label("apple").is_none(),
        "query should persist across frames"
    );
}

/// An existing button is the closed face; the popup filters and closes on a pick.
#[test]
fn searchable_combo_popup_filters_from_icon_and_closes_on_pick() {
    use egui_kittest::kittest::Queryable;

    let options = vec!["apple".to_string(), "banana".to_string()];
    let mut harness = crate::widgets::test_util::harness_ui(
        [360.0, 280.0],
        |ui, value: &mut String| {
            let resp = ui.add(crate::widgets::Button::text("Programs"));
            searchable_combo_popup(
                ui,
                &resp,
                value,
                SearchableComboOpts {
                    options: &options,
                    empty_text: "Pick",
                    none_label: None,
                    width: None,
                    on_option_hover: None,
                    option_icon: None,
                    closed_icon: false,
                    option_label: None,
                },
            );
        },
        String::new(),
    );
    harness.run();
    assert!(harness.query_by_label("Search…").is_none());
    harness.get_by_label("Programs").click();
    harness.run();
    harness.get_by_label("apple");
    harness
        .get_by_role(egui::accesskit::Role::TextInput)
        .type_text("ban");
    harness.run();
    assert!(harness.query_by_label("banana").is_some());
    assert!(
        harness.query_by_label("apple").is_none(),
        "popup query should hide non-matches"
    );
    harness.get_by_label("banana").click();
    harness.run();
    assert_eq!(harness.state(), "banana");
    assert!(
        harness.query_by_label("Search…").is_none(),
        "picking an option closes the popup"
    );
}

/// String fields get the same S-stroke steppers as `num_entry`: active
/// while the text is a pure integer, steps clamped to range.
#[test]
fn text_edit_steppers_step_and_clamp_integers() {
    use egui_kittest::kittest::Queryable;

    let mut h = crate::widgets::test_util::harness_ui(
        [200.0, 60.0],
        |ui, v: &mut String| {
            ui.add(
                crate::widgets::TextEdit::singleline(v)
                    .width(TextWidth::Fixed(80.0))
                    .steppers(1..=9),
            );
        },
        "8".to_owned(),
    );
    h.run_steps(2);
    h.get_by_label("Increment").click();
    h.run_steps(2);
    assert_eq!(h.state().as_str(), "9");
    h.get_by_label("Increment").click();
    h.run_steps(2);
    assert_eq!(h.state().as_str(), "9", "clamped at range end");
    h.get_by_label("Decrement").click();
    h.run_steps(2);
    assert_eq!(h.state().as_str(), "8");
}

/// The trailing eraser clears the query and reports `changed`; without
/// `clearable` no eraser exists.
#[test]
fn search_field_clear_button_empties_query() {
    use egui_kittest::kittest::Queryable;

    let mut h = crate::widgets::test_util::harness_ui(
        [300.0, 40.0],
        |ui, v: &mut String| {
            search_field(
                ui,
                v,
                SearchFieldOpts {
                    hint: "Filter…",
                    focus_id: None,
                    clearable: true,
                    stable_id: Some(egui::Id::new("test_search")),
                    trailing: None,
                    ..Default::default()
                },
            );
        },
        "abc".to_owned(),
    );
    h.run_steps(2);
    let clear = h.get_by_label("Clear search");
    assert!(
        clear.rect().right() <= 300.0 + 1.0,
        "clear icon fell outside the search pair: {:?}",
        clear.rect()
    );
    clear.click();
    h.run_steps(2);
    assert_eq!(h.state().as_str(), "");
}

/// The extra icon is a slot inside the search pair, after the clear eraser,
/// not a sibling button past the frame. Empty query hides the eraser; the
/// trailing icon stays.

#[test]
fn search_trailing_click_is_reported() {
    use egui_kittest::kittest::Queryable;

    let mut h = crate::widgets::test_util::harness_ui(
        [300.0, 40.0],
        |ui, frames: &mut Vec<bool>| {
            let mut value = String::new();
            let out = search_field(
                ui,
                &mut value,
                SearchFieldOpts {
                    hint: "Filter…",
                    focus_id: None,
                    clearable: true,
                    stable_id: Some(egui::Id::new("trail_click")),
                    trailing: Some(SearchTrailing {
                        glyph: egui_phosphor::regular::PLUS,
                        tip: "New macro",
                        tone: crate::widgets::ButtonTone::Start,
                    }),
                    ..Default::default()
                },
            );
            frames.push(out.trailing_clicked);
        },
        Vec::new(),
    );
    h.run_steps(2);
    let before = h.state().len();
    assert!(
        h.state().iter().all(|clicked| !clicked),
        "trailing icon clicked before the pointer press"
    );
    h.get_by_label("New macro").click();
    h.run_steps(3);
    assert!(
        h.state()[before..].contains(&true),
        "trailing icon click should be reported"
    );
}

/// `{var}`/text content isn't steppable — no zones are registered.
#[test]
fn text_edit_steppers_hide_for_non_integers() {
    use egui_kittest::kittest::Queryable;

    for value in ["{x}", "abc", ""] {
        let mut h = crate::widgets::test_util::harness_ui(
            [200.0, 60.0],
            |ui, v: &mut String| {
                ui.add(
                    crate::widgets::TextEdit::singleline(v)
                        .width(TextWidth::Fixed(80.0))
                        .steppers(1..=9),
                );
            },
            value.to_owned(),
        );
        h.run_steps(2);
        assert_eq!(
            h.query_all_by_label("Increment").count(),
            0,
            "steppers shown for {value:?}"
        );
    }
}

#[test]
fn text_edit_hint_is_accesskit_name() {
    use egui_kittest::kittest::Queryable;

    let mut harness = crate::widgets::test_util::harness_ui(
        [300.0, 40.0],
        |ui, value: &mut String| {
            let _ = ui.add(
                crate::widgets::TextEdit::singleline(value)
                    .id(egui::Id::new("hint_labeled_test"))
                    .hint("Search Points…")
                    .width(TextWidth::Fixed(120.0)),
            );
        },
        String::new(),
    );
    harness.run_steps(2);
    assert!(
        harness.query_by_label("Search Points…").is_some(),
        "hint must be the AccessKit name"
    );
    let field = harness.get_by_label("Search Points…");
    field.focus();
    harness.run_steps(1);
    harness.get_by_label("Search Points…").type_text("zzz");
    harness.run_steps(2);
    assert_eq!(harness.state().as_str(), "zzz");
}

#[test]
fn text_field_name_width_hugs_text() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let mut short = String::from("A");
    let mut long = String::from("AVeryLongCatalogEntityName");
    let mut short_w = 0.0;
    let mut long_w = 0.0;
    let mut floor = 0.0;
    ctx.run_ui(egui::RawInput::default(), |ui| {
        floor = name_edit_floor(ui);
        short_w = name_edit_width(ui, &short, "");
        long_w = name_edit_width(ui, &long, "");
        text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", ""),
            &mut short,
            TextWidth::Name,
        );
        text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", ""),
            &mut long,
            TextWidth::Name,
        );
    })
    .drop_without_applying_deltas();
    assert!(short_w >= floor);
    assert!(
        long_w > short_w + 8.0,
        "longer name should request a wider edit ({long_w} vs {short_w})"
    );
}

#[derive(Default)]
struct AppearState {
    shown: bool,
    blur: bool,
    focused: bool,
}

/// `focus_id` focuses the field when it appears — not again while it stays
/// shown, and again after a frame without it (surface closed and reopened).
#[test]
fn search_field_focuses_when_it_appears() {
    let mut h = crate::widgets::test_util::harness_ui(
        [300.0, 40.0],
        |ui, s: &mut AppearState| {
            if !s.shown {
                s.focused = false;
                return;
            }
            let mut value = String::new();
            let out = search_field(
                ui,
                &mut value,
                SearchFieldOpts {
                    hint: "Filter…",
                    focus_id: Some(egui::Id::new("appear_test")),
                    clearable: false,
                    stable_id: Some(egui::Id::new("appear_field")),
                    trailing: None,
                    ..Default::default()
                },
            );
            if std::mem::take(&mut s.blur) {
                out.response.surrender_focus();
            }
            s.focused = out.response.has_focus();
        },
        AppearState {
            shown: true,
            ..Default::default()
        },
    );
    h.run_steps(2);
    assert!(h.state().focused, "first paint focuses");

    h.state_mut().blur = true;
    h.run_steps(3);
    assert!(
        !h.state().focused,
        "a field that stays shown is not refocused"
    );

    h.state_mut().shown = false;
    h.run_steps(2);
    h.state_mut().shown = true;
    h.run_steps(2);
    assert!(h.state().focused, "reappearing focuses again");
}

#[derive(Default)]
struct ShortcutState {
    query: String,
    other: String,
    focus_other: bool,
    search_focused: bool,
}

/// `shortcuts` lets `/` focus the search field — but not while another field
/// in the window owns the keyboard (the slash is typed there instead).
#[test]
fn search_shortcut_focuses_field_unless_another_field_has_focus() {
    let mut h = crate::widgets::test_util::harness_ui(
        [300.0, 80.0],
        |ui, s: &mut ShortcutState| {
            let other = ui.add(crate::widgets::TextEdit::singleline(&mut s.other).hint("Other"));
            if std::mem::take(&mut s.focus_other) {
                other.request_focus();
            }
            let out = search_row(
                ui,
                &mut s.query,
                SearchFieldOpts {
                    hint: "Filter…",
                    stable_id: Some(egui::Id::new("shortcut_field")),
                    shortcuts: true,
                    ..Default::default()
                },
                None,
            );
            s.search_focused = out.response.has_focus();
        },
        ShortcutState::default(),
    );
    h.run_steps(2);
    assert!(!h.state().search_focused);
    crate::widgets::test_util::press_key(&mut h, egui::Key::Slash);
    h.run_steps(2);
    assert!(h.state().search_focused, "/ focuses the search");

    h.state_mut().focus_other = true;
    h.run_steps(2);
    assert!(!h.state().search_focused);
    crate::widgets::test_util::press_key(&mut h, egui::Key::Slash);
    h.run_steps(2);
    assert!(
        !h.state().search_focused,
        "/ must not steal focus from another field"
    );
}
