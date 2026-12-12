//! Toolbar glue: builds [`sqyre_ui::toolbar`] contexts from the app and
//! applies what they report.

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_persist::CatalogView;
use sqyre_ui::toolbar::{ActionToolbarCtx, IdentityCtx, UpdateBanner, UpdateIntent};
use std::sync::atomic::Ordering;

fn running(app: &SqyreApp) -> bool {
    app.run_session.state.running.load(Ordering::SeqCst)
}

/// Macro page row-1 middle: the selected macro's name and tags.
pub(crate) fn app_top_row1_macro(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let Some(idx) = app.workspace.selected_macro_index() else {
        return;
    };
    let enabled = !running(app);
    let ws = &mut app.workspace;
    let (macros, catalog) = ws.library.macros_mut_and_catalog();
    let out = sqyre_ui::toolbar::paint_macro_identity(
        ui,
        IdentityCtx {
            macros,
            idx,
            meta: &mut ws.macro_meta,
            catalog: CatalogView::from(catalog),
            icons: &mut app.assets.icon_cache,
            enabled,
        },
    );
    if out.persist {
        app.persist_macro_at(idx);
    }
    if let Some(new_name) = out.rename_to {
        app.rename_selected_macro(new_name);
    }
}

/// Data Editor row-1 middle: screen-click status while a record is armed.
pub(crate) fn app_top_row1_data_editor(app: &mut SqyreApp, ui: &mut egui::Ui) {
    let screen_click = app.hotkey.screen_click.status_label();
    sqyre_ui::data_editor::DataEditor::paint_toolbar(ui, screen_click.as_deref());
}

/// Permanent window chrome populating the top-right of toolbar row 1.
pub(crate) fn app_top_window(app: &mut SqyreApp, ui: &mut egui::Ui, undecorated: bool) {
    use crate::services::update::UpdateState;
    let banner = if app.update.show_banner() {
        UpdateBanner::Available {
            version: app.update.available_version().unwrap_or("?").to_owned(),
        }
    } else if let UpdateState::Ready { version } = &app.update.state {
        UpdateBanner::Installed {
            version: version.clone(),
        }
    } else {
        UpdateBanner::Hidden
    };
    match sqyre_ui::toolbar::paint_window_chrome(ui, undecorated, &banner) {
        Some(UpdateIntent::Restart) => {
            crate::services::update::restart_app(&mut app.lifecycle.instance_lock)
        }
        Some(UpdateIntent::Download) => app.update.start_download(),
        Some(UpdateIntent::Dismiss) => app.update.dismiss_banner(),
        None => {}
    }
}

/// Brand / command palette button at the top-left.
pub(crate) fn paint_brand_button(app: &mut SqyreApp, ui: &mut egui::Ui) -> egui::Rect {
    #[cfg(feature = "native-runtime")]
    let waking = sqyre_ports::pipewire_stream_waking();
    #[cfg(not(feature = "native-runtime"))]
    let waking = false;
    let running = running(app);
    let (rect, clicked) =
        sqyre_ui::toolbar::paint_brand_button(ui, &mut app.assets.icon_cache, running, waking);
    if clicked {
        app.command_palette.open_palette();
    }
    rect
}

/// Keep the selected-macro index valid before painting the action toolbar / tree.
/// Returns `false` if macros became empty (caller should stop drawing the editor).
pub fn show_meta_and_hotkey(app: &mut SqyreApp) -> bool {
    app.workspace.selected_macro = app.workspace.selected_macro_index().unwrap_or(0);
    !app.workspace.library.macros().is_empty()
}

/// Floating hotkey / delay icons over the macro tree.
pub fn footer_floats(app: &mut SqyreApp, ui: &mut egui::Ui) {
    if app.workspace.library.macros().is_empty() {
        return;
    }
    let running = running(app);
    let idx = app.workspace.selected_macro_index().unwrap_or(0);
    let ws = &mut app.workspace;
    let out = sqyre_ui::toolbar::paint_footer_floats(
        ui,
        &mut ws.library.macros_mut()[idx],
        &mut ws.macro_meta,
        running,
    );
    if out.record_hotkey {
        app.chord_record.open(
            &app.run_session.macro_hotkeys,
            sqyre_ui::record::target::ChordRecordTarget::Inferred,
        );
    }
    if let Some((chord, trigger)) = out.set_hotkey {
        app.apply_hotkey_to_selected(chord, trigger);
    }
    if out.persist {
        app.persist_macro_at(idx);
    }
}

