//! Macros settings section (playback, recording, hotkeys, defaults, image search).

use super::common::*;
use super::*;

settings_section! {
    MACROS_SECTION "Macros" ["macros", "macro"] {
        SUBSECTION_PLAYBACK "Playback" ["playback", "running", "execution"] => SettingsUi::draw_macro_playback {
            SETTING_HIGHLIGHT_ACTION "Highlight the currently executing action" help ht::SET_RUN_ROW_HL ["highlight", "executing action", "active action", "tint"],
            SETTING_CLICK_FX "Flash a marker where clicks land" help ht::SET_CLICK_MARKER ["click effect", "click", "flash", "marker", "cursor", "clicks land"],
            SETTING_RELEASE_HELD "Release held keys and buttons when a macro ends" help ht::SET_RELEASE_KEYS ["release", "held keys", "held buttons", "inputs", "macro ends"],
            SETTING_RESTORE_CURSOR "Restore the mouse position when a macro ends" help ht::SET_RESTORE_CURSOR ["cursor", "restore cursor", "mouse position", "restore"] if |f| f.restore_cursor,
            SETTING_OVERLAY_PRESS_STOPS "Overlay buttons stop the running macro" help ht::SET_OVL_STOP ["overlay", "overlay button", "stop macro", "press"],
            SETTING_OVERLAY_IN_DETECTION "Overlay buttons appear in detection" help ht::SET_CAPTURE_BUTTONS ["overlay", "overlay button", "detection", "image search", "find pixel", "ocr"],
            SETTING_OVERLAY_OVER_SQYRE "Show overlay buttons over Sqyre" help ht::SET_BUTTONS_FRONT ["overlay", "overlay button", "over sqyre", "on top", "show overlay", "sqyre window"],
            #[advanced] SETTING_CLICK_FLASH_MS "Click marker stays visible for:" help ht::SET_CLICK_FLASH_MS ["click", "flash", "marker", "duration", "milliseconds"],
            #[advanced] SETTING_WHILE_BUDGET "Stop endless loops after:" help ht::SET_WHILE_BUDGET ["while", "safety budget", "iterations", "loop", "max_iterations", "endless", "stop endless"],
            #[advanced] SETTING_RUN_MACRO_DEPTH "Limit nested Run Macro calls:" help ht::SET_RUN_DEPTH ["run macro", "nesting", "depth", "recursion", "nested"],
        }
        SUBSECTION_RECORDING "Recording" ["recording", "record"] => SettingsUi::draw_macro_recording {
            SETTING_HIDE_WHILE_RECORDING "Hide Sqyre while recording points and search areas" help ht::SET_HIDE_ON_RECORD ["hide", "recording", "points", "search areas", "snapshot"],
            #[advanced] SETTING_RECORD_THRESHOLDS ["recording", "record", "threshold", "wait", "pause", "move", "tap", "snap", "distance"],
        }
        SUBSECTION_HOTKEYS "Hotkeys" ["hotkeys", "hotkey", "shortcuts"] => SettingsUi::draw_macro_hotkeys {
            SETTING_HOTKEY_TAGS_FOCUSED "Select hotkey tags while a Program is focused" help ht::SET_HOTKEY_TAGS ["hotkey", "hotkeys", "tags", "focused", "focus", "program", "while focused"],
            SETTING_PANIC_KEY "Panic/stop key:" help ht::SET_PANIC_KEY ["panic", "panic key", "stop key", "esc", "escape", "abort", "emergency", "record"],
            SETTING_RETRIGGER "Hotkey pressed while its macro is running:" help ht::SET_RETRIGGER ["hotkey", "while running", "restart", "retrigger", "already running", "running macro"],
            SETTING_DEFAULT_TRIGGER "New macro hotkeys fire on:" help ht::SET_DEFAULT_TRIGGER ["hotkey", "trigger", "press", "release", "new macro", "fire"],
        }
        SUBSECTION_IMAGE_SEARCH "Image Search" ["image search", "detection"] => SettingsUi::draw_macro_image_search {
            SETTING_VARIANT_EXIT_EARLY "Stop at the first matching icon variant" help ht::SET_VARIANT_STOP ["variant", "variants", "exit early", "early exit", "first match", "image search", "icon variants"],
            #[advanced] SETTING_IMAGE_SEARCH_DISTANCE ["image search", "close-match", "close match", "distance", "duplicate", "nearby"],
        }
        SUBSECTION_ACTION_DEFAULTS "New macros & actions" ["defaults", "new actions", "new macros", "action defaults"] => SettingsUi::draw_macro_action_defaults {
            SETTING_DEFAULT_DELAYS "New macro delays — key:" help ht::SET_DEFAULT_DELAYS ["delay", "delays", "keyboard", "mouse", "new macro", "default"],
            SETTING_LOG_IMAGE_EDGE "Logged search images capped at:" ["log image", "max edge", "image size", "meta image", "annotated"],
            SETTING_ACTION_DEFAULTS_RESET ["reset", "saved defaults", "action defaults", "save as default"],
        }
    }
}

