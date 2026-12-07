//! Macro tree glue: builds [`sqyre_ui::tree::view::MacroTreeCtx`] from the
//! app and applies its output.

use crate::SqyreApp;
use eframe::egui;
use sqyre_ui::tree::view::MacroTreeCtx;
use std::sync::atomic::Ordering;

/// The selected macro's action tree.
pub fn show(app: &mut SqyreApp, ui: &mut egui::Ui, force_openness: Option<bool>) {
    let modal_open = tree_modal_open(app);
    let out = sqyre_ui::tree::view::show(
        &mut MacroTreeCtx {
            tree: &mut app.tree,
            macros: &mut app.workspace.macros,
            selected_macro: &mut app.workspace.selected_macro,
            catalog: sqyre_persist::CatalogView::from(&app.workspace.catalog),
            icons: &mut app.assets.icon_cache,
            previews: &mut app.assets.preview_tooltips,
            key_record: &mut app.key_record,
            hotkey_record: &mut app.hotkey_record,
            macro_hotkeys: &app.run_session.macro_hotkeys,
            screen_click: &app.hotkey.screen_click,
            hl_snap: app.run_session.highlighter.snapshot(),
            running: app.run_session.state.running.load(Ordering::SeqCst),
            show_logs: app.settings_ui.settings().runtime.save_meta_images,
            pending_scale: app.viewport_scale.pending.as_ref(),
            logs_window: &mut app.run_session.logs_window,
            logs_state: &mut app.run_session.logs_state,
            modal_open,
        },
        ui,
        force_openness,
    );
    if out.persist {
        let idx = app.workspace.selected_macro;
        app.persist_macro_at(idx);
    }
    if out.deleted {
        app.play_ui_delete_sound();
    }
}

/// Whether the selected macro's tree has a collapsed branch (`None` without branches).
pub fn any_branch_collapsed(app: &SqyreApp, ui: &mut egui::Ui) -> Option<bool> {
    sqyre_ui::tree::view::any_branch_collapsed(
        &app.workspace.macros,
        app.workspace.selected_macro,
        ui,
    )
}

/// An app modal owns the keyboard, so Delete does not reach the tree.
fn tree_modal_open(app: &SqyreApp) -> bool {
    let intro = {
        #[cfg(feature = "native-runtime")]
        {
            app.lifecycle.permissions_intro.is_some()
        }
        #[cfg(not(feature = "native-runtime"))]
        {
            false
        }
    };
    app.hotkey_record.is_open()
        || app.key_record.is_open()
        || app.macro_record.is_open()
        || app.command_palette.is_open()
        || app.add_action_picker.open
        || app.macro_yaml_builder.is_open()
        || app.macro_prompt_builder.is_open()
        || intro
}

#[cfg(test)]
mod delete_key_tests {
    use super::tree_modal_open;
    use crate::SqyreApp;

    fn owns(app: &SqyreApp) -> bool {
        !tree_modal_open(app)
    }

    #[test]
    fn recorders_block_tree_delete() {
        let idle = SqyreApp::for_tests();
        assert!(owns(&idle));

        let mut hotkey = SqyreApp::for_tests();
        let keys = hotkey.run_session.macro_hotkeys.clone();
        hotkey.hotkey_record.open(&keys);
        assert!(!owns(&hotkey));

        let mut key = SqyreApp::for_tests();
        let keys = key.run_session.macro_hotkeys.clone();
        key.key_record.open(&keys);
        assert!(!owns(&key));

        let mut macro_rec = SqyreApp::for_tests();
        let keys = macro_rec.run_session.macro_hotkeys.clone();
        let bridge = macro_rec.hotkey.macro_record_bridge.clone();
        assert!(macro_rec
            .macro_record
            .open(&keys, &bridge, &mut macro_rec.workspace.catalog));
        assert!(!owns(&macro_rec));
    }
}

#[cfg(test)]
mod tail_void_tests {
    use super::show;
    use crate::SqyreApp;
    use sqyre_domain::{root_loop, Action, ActionId, ActionKind, ScalarValue};

    fn wait() -> Action {
        Action::new(ActionKind::timed_wait(ScalarValue::Int(1)))
    }

