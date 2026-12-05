use super::searchable::searchable_combo;
use super::*;
use eframe::egui;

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
            |ui| button = ui.button("Refresh").rect,
            |ui| {
                ui.add(egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY))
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
    let mut harness = egui_kittest::Harness::builder()
        .with_size([360.0, 280.0])
        .build_ui_state(
            |ui, value: &mut String| {
                let resp = ui.button("Programs");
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
fn num_text_edit_steps_and_clamps_integers() {
    use egui_kittest::kittest::Queryable;

    let mut h = egui_kittest::Harness::builder()
        .with_size([200.0, 60.0])
        .build_ui_state(
            |ui, v: &mut String| {
                crate::widgets::num_text_edit(ui, v, 80.0, 1..=9);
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

    let mut h = egui_kittest::Harness::builder()
        .with_size([300.0, 40.0])
        .build_ui_state(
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
fn search_trailing_icon_sits_inside_the_pair() {
    let ctx = egui::Context::default();
    let pane = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(360.0, 64.0));
    let plus = egui_phosphor::regular::PLUS;
    let clear_glyph = egui_phosphor::regular::ERASER;
    for (start, field_text) in [("query", "query"), ("", "Filter…")] {
        let mut value = start.to_owned();
        for pass in 0..2 {
            let out = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(400.0, 120.0),
                    )),
                    ..Default::default()
                },
                |ui| {
                    let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                    search_field(
                        &mut pane_ui,
                        &mut value,
                        SearchFieldOpts {
                            hint: "Filter…",
                            focus_id: None,
                            clearable: true,
                            stable_id: Some(egui::Id::new("trail_search")),
                            trailing: Some(SearchTrailing {
                                glyph: plus,
                                tip: "New macro",
                                color: Some(crate::theme::MACRO_START),
                            }),
                        },
                    );
                },
            );
            let text_rect = |needle: &str| {
                out.shapes.iter().find_map(|clipped| match &clipped.shape {
                    egui::Shape::Text(text) if text.galley.job.text == needle => {
                        Some(egui::Rect::from_min_size(text.pos, text.galley.size()))
                    }
                    _ => None,
                })
            };
            let field = text_rect(field_text).unwrap_or_else(|| panic!("missing {field_text}"));
            let add = text_rect(plus).expect("trailing glyph");
            let frame = out
                .shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    egui::Shape::Rect(rect)
                        if rect.fill.a() > 0
                            && rect.rect.contains(field.center())
                            && rect.rect.contains(add.center()) =>
                    {
                        Some(rect.rect)
                    }
                    _ => None,
                })
                .expect("pair frame around the field and the trailing icon");
            assert!(
                add.left() + 1.0 >= field.right(),
                "pass {pass} text {start:?} trailing icon overlaps the field: {field:?} {add:?}"
            );
            assert!(
                (add.center().y - field.center().y).abs() < 2.0,
                "pass {pass} text {start:?} trailing icon left the baseline: {field:?} {add:?}"
            );
            assert!(
                frame.right() <= pane.right() + 1.0,
                "pass {pass} text {start:?} pair past the pane: {frame:?}"
            );
            if start.is_empty() {
                assert!(
                    text_rect(clear_glyph).is_none(),
                    "clear glyph shown for an empty query"
                );
            } else {
                let clear = text_rect(clear_glyph).expect("clear glyph");
                assert!(
                    frame.contains(clear.center())
                        && clear.left() + 1.0 >= field.right()
                        && add.left() + 1.0 >= clear.right(),
                    "pass {pass} order should be field, clear, trailing: {field:?} {clear:?} {add:?}"
                );
            }
            out.drop_without_applying_deltas();
        }
    }
}

#[test]
fn search_trailing_click_is_reported() {
    use egui_kittest::kittest::Queryable;

    let mut h = egui_kittest::Harness::builder()
        .with_size([300.0, 40.0])
        .build_ui_state(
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
                            color: Some(crate::theme::MACRO_START),
                        }),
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
fn num_text_edit_hides_steppers_for_non_integers() {
    use egui_kittest::kittest::Queryable;

    for value in ["{x}", "abc", ""] {
        let mut h = egui_kittest::Harness::builder()
            .with_size([200.0, 60.0])
            .build_ui_state(
                |ui, v: &mut String| {
                    crate::widgets::num_text_edit(ui, v, 80.0, 1..=9);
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

/// Fill-width search must keep one width. A frame that spills past the pane
/// turns the overflow strip on and off, and the field jumps every frame.
#[test]
fn search_field_width_holds_across_frames() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);
    let pane_w = 360.0;
    for clearable_text in [String::new(), String::from("query")] {
        let mut value = clearable_text.clone();
        let mut widths = Vec::new();
        for frame in 0..8 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 400.0),
                )),
                time: Some(frame as f64 * 0.05),
                predicted_dt: 0.05,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(pane_w, 64.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                crate::widgets::show_overflow(&mut pane_ui, "search_stable", 1.0, |ui| {
                    let out = search_field(
                        ui,
                        &mut value,
                        SearchFieldOpts {
                            hint: "Filter…",
                            focus_id: None,
                            clearable: true,
                            stable_id: Some(egui::Id::new("stable_search")),
                            trailing: None,
                        },
                    );
                    widths.push(out.response.rect.width());
                });
                let row_right = pane_ui.min_rect().right();
                assert!(
                    row_right <= pane.right() + 1.0,
                    "frame {frame} text {value:?} row {row_right} past {}",
                    pane.right()
                );
            })
            .drop_without_applying_deltas();
        }
        let settled = widths[3];
        for (i, w) in widths.iter().enumerate().skip(3) {
            assert!(
                (w - settled).abs() < 0.75,
                "search width jitter frame {i} text {value:?}: {widths:?}"
            );
        }
    }
}

