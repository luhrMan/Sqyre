//! Toolbar / shortcut / command-palette shell dispatch.

use crate::app::SqyreApp;
use eframe::egui;
use std::sync::atomic::Ordering;

/// Copy/cut/paste must listen for [`egui::Event::{Copy,Cut,Paste}`]: egui-winit
/// converts those chords into clipboard events and never emits `Key` presses for
/// C/X/V (unlike Ctrl+A / Ctrl+Z / Ctrl+Y).
///
/// Mutating shortcuts match the action toolbar: disabled while a macro is running.
pub fn handle_shortcuts(app: &mut SqyreApp, ui: &mut egui::Ui) {
    // A confirm owns the window until it closes: no palette, zoom or tree edits.
    if sqyre_ui::layout::modal_open(ui.ctx()) {
        return;
    }
    // Checked directly too: a prompt opened this frame is not modal until the next.
    let recording = app.chord_record.is_open() || app.macro_record.is_open();
    if !recording {
        let toggle_palette = ui.ctx().input_mut(|i| {
            let mods = i.modifiers;
            let want = mods.command && !mods.shift && !mods.alt && i.key_pressed(egui::Key::K);
            if want {
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::K);
            }
            want
        });
        if toggle_palette {
            app.command_palette.toggle();
            return;
        }
        // Ctrl+`+`/`=`/`-`/`0` edit the persisted UI scale setting.
        app.settings_ui.handle_zoom_keys(ui.ctx());
    }

    let running = app.run_session.state.running.load(Ordering::SeqCst);
    if !recording && !app.tree.tooltip.is_editing() && !ui.ctx().text_edit_focused() {
        let (copy, cut, paste, undo, redo, add_action, nudge_up, nudge_down) =
            ui.ctx().input_mut(|i| {
                let mut copy = false;
                let mut cut = false;
                let mut paste = false;
                for ev in &i.events {
                    match ev {
                        egui::Event::Copy => copy = true,
                        egui::Event::Cut => cut = true,
                        egui::Event::Paste(_) => paste = true,
                        _ => {}
                    }
                }
                let mod_key = i.modifiers.command;
                let undo = mod_key && !i.modifiers.shift && i.key_pressed(egui::Key::Z);
                let redo = mod_key
                    && (i.key_pressed(egui::Key::Y)
                        || (i.modifiers.shift && i.key_pressed(egui::Key::Z)));
                let add_action = mod_key && i.key_pressed(egui::Key::A);
                // Consume so TreeView does not also treat Alt+arrows as selection move.
                let nudge_up = i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowUp);
                let nudge_down = i.consume_key(egui::Modifiers::ALT, egui::Key::ArrowDown);
                (
                    copy, cut, paste, undo, redo, add_action, nudge_up, nudge_down,
                )
            });
        if running {
            return;
        }
        use sqyre_ui::command_palette::CommandKind;
        if cut {
            app.run_command(ui.ctx(), CommandKind::CutSelection);
        } else if copy {
            app.run_command(ui.ctx(), CommandKind::CopySelection);
        } else if paste {
            app.run_command(ui.ctx(), CommandKind::PasteClipboard);
        } else if undo {
            app.run_command(ui.ctx(), CommandKind::UndoTree);
        } else if redo {
            app.run_command(ui.ctx(), CommandKind::RedoTree);
        } else if add_action && !app.workspace.library.macros().is_empty() {
            app.run_command(ui.ctx(), CommandKind::OpenAddActionPicker);
        } else if nudge_up {
            app.run_command(ui.ctx(), CommandKind::NudgeSelection { up: true });
        } else if nudge_down {
            app.run_command(ui.ctx(), CommandKind::NudgeSelection { up: false });
        }
    }
}