/// Action chrome over the macro tree. Returns expand/collapse force.
pub fn action_toolbar(
    app: &mut SqyreApp,
    ui: &mut egui::Ui,
    any_collapsed: Option<bool>,
) -> Option<bool> {
    let status = app.run_session.state.status.text();
    let out = sqyre_ui::toolbar::paint_action_toolbar(
        ui,
        ActionToolbarCtx {
            running: running(app),
            status: &status,
            run_glow: app.settings_ui.settings().ui.run_button_glow,
            can_copy: app.editor().can_copy_selection(),
            can_paste: app.editor().can_paste_clipboard(),
            can_undo: app.editor().can_undo(),
            can_redo: app.editor().can_redo(),
            any_collapsed,
        },
    );
    match out.run {
        Some(true) => app.start_macro(ui.ctx()),
        Some(false) => app.request_stop(),
        None => {}
    }
    if out.record
        && app.macro_record.open(
            &app.run_session.macro_hotkeys,
            &app.hotkey.macro_record_bridge,
            &mut app.workspace.library,
        )
    {
        if let Err(e) = app.workspace.persist_database() {
            app.report_persist_failure("Save after record prep", &e);
        }
    }
    if let Some(kind) = out.command {
        app.run_command(ui.ctx(), kind);
    }
    out.force_openness
}

#[cfg(test)]
mod tests {
    /// Brand hit matches a name/tag pair frame (not the smaller bare icon buttons).
    #[test]
    fn brand_button_matches_pair_row_height() {
        let mut app = crate::app::SqyreApp::for_tests();
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let mut expected = 0.0;
        let mut brand_h = 0.0;
        let out = ctx.run_ui(eframe::egui::RawInput::default(), |ui| {
            expected = sqyre_ui::layout::pair_row_height(ui);
            brand_h = super::paint_brand_button(&mut app, ui).height();
        });
        out.drop_without_applying_deltas();
        assert!(
            (expected - brand_h).abs() < 0.5,
            "brand={brand_h} pair_row_height={expected}"
        );
    }

    /// Load the test library again with its first macro called `name`, as a
    /// db.yaml holding that name would load (even one that fails validation).
    fn load_first_macro_as(app: &mut crate::app::SqyreApp, name: &str) {
        let lib = &app.workspace.library;
        let mut macros = lib.macros().to_vec();
        macros[0].name = name.into();
        app.workspace.library = sqyre_persist::LibraryHandle::writable(
            sqyre_persist::Library::new(macros, lib.broken().clone(), lib.catalog().clone()),
            sqyre_persist::Saves::Never,
        );
    }