fn assert_vbar_on_stroke(gap: f32, bar_seen: bool, label: &str) {
    assert!(bar_seen, "{label} never painted a vertical scrollbar");
    assert!(gap >= 0.0, "{label} scrollbar past fill edge (gap={gap})");
    let want = 1.0 + f32::from(crate::theme::SCROLL_HOST_TRAILING);
    assert!(
        (gap - want).abs() < 1.5,
        "{label} scrollbar gap from window edge was {gap}, expected ~{want}"
    );
}

fn max_vbar_right(shapes: &[egui::epaint::ClippedShape], win: egui::Rect) -> f32 {
    shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r)
                if r.rect.width() <= 14.0
                    && r.rect.height() > 40.0
                    && r.rect.min.x >= win.left()
                    && r.rect.min.x <= win.right() + 8.0 =>
            {
                Some(r.rect.max.x)
            }
            _ => None,
        })
        .fold(f32::NEG_INFINITY, f32::max)
}

/// Combo list: bar on the fill edge, never past it (spacing-roles example map).
#[test]
fn combo_popup_scrollbar_stays_on_the_stroke() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    let mut gap = f32::NAN;
    let mut bar_seen = false;
    for frame in 0..8 {
        let open = frame > 0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            time: Some(frame as f64 * 0.1),
            predicted_dt: 0.1,
            ..Default::default()
        };
        let mut popup_id = egui::Id::NULL;
        let out = ctx.run_ui(input, |ui| {
            popup_id = ui
                .make_persistent_id(egui::IdSalt::new("combo_flush_btn"))
                .with("popup");
            if open {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
            let _ = show_combo_ui(
                ui,
                "combo_flush_btn",
                "Programs",
                ComboUiOpts {
                    width: Some(160.0),
                    height: Some(120.0),
                    ..Default::default()
                },
                |ui| {
                    for label in [
                        "Overlay",
                        "Items",
                        "Masks",
                        "Points",
                        "Search Areas",
                        "Atlases",
                        "Screen Cap",
                        "Match Check",
                        "Extra One",
                        "Extra Two",
                    ] {
                        let _ = ui.selectable_label(false, label);
                    }
                },
            );
        });
        if open {
            if let Some(win) = ctx.memory(|m| m.area_rect(popup_id)) {
                let bar_right = max_vbar_right(&out.shapes, win);
                if bar_right.is_finite() {
                    bar_seen = true;
                    gap = win.right() - bar_right;
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    assert_vbar_on_stroke(gap, bar_seen, "combo popup");
}

/// Program-selector shape: searchable popup bar stays inside the stroke.
#[test]
fn searchable_combo_popup_scrollbar_stays_on_the_stroke() {
    let ctx = egui::Context::default();
    crate::theme::apply(&ctx);

    let options: Vec<String> = (0..20).map(|i| format!("Program {i}")).collect();
    let mut value = String::from("Program 0");
    let mut gap = f32::NAN;
    let mut bar_seen = false;
    for frame in 0..8 {
        let open = frame > 0;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 480.0),
            )),
            time: Some(frame as f64 * 0.1),
            predicted_dt: 0.1,
            ..Default::default()
        };
        let mut popup_id = egui::Id::NULL;
        let out = ctx.run_ui(input, |ui| {
            let button = ui.button("Programs");
            popup_id = egui::Popup::default_response_id(&button);
            if open {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
            let _ = searchable_combo_popup(
                ui,
                &button,
                &mut value,
                SearchableComboOpts {
                    options: &options,
                    empty_text: "Pick",
                    none_label: None,
                    width: Some(200.0),
                    on_option_hover: None,
                    option_icon: None,
                    closed_icon: false,
                    option_label: None,
                },
            );
        });
        if open {
            if let Some(win) = ctx.memory(|m| m.area_rect(popup_id)) {
                let bar_right = max_vbar_right(&out.shapes, win);
                if bar_right.is_finite() {
                    bar_seen = true;
                    gap = win.right() - bar_right;
                }
            }
        }
        out.drop_without_applying_deltas();
    }
    assert_vbar_on_stroke(gap, bar_seen, "searchable combo popup");
}

#[test]
fn hint_labeled_text_edit_exposes_hint_as_accesskit_name() {
    use egui_kittest::kittest::Queryable;

    let mut harness = egui_kittest::Harness::builder()
        .with_size([300.0, 40.0])
        .build_ui_state(
            |ui, value: &mut String| {
                let _ = hint_labeled_text_edit(
                    ui,
                    value,
                    "Search Points…",
                    HintLabeledEditOpts {
                        id: Some(egui::Id::new("hint_labeled_test")),
                        desired_width: Some(120.0),
                        enabled: true,
                    },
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
fn name_text_field_hugs_text_via_name_edit_width() {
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
        name_text_field(ui, egui_phosphor::regular::TEXT_T, "Name", "", &mut short);
        name_text_field(ui, egui_phosphor::regular::TEXT_T, "Name", "", &mut long);
    })
    .drop_without_applying_deltas();
    assert!(short_w >= floor);
    assert!(
        long_w > short_w + 8.0,
        "longer name should request a wider edit ({long_w} vs {short_w})"
    );
}