    fn frame(
        ctx: &egui::Context,
        app: &mut SqyreApp,
        time: f64,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 800.0));
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(screen),
                time: Some(time),
                predicted_dt: 0.05,
                events,
                ..Default::default()
            },
            |ui| show(app, ui, None),
        )
    }

    fn pointer_move(pos: egui::Pos2) -> egui::Event {
        egui::Event::PointerMoved(pos)
    }

    fn pointer_button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Rightmost drag handle whose center sits in `row` (the grip).
    fn grip_in_row(app: &SqyreApp, row: egui::Rect) -> egui::Pos2 {
        app.tree
            .drag_handles
            .iter()
            .filter(|handle| row.contains(handle.center()))
            .max_by(|a, b| a.center().x.total_cmp(&b.center().x))
            .map(|handle| handle.center())
            .unwrap_or_else(|| panic!("no drag grip inside {row:?}"))
    }

    #[test]
    fn drop_in_tail_void_appends_to_root() {
        let dir = std::env::temp_dir().join(format!("sqyre-tail-void-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.clone(), || {
            let nested = wait();
            let nested_id = nested.id;
            let branch = Action::new(ActionKind::Loop {
                name: "inner".into(),
                count: ScalarValue::Int(1),
                subactions: vec![nested],
            });
            let branch_id = branch.id;
            let sibling = wait();
            let sibling_id = sibling.id;

            let mut app = SqyreApp::for_tests();
            app.tree.exec_fully_expanded = false;
            app.workspace.macros[0].root = root_loop(vec![branch, sibling]);

            let ctx = egui::Context::default();
            sqyre_ui::theme::install_fonts(&ctx, Default::default());
            sqyre_ui::theme::apply(&ctx);

            let mut t = 0.0;
            for _ in 0..3 {
                frame(&ctx, &mut app, t, Vec::new()).drop_without_applying_deltas();
                t += 0.05;
            }

            let row = app
                .tree
                .swipe_rows
                .iter()
                .find(|(id, _)| *id == nested_id)
                .map(|(_, rect)| *rect)
                .unwrap_or_else(|| panic!("nested row missing: {:?}", app.tree.swipe_rows));
            let last_bottom = app
                .tree
                .swipe_rows
                .iter()
                .map(|(_, rect)| rect.bottom())
                .fold(0.0_f32, f32::max);
            let grip = grip_in_row(&app, row);
            let void = egui::pos2(grip.x, (last_bottom + 140.0).min(760.0));
            assert!(
                void.y > last_bottom + 40.0,
                "void {void:?} must sit below the last row {last_bottom}"
            );

            frame(
                &ctx,
                &mut app,
                t,
                vec![pointer_move(grip), pointer_button(grip, true)],
            )
            .drop_without_applying_deltas();
            t += 0.05;
            // Jump into the void. The press stays on the grip, so this becomes a reorder.
            frame(&ctx, &mut app, t, vec![pointer_move(void)]).drop_without_applying_deltas();
            t += 0.05;
            let hovering = frame(&ctx, &mut app, t, vec![pointer_move(void)]);
            let saw_tail_line = hovering.shapes.iter().any(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => {
                    let h = rect.rect.height();
                    h > 1.5
                        && h < 5.0
                        && rect.rect.width() > 80.0
                        && rect.rect.top() >= last_bottom - 4.0
                }
                _ => false,
            });
            hovering.drop_without_applying_deltas();
            assert!(
                saw_tail_line,
                "dragging in the void should paint the end-of-root marker"
            );
            let still_nested = app.workspace.macros[0]
                .root
                .find_by_id(branch_id)
                .and_then(|branch| branch.children().iter().find(|child| child.id == nested_id))
                .is_some();
            assert!(
                still_nested,
                "the drop commits on release, not while hovering"
            );

            t += 0.05;
            frame(
                &ctx,
                &mut app,
                t,
                vec![pointer_move(void), pointer_button(void, false)],
            )
            .drop_without_applying_deltas();

            let root_ids: Vec<ActionId> = app.workspace.macros[0]
                .root
                .children()
                .iter()
                .map(|child| child.id)
                .collect();
            assert_eq!(
                root_ids,
                vec![branch_id, sibling_id, nested_id],
                "the void drop appends the nested action to the root"
            );
            assert!(app.workspace.macros[0]
                .root
                .find_by_id(branch_id)
                .is_some_and(|branch| branch.children().is_empty()));
        });
        let _ = std::fs::remove_dir_all(&dir);
    }
}