    /// Shell navigation and panel toggles do not leak back into the top bar.
    #[test]
    fn header_excludes_shell_navigation() {
        let mut app = crate::app::SqyreApp::for_tests();
        load_first_macro_as(&mut app, "Header stack sample");
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 640.0),
        );
        let mut name_seen = false;
        let mut shell_glyph_seen = false;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    crate::shell::show_panels(&mut app, ui);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    name_seen |= label.contains("Header stack");
                    shell_glyph_seen |= matches!(label, "📁" | "⚙" | "☰" | "▷");
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(name_seen, "macro identity remains in the top bar");
        assert!(
            !shell_glyph_seen,
            "navigation and macro-list controls belong to shell slots"
        );
    }

    /// The tag field sits in the header gap. On a narrow window that gap cannot
    /// hold both entries, and the name used to collapse to a sliver.
    #[test]
    fn narrow_header_shows_the_macro_name() {
        let mut app = crate::app::SqyreApp::for_tests();
        load_first_macro_as(
            &mut app,
            "Inventory restock and backup routine for the evening",
        );
        let ctx = eframe::egui::Context::default();
        // Chrome icons moved off this row, so the name/tag gap is wider than
        // before — keep the window tight enough that the tag field still wraps.
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(320.0, 640.0),
        );
        let mut visible = 0.0;
        let mut name_y = 0.0;
        let mut tag_y = None;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    crate::shell::show_panels(&mut app, ui);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    if label.contains("Inventory") {
                        let galley =
                            eframe::egui::Rect::from_min_size(text.pos, text.galley.size());
                        visible = galley.intersect(clipped.clip_rect).width();
                        name_y = text.pos.y;
                    } else if label.contains("Add tag") {
                        tag_y = Some(text.pos.y);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(
            visible > 80.0,
            "macro name text is clipped to {visible}px in the header"
        );
        let tag_y = tag_y.expect("tag field");
        assert!(
            tag_y > name_y + 8.0,
            "tag field did not wrap under the name (name_y {name_y}, tag_y {tag_y})"
        );
    }

    /// Macro validation status sits immediately left of the Name field in the header.
    #[test]
    fn validation_icon_sits_left_of_name() {
        let mut app = crate::app::SqyreApp::for_tests();
        // Catalog delimiter makes the stored name fail `validate_macro`.
        load_first_macro_as(&mut app, "bad~name");
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 640.0),
        );
        let mut icon_x = None;
        let mut name_x = None;
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| {
                    crate::shell::show_panels(&mut app, ui);
                },
            );
            // The header paints first; the macro list (right panel) repeats
            // the badge and name later, so keep each frame's first hit.
            let (mut frame_icon, mut frame_name) = (None, None);
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    let label = text.galley.text();
                    if label == egui_phosphor::regular::X_CIRCLE {
                        frame_icon.get_or_insert(text.pos.x);
                    } else if label.contains("bad~name") {
                        frame_name.get_or_insert(text.pos.x);
                    }
                }
            }
            icon_x = frame_icon.or(icon_x);
            name_x = frame_name.or(name_x);
            out.drop_without_applying_deltas();
        }
        let icon_x = icon_x.expect("validation icon in the header");
        let name_x = name_x.expect("macro name in the header");
        assert!(
            icon_x < name_x,
            "validation icon ({icon_x}) should be left of Name ({name_x})"
        );
    }

    /// Delay popup fields appear when open, hug the delay rows, and do not resize the footer chip.
    #[test]
    fn delay_popup_opens_from_timer_icon() {
        let mut app = crate::app::SqyreApp::for_tests();
        app.workspace.macro_meta.open_delay_for_tests();
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let popup_id = eframe::egui::Id::new("macro_delay_popup");
        let mut chip = eframe::egui::Rect::NOTHING;
        let mut row_span = eframe::egui::Rect::NOTHING;
        // First frame is a sizing pass; assert on the settled popup.
        for frame in 0..3 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.1),
                    ..Default::default()
                },
                |ui| super::footer_floats(&mut app, ui),
            );
            chip = eframe::egui::Rect::NOTHING;
            row_span = eframe::egui::Rect::NOTHING;
            let popup_now = ctx.memory(|m| m.area_rect(popup_id));
            let value_rects: Vec<eframe::egui::Rect> = out
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    eframe::egui::Shape::Text(text) if text.galley.text().contains(" ms") => {
                        Some(text.visual_bounding_rect())
                    }
                    _ => None,
                })
                .collect();
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Rect(rect) = &clipped.shape {
                    let r = rect.rect;
                    if r.top() > 540.0 && r.height() > 8.0 && r.width() > chip.width() {
                        chip = r;
                    }
                    // Pair frames around the delay values, not the popup chrome.
                    let in_popup = popup_now.is_some_and(|popup| {
                        popup.contains_rect(r.shrink(1.0)) && r.width() + 8.0 < popup.width()
                    });
                    if in_popup && value_rects.iter().any(|value| r.contains_rect(*value)) {
                        row_span = row_span.union(r);
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        let popup = ctx
            .memory(|m| m.area_rect(popup_id))
            .expect("delay popup area should be open");
        assert!(
            popup.width() > 40.0 && popup.height() > 40.0,
            "delay popup too small: {popup:?}"
        );
        assert!(
            row_span.width() > 24.0,
            "delay rows not painted inside the popup: {row_span:?}"
        );
        let slack = popup.width() - row_span.width();
        // Chrome only (popup margin and stroke). The old 220px floor left a blank column.
        assert!(
            slack < 36.0,
            "delay popup should hug its rows (slack {slack}): popup {popup:?} rows {row_span:?}"
        );
        // Anchored near the footer icons (egui may flip above/beside to fit).
        assert!(
            popup.right() + 8.0 >= chip.left() && popup.left() <= chip.right() + 8.0,
            "delay popup should stay near the footer icons: popup {popup:?} chip {chip:?}"
        );
        assert!(
            chip.width() > 40.0 && chip.width() < 200.0,
            "delay popup must not inflate the footer chip: {chip:?}"
        );
    }

    /// Hotkey / delay popups must not grow the footer chip — only the icons stay in-chip.
    #[test]
    fn hotkey_popup_keeps_footer_chip_hugged() {
        let mut app = crate::app::SqyreApp::for_tests();
        app.workspace.library.macros_mut()[0].hotkey = vec![
            sqyre_domain::Key::Ctrl,
            sqyre_domain::Key::Shift,
            sqyre_domain::Key::F1,
        ];
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let measure = |app: &mut crate::app::SqyreApp| {
            let mut chip = eframe::egui::Rect::NOTHING;
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    ..Default::default()
                },
                |ui| super::footer_floats(app, ui),
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Rect(rect) = &clipped.shape {
                    let r = rect.rect;
                    if r.top() > 540.0 && r.height() > 8.0 && r.width() > chip.width() {
                        chip = r;
                    }
                }
            }
            out.drop_without_applying_deltas();
            chip
        };
        app.workspace.macro_meta.hotkey_open = false;
        let closed = measure(&mut app);
        app.workspace.macro_meta.hotkey_open = true;
        let open = measure(&mut app);
        assert!(
            closed.width() > 40.0 && closed.height() > 8.0,
            "closed chip not found: {closed:?}"
        );
        assert!(
            (open.width() - closed.width()).abs() < 2.0
                && (open.height() - closed.height()).abs() < 2.0,
            "hotkey popup must not resize the footer chip: closed {closed:?} open {open:?}"
        );
        // Popup content (chord text) lives outside the chip layer.
        let mut saw_chord = false;
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| super::footer_floats(&mut app, ui),
        );
        for clipped in &out.shapes {
            if let eframe::egui::Shape::Text(text) = &clipped.shape {
                if text.galley.text().contains("Ctrl") || text.galley.text().contains("ctrl") {
                    saw_chord = true;
                }
            }
        }
        out.drop_without_applying_deltas();
        assert!(saw_chord, "open hotkey popup should show the chord");
    }

    /// Run status used to live on a floating INFO icon; hover the play button instead.
    #[test]
    fn run_button_tooltip_shows_status() {
        let mut app = crate::app::SqyreApp::for_tests();
        app.run_session.state.status.set_ok("Running Demo…");
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let mut play_center = None;
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| {
                let _ = super::action_toolbar(&mut app, ui, None);
            },
        );
        for clipped in &out.shapes {
            if let eframe::egui::Shape::Text(text) = &clipped.shape {
                if text.galley.text() == "▶" {
                    play_center = Some(
                        eframe::egui::Rect::from_min_size(text.pos, text.galley.size()).center(),
                    );
                }
            }
        }
        out.drop_without_applying_deltas();
        let play = play_center.expect("play glyph in the action toolbar");
        let mut saw_status = false;
        for frame in 0..10 {
            let out = ctx.run_ui(
                eframe::egui::RawInput {
                    screen_rect: Some(screen),
                    time: Some(frame as f64 * 0.25),
                    predicted_dt: 0.25,
                    events: if frame == 0 {
                        vec![eframe::egui::Event::PointerMoved(play)]
                    } else {
                        Vec::new()
                    },
                    ..Default::default()
                },
                |ui| {
                    let _ = super::action_toolbar(&mut app, ui, None);
                },
            );
            for clipped in &out.shapes {
                if let eframe::egui::Shape::Text(text) = &clipped.shape {
                    if text.galley.text().contains("Running Demo") {
                        saw_status = true;
                    }
                }
            }
            out.drop_without_applying_deltas();
        }
        assert!(
            saw_status,
            "play/stop hover tip should include the run status"
        );
    }

    /// Native: status must not reappear as an INFO glyph in the footer float.
    #[test]
    fn footer_floats_omit_status_info_icon() {
        let mut app = crate::app::SqyreApp::for_tests();
        app.run_session.state.status.set_ok("Running Demo…");
        let ctx = eframe::egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        sqyre_ui::theme::apply(&ctx);
        sqyre_ui::settings::SettingsUi::apply_appearance(&ctx, app.settings_ui.settings());
        let screen = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(900.0, 600.0),
        );
        let out = ctx.run_ui(
            eframe::egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            },
            |ui| super::footer_floats(&mut app, ui),
        );
        let info = egui_phosphor::regular::INFO;
        let saw_info = out.shapes.iter().any(|clipped| {
            matches!(
                &clipped.shape,
                eframe::egui::Shape::Text(text) if text.galley.text() == info
            )
        });
        out.drop_without_applying_deltas();
        assert!(
            !saw_info,
            "footer must not paint the status INFO icon on native"
        );
    }
}