pub fn show_command_palette(app: &mut SqyreApp, ctx: &egui::Context) {
    // `collect_commands` walks every macro and catalog entity; skip it entirely
    // while the palette is closed rather than building a list `show` discards.
    if !app.command_palette.is_open() {
        return;
    }
    let running = app.run_session.state.running.load(Ordering::SeqCst);
    let commands =
        sqyre_ui::command_palette::collect_commands(sqyre_ui::command_palette::CommandSources {
            macros: app.workspace.library.macros(),
            catalog: (app.workspace.library.catalog()).into(),
            running,
        });
    if let Some(kind) = app.command_palette.show(ctx, &commands) {
        app.run_command(ctx, kind);
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::handle_shortcuts;
    use crate::app::SqyreApp;
    use eframe::egui;

    fn feed(app: &mut SqyreApp, key: egui::Key, modifiers: egui::Modifiers) {
        let ctx = egui::Context::default();
        ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events: vec![
                    // InputState::modifiers follows ModifiersChanged, not the Key event.
                    egui::Event::ModifiersChanged(modifiers),
                    egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    },
                ],
                ..Default::default()
            },
            |ui| handle_shortcuts(app, ui),
        )
        .drop_without_applying_deltas();
    }

    fn assert_shortcuts_idle(app: &mut SqyreApp, scale: f32) {
        feed(app, egui::Key::K, egui::Modifiers::COMMAND);
        assert!(!app.command_palette.is_open());
        feed(app, egui::Key::Minus, egui::Modifiers::COMMAND);
        assert_eq!(app.settings_ui.settings().ui.ui_scale, scale);
        feed(app, egui::Key::A, egui::Modifiers::COMMAND);
        assert!(!app.add_action_picker.is_open());
    }

    #[test]
    fn shortcuts_do_not_fire_while_recorders_open() {
        let dir = tempfile::tempdir().unwrap();
        sqyre_persist::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            sqyre_persist::initialize_directories().unwrap();

            let mut idle = SqyreApp::for_tests();
            let scale = idle.settings_ui.settings().ui.ui_scale;
            feed(&mut idle, egui::Key::K, egui::Modifiers::COMMAND);
            assert!(idle.command_palette.is_open());
            feed(&mut idle, egui::Key::Minus, egui::Modifiers::COMMAND);
            assert!(idle.settings_ui.settings().ui.ui_scale < scale);
            feed(&mut idle, egui::Key::A, egui::Modifiers::COMMAND);
            assert!(idle.add_action_picker.is_open());

            let mut hotkey = SqyreApp::for_tests();
            let scale = hotkey.settings_ui.settings().ui.ui_scale;
            let keys = hotkey.run_session.macro_hotkeys.clone();
            hotkey
                .chord_record
                .open(&keys, sqyre_ui::record::target::ChordRecordTarget::Inferred);
            assert_shortcuts_idle(&mut hotkey, scale);

            let mut macro_rec = SqyreApp::for_tests();
            let scale = macro_rec.settings_ui.settings().ui.ui_scale;
            let keys = macro_rec.run_session.macro_hotkeys.clone();
            let bridge = macro_rec.hotkey.macro_record_bridge.clone();
            assert!(macro_rec
                .macro_record
                .open(&keys, &bridge, &mut macro_rec.workspace.library));
            assert_shortcuts_idle(&mut macro_rec, scale);
        });
    }
}

#[cfg(all(
    test,
    feature = "native-runtime",
    feature = "overlay-buttons",
    any(target_os = "linux", target_os = "windows")
))]
mod overlay_gate_tests {
    use crate::app::SqyreApp;
    use crate::shell::sync_macro_overlay;
    use eframe::egui;

    fn arm_and_sync(app: &mut SqyreApp) {
        app.quick_access.expanded = true;
        let ctx = egui::Context::default();
        sync_macro_overlay(app, &ctx);
        assert!(!app.quick_access.expanded);
        assert_eq!(app.overlay.macro_overlay.native_button_count(), Some(0));
    }

    #[test]
    fn armed_recording_clears_overlay_buttons() {
        let mut screen = SqyreApp::for_tests();
        screen
            .workspace
            .library
            .commit(
                &[sqyre_persist::EntityOp::create_program(
                    sqyre_domain::GENERAL_PROGRAM,
                )],
                &mut [],
                |_| Ok(()),
            )
            .unwrap();
        screen
            .workspace
            .library
            .commit(
                &[sqyre_persist::EntityOp::create_in(
                    sqyre_domain::GENERAL_PROGRAM,
                    sqyre_persist::OverlayButtonConfig::new("Demo Macro", ""),
                )],
                &mut [],
                |_| Ok(()),
            )
            .unwrap();
        screen.hotkey.screen_click.arm_point();
        arm_and_sync(&mut screen);

        let mut macro_rec = SqyreApp::for_tests();
        macro_rec
            .workspace
            .library
            .commit(
                &[sqyre_persist::EntityOp::create_program(
                    sqyre_domain::GENERAL_PROGRAM,
                )],
                &mut [],
                |_| Ok(()),
            )
            .unwrap();
        macro_rec
            .workspace
            .library
            .commit(
                &[sqyre_persist::EntityOp::create_in(
                    sqyre_domain::GENERAL_PROGRAM,
                    sqyre_persist::OverlayButtonConfig::new("Demo Macro", ""),
                )],
                &mut [],
                |_| Ok(()),
            )
            .unwrap();
        macro_rec.hotkey.macro_record_bridge.arm();
        arm_and_sync(&mut macro_rec);
    }
}