impl SettingsUi {
    fn draw_macro_playback(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);

        rows.checkbox(
            ui,
            &SETTING_HIGHLIGHT_ACTION,
            &mut self.settings.runtime.highlight_active_action,
        );

        rows.checkbox(
            ui,
            &SETTING_CLICK_FX,
            &mut self.settings.runtime.click_effect,
        );

        rows.checkbox(
            ui,
            &SETTING_RELEASE_HELD,
            &mut self.settings.runtime.release_held_inputs_on_end,
        );

        rows.checkbox(
            ui,
            &SETTING_RESTORE_CURSOR,
            &mut self.settings.runtime.restore_cursor_on_end,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_PRESS_STOPS,
            &mut self.settings.overlay.overlay_press_stops_run,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_IN_DETECTION,
            &mut self.settings.overlay.overlay_buttons_in_detection,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_OVER_SQYRE,
            &mut self.settings.overlay.overlay_buttons_over_sqyre,
        );

        rows.advanced(ui, |ui, rows| {
            rows.num_row(
                ui,
                &SETTING_CLICK_FLASH_MS,
                &mut self.settings.runtime.click_flash_ms,
                |e| {
                    e.range(sqyre_persist::bounds::CLICK_FLASH_MS.range::<i32>())
                        .speed(50)
                        .suffix(" ms")
                },
            );

            rows.num_row(
                ui,
                &SETTING_WHILE_BUDGET,
                &mut self.settings.runtime.while_max_iterations,
                |e| {
                    e.range(sqyre_persist::bounds::WHILE_MAX_ITERATIONS.range::<i32>())
                        .speed(1000)
                        .suffix(" iterations")
                },
            );

            rows.num_row(
                ui,
                &SETTING_RUN_MACRO_DEPTH,
                &mut self.settings.runtime.run_macro_max_depth,
                |e| {
                    e.range(sqyre_persist::bounds::RUN_MACRO_MAX_DEPTH.range::<i32>())
                        .speed(1)
                },
            );
        });
    }

    fn draw_macro_recording(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);
        rows.checkbox(
            ui,
            &SETTING_HIDE_WHILE_RECORDING,
            &mut self.settings.ui.hide_app_during_recording,
        );

        rows.advanced(ui, |ui, rows| {
            rows.labeled_num(
                ui,
                &mut self.settings.runtime.record_wait_threshold_ms,
                "Write a Wait after a pause of:",
                ht::SET_REC_WAIT,
                |e| {
                    e.range(sqyre_persist::bounds::RECORD_WAIT_THRESHOLD_MS.range::<i64>())
                        .speed(5)
                        .suffix(" ms")
                },
            );
            rows.labeled_num(
                ui,
                &mut self.settings.runtime.record_move_min_distance,
                "Drop mouse moves shorter than:",
                ht::SET_REC_MOVE,
                |e| {
                    e.range(sqyre_persist::bounds::RECORD_MOVE_MIN_DISTANCE.range::<i32>())
                        .speed(1)
                        .suffix(" px")
                },
            );
            rows.labeled_num(
                ui,
                &mut self.settings.runtime.record_tap_max_ms,
                "Clicks held longer than this become down/up:",
                ht::SET_REC_TAP,
                |e| {
                    e.range(sqyre_persist::bounds::RECORD_TAP_MAX_MS.range::<i64>())
                        .speed(10)
                        .suffix(" ms")
                },
            );
            rows.labeled_num(
                ui,
                &mut self.settings.runtime.record_snap_point_px,
                "Snap recorded points to saved points within:",
                ht::SET_REC_SNAP,
                |e| {
                    e.range(sqyre_persist::bounds::RECORD_SNAP_POINT_PX.range::<i32>())
                        .speed(1)
                        .suffix(" px")
                },
            );
        });
    }

    fn draw_macro_hotkeys(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows, macro_hotkeys) = (&mut *cx.ui, &mut *cx.rows, cx.macro_hotkeys);
        rows.checkbox(
            ui,
            &SETTING_HOTKEY_TAGS_FOCUSED,
            &mut self.settings.runtime.hotkey_tags_while_focused,
        );

        rows.labeled(ui, &SETTING_PANIC_KEY, |ui, rows| {
            match &self.settings.runtime.panic_key {
                None => {
                    ui.monospace("N/A");
                }
                Some(PanicKey::Key(key)) => {
                    ui.monospace(key.as_str());
                }
                Some(PanicKey::Unknown(text)) => {
                    ui.monospace(text.as_str());
                    StatusBanner::paint_line(
                        ui,
                        format!("Unknown key \"{text}\": record a key or turn it off"),
                        true,
                    );
                }
            }
            if ui
                .add(crate::widgets::Button::record(ht::SET_PANIC_KEY))
                .clicked()
            {
                self.panic_record
                    .open(macro_hotkeys, crate::record::target::ChordRecordTarget::Key);
            }
            if ui
                .add(crate::widgets::Button::icon(
                    egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                    "Reset panic key to Esc",
                ))
                .clicked()
            {
                self.settings.runtime.panic_key = Some(PanicKey::Key(DEFAULT_PANIC_KEY));
                rows.mark_dirty();
            }
            if ui
                .add(crate::widgets::Button::clear("Disable panic/stop key"))
                .clicked()
            {
                self.settings.runtime.panic_key = None;
                rows.mark_dirty();
            }
        });

        rows.labeled(ui, &SETTING_RETRIGGER, |ui, rows| {
            let mut policy = self.settings.runtime.hotkey_while_running;
            crate::widgets::show_combo_ui(
                ui,
                "settings_hotkey_while_running",
                policy.label(),
                crate::widgets::ComboUiOpts::default(),
                |ui| {
                    for p in HotkeyWhileRunning::ALL {
                        ui.selectable_value(&mut policy, p, p.label());
                    }
                },
            );
            if policy != self.settings.runtime.hotkey_while_running {
                self.settings.runtime.hotkey_while_running = policy;
                rows.mark_dirty();
            }
        });

        rows.labeled(ui, &SETTING_DEFAULT_TRIGGER, |ui, rows| {
            let mut trigger =
                sqyre_hotkeys::HotkeyTrigger::parse(&self.settings.runtime.default_hotkey_trigger);
            crate::widgets::show_combo_ui(
                ui,
                "settings_default_hotkey_trigger",
                trigger.as_str(),
                crate::widgets::ComboUiOpts::default(),
                |ui| {
                    ui.selectable_value(&mut trigger, sqyre_hotkeys::HotkeyTrigger::Press, "press");
                    ui.selectable_value(
                        &mut trigger,
                        sqyre_hotkeys::HotkeyTrigger::Release,
                        "release",
                    );
                },
            );
            if trigger.as_str() != self.settings.runtime.default_hotkey_trigger {
                self.settings.runtime.default_hotkey_trigger = trigger.as_str().to_string();
                rows.mark_dirty();
            }
        });
    }

    /// Defaults stamped onto new macros; action defaults are edited per type
    /// in the Add Action picker.
    fn draw_macro_action_defaults(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);

        rows.labeled(ui, &SETTING_DEFAULT_DELAYS, |ui, rows| {
            rows.num(
                ui,
                &mut self.settings.runtime.default_keyboard_delay_ms,
                ht::SET_DEFAULT_DELAYS,
                |d| {
                    d.range(sqyre_persist::bounds::MACRO_DELAY_MS.range::<i32>())
                        .speed(5)
                        .suffix(" ms")
                },
            );
            ui.label("mouse:");
            rows.num(
                ui,
                &mut self.settings.runtime.default_mouse_delay_ms,
                ht::SET_DEFAULT_DELAYS,
                |d| {
                    d.range(sqyre_persist::bounds::MACRO_DELAY_MS.range::<i32>())
                        .speed(5)
                        .suffix(" ms")
                },
            );
        });

        rows.labeled(ui, &SETTING_LOG_IMAGE_EDGE, |ui, rows| {
            rows.num(
                ui,
                &mut self.settings.runtime.log_image_max_edge,
                ht::SET_LOG_IMAGE_EDGE,
                |e| {
                    e.range(sqyre_persist::bounds::LOG_IMAGE_MAX_EDGE.range::<i32>())
                        .speed(32)
                        .suffix(" px")
                },
            );
        });

        if rows.shows(&SETTING_ACTION_DEFAULTS_RESET) {
            let saved = self.settings.runtime.action_defaults.len();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        saved > 0,
                        crate::widgets::Button::icon(
                            egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
                            ht::SET_RESET_ACTION_DEFAULTS,
                        ),
                    )
                    .clicked()
                {
                    self.settings.runtime.action_defaults.clear();
                    rows.mark_dirty();
                }
                ui.label(crate::text::caption(format!("{saved} saved")));
            });
        }
    }

    fn draw_macro_image_search(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);

        rows.checkbox(
            ui,
            &SETTING_VARIANT_EXIT_EARLY,
            &mut self.settings.runtime.image_search_variant_exit_early,
        );

        rows.advanced(ui, |ui, rows| {
            ui.horizontal(|ui| {
                ui.label("Ignore nearby duplicate image matches:");
                rows.num(
                    ui,
                    &mut self.settings.runtime.image_search_close_matches_distance,
                    ht::SET_DEDUP_PX,
                    |d| {
                        d.range(
                            sqyre_persist::bounds::IMAGE_SEARCH_CLOSE_MATCHES_DISTANCE
                                .range::<i32>(),
                        )
                        .speed(1)
                        .suffix(" px")
                    },
                );
            });
        });
    }
}
