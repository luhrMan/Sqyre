//! Macros settings section (playback, recording, hotkeys, defaults, image search).

use super::common::*;
use super::*;

settings_section! {
    MACROS_SECTION "Macros" ["macros", "macro"] {
        SUBSECTION_PLAYBACK "Playback" ["playback", "running", "execution"] => SettingsUi::draw_macro_playback {
            SETTING_HIGHLIGHT_ACTION ["highlight", "executing action", "active action", "tint"],
            SETTING_CLICK_FX ["click effect", "click", "flash", "marker", "cursor", "clicks land"],
            SETTING_RELEASE_HELD ["release", "held keys", "held buttons", "inputs", "macro ends"],
            SETTING_RESTORE_CURSOR ["cursor", "restore cursor", "mouse position", "restore"] if |f| f.restore_cursor,
            SETTING_OVERLAY_PRESS_STOPS ["overlay", "overlay button", "stop macro", "press"],
            SETTING_OVERLAY_IN_DETECTION ["overlay", "overlay button", "detection", "image search", "find pixel", "ocr"],
            SETTING_OVERLAY_OVER_SQYRE ["overlay", "overlay button", "over sqyre", "on top", "show overlay", "sqyre window"],
            SETTING_CLICK_FLASH_MS ["click", "flash", "marker", "duration", "milliseconds", "advanced"],
            SETTING_WHILE_BUDGET ["while", "safety budget", "iterations", "loop", "max_iterations", "endless", "stop endless", "advanced"],
            SETTING_RUN_MACRO_DEPTH ["run macro", "nesting", "depth", "recursion", "nested", "advanced"],
        }
        SUBSECTION_RECORDING "Recording" ["recording", "record"] => SettingsUi::draw_macro_recording {
            SETTING_HIDE_WHILE_RECORDING ["hide", "recording", "points", "search areas", "snapshot"],
            SETTING_RECORD_THRESHOLDS ["recording", "record", "threshold", "wait", "pause", "move", "tap", "snap", "distance", "advanced"],
        }
        SUBSECTION_HOTKEYS "Hotkeys" ["hotkeys", "hotkey", "shortcuts"] => SettingsUi::draw_macro_hotkeys {
            SETTING_HOTKEY_TAGS_FOCUSED ["hotkey", "hotkeys", "tags", "focused", "focus", "program", "while focused"],
            SETTING_PANIC_KEY ["panic", "panic key", "stop key", "esc", "escape", "abort", "emergency", "record"],
            SETTING_RETRIGGER ["hotkey", "while running", "restart", "retrigger", "already running", "running macro"],
            SETTING_DEFAULT_TRIGGER ["hotkey", "trigger", "press", "release", "new macro", "fire"],
        }
        SUBSECTION_IMAGE_SEARCH "Image Search" ["image search", "detection"] => SettingsUi::draw_macro_image_search {
            SETTING_VARIANT_EXIT_EARLY ["variant", "variants", "exit early", "early exit", "first match", "image search", "icon variants"],
            SETTING_IMAGE_SEARCH_DISTANCE ["image search", "close-match", "close match", "distance", "duplicate", "nearby", "advanced"],
        }
        SUBSECTION_ACTION_DEFAULTS "New macros & actions" ["defaults", "new actions", "new macros", "action defaults"] => SettingsUi::draw_macro_action_defaults {
            SETTING_DEFAULT_DELAYS ["delay", "delays", "keyboard", "mouse", "new macro", "default"],
            SETTING_LOG_IMAGE_EDGE ["log image", "max edge", "image size", "meta image", "annotated", "advanced"],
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
            "Highlight the currently executing action",
            ht::SET_RUN_ROW_HL,
        );

        rows.checkbox(
            ui,
            &SETTING_CLICK_FX,
            &mut self.settings.runtime.click_effect,
            "Flash a marker where clicks land",
            ht::SET_CLICK_MARKER,
        );

        rows.checkbox(
            ui,
            &SETTING_RELEASE_HELD,
            &mut self.settings.runtime.release_held_inputs_on_end,
            "Release held keys and buttons when a macro ends",
            ht::SET_RELEASE_KEYS,
        );

        rows.checkbox(
            ui,
            &SETTING_RESTORE_CURSOR,
            &mut self.settings.runtime.restore_cursor_on_end,
            "Restore the mouse position when a macro ends",
            ht::SET_RESTORE_CURSOR,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_PRESS_STOPS,
            &mut self.settings.overlay.overlay_press_stops_run,
            "Overlay buttons stop the running macro",
            ht::SET_OVL_STOP,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_IN_DETECTION,
            &mut self.settings.overlay.overlay_buttons_in_detection,
            "Overlay buttons appear in detection",
            ht::SET_CAPTURE_BUTTONS,
        );

        rows.checkbox(
            ui,
            &SETTING_OVERLAY_OVER_SQYRE,
            &mut self.settings.overlay.overlay_buttons_over_sqyre,
            "Show overlay buttons over Sqyre",
            ht::SET_BUTTONS_FRONT,
        );

        rows.advanced(
            ui,
            "settings_macros_playback_advanced",
            &[
                &SETTING_CLICK_FLASH_MS,
                &SETTING_WHILE_BUDGET,
                &SETTING_RUN_MACRO_DEPTH,
            ],
            |ui, rows| {
                rows.row(&SETTING_CLICK_FLASH_MS, || {
                    dirty_labeled_num(
                        ui,
                        &mut self.settings.runtime.click_flash_ms,
                        "Click marker stays visible for:",
                        ht::SET_CLICK_FLASH_MS,
                        |e| {
                            e.range(
                                sqyre_persist::MIN_CLICK_FLASH_MS
                                    ..=sqyre_persist::MAX_CLICK_FLASH_MS,
                            )
                            .speed(50)
                            .suffix(" ms")
                        },
                    )
                });

                rows.row(&SETTING_WHILE_BUDGET, || {
                    dirty_labeled_num(
                        ui,
                        &mut self.settings.runtime.while_max_iterations,
                        "Stop endless loops after:",
                        ht::SET_WHILE_BUDGET,
                        |e| {
                            e.range(
                                sqyre_persist::MIN_WHILE_MAX_ITERATIONS
                                    ..=sqyre_persist::MAX_WHILE_MAX_ITERATIONS,
                            )
                            .speed(1000)
                            .suffix(" iterations")
                        },
                    )
                });

                rows.row(&SETTING_RUN_MACRO_DEPTH, || {
                    dirty_labeled_num(
                        ui,
                        &mut self.settings.runtime.run_macro_max_depth,
                        "Limit nested Run Macro calls:",
                        ht::SET_RUN_DEPTH,
                        |e| {
                            e.range(
                                sqyre_persist::MIN_RUN_MACRO_MAX_DEPTH
                                    ..=sqyre_persist::MAX_RUN_MACRO_MAX_DEPTH,
                            )
                            .speed(1)
                        },
                    )
                });
            },
        );
    }

    fn draw_macro_recording(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);
        rows.checkbox(
            ui,
            &SETTING_HIDE_WHILE_RECORDING,
            &mut self.settings.ui.hide_app_during_recording,
            "Hide Sqyre while recording points and search areas",
            ht::SET_HIDE_ON_RECORD,
        );

        rows.advanced(
            ui,
            "settings_macros_recording_advanced",
            &[&SETTING_RECORD_THRESHOLDS],
            |ui, rows| {
                if dirty_labeled_num(
                    ui,
                    &mut self.settings.runtime.record_wait_threshold_ms,
                    "Write a Wait after a pause of:",
                    ht::SET_REC_WAIT,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_RECORD_WAIT_THRESHOLD_MS
                                ..=sqyre_persist::MAX_RECORD_WAIT_THRESHOLD_MS,
                        )
                        .speed(5)
                        .suffix(" ms")
                    },
                ) {
                    rows.mark_dirty();
                }
                if dirty_labeled_num(
                    ui,
                    &mut self.settings.runtime.record_move_min_distance,
                    "Drop mouse moves shorter than:",
                    ht::SET_REC_MOVE,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_RECORD_MOVE_MIN_DISTANCE
                                ..=sqyre_persist::MAX_RECORD_MOVE_MIN_DISTANCE,
                        )
                        .speed(1)
                        .suffix(" px")
                    },
                ) {
                    rows.mark_dirty();
                }
                if dirty_labeled_num(
                    ui,
                    &mut self.settings.runtime.record_tap_max_ms,
                    "Clicks held longer than this become down/up:",
                    ht::SET_REC_TAP,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_RECORD_TAP_MAX_MS
                                ..=sqyre_persist::MAX_RECORD_TAP_MAX_MS,
                        )
                        .speed(10)
                        .suffix(" ms")
                    },
                ) {
                    rows.mark_dirty();
                }
                if dirty_labeled_num(
                    ui,
                    &mut self.settings.runtime.record_snap_point_px,
                    "Snap recorded points to saved points within:",
                    ht::SET_REC_SNAP,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_RECORD_SNAP_POINT_PX
                                ..=sqyre_persist::MAX_RECORD_SNAP_POINT_PX,
                        )
                        .speed(1)
                        .suffix(" px")
                    },
                ) {
                    rows.mark_dirty();
                }
            },
        );
    }

    fn draw_macro_hotkeys(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows, macro_hotkeys) = (&mut *cx.ui, &mut *cx.rows, cx.macro_hotkeys);
        rows.checkbox(
            ui,
            &SETTING_HOTKEY_TAGS_FOCUSED,
            &mut self.settings.runtime.hotkey_tags_while_focused,
            "Select hotkey tags while a Program is focused",
            ht::SET_HOTKEY_TAGS,
        );

        rows.labeled(
            ui,
            &SETTING_PANIC_KEY,
            "Panic/stop key:",
            Some(ht::SET_PANIC_KEY),
            |ui, rows| {
                let label = if self.settings.runtime.panic_key.trim().is_empty() {
                    "(disabled)".to_string()
                } else {
                    self.settings.runtime.panic_key.trim().to_string()
                };
                ui.monospace(label);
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
                    self.settings.runtime.panic_key = "esc".to_string();
                    rows.mark_dirty();
                }
                if ui
                    .add(crate::widgets::Button::clear("Disable panic/stop key"))
                    .clicked()
                {
                    self.settings.runtime.panic_key.clear();
                    rows.mark_dirty();
                }
            },
        );

        rows.labeled(
            ui,
            &SETTING_RETRIGGER,
            "Hotkey pressed while its macro is running:",
            Some(ht::SET_RETRIGGER),
            |ui, rows| {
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
            },
        );

        rows.labeled(
            ui,
            &SETTING_DEFAULT_TRIGGER,
            "New macro hotkeys fire on:",
            Some(ht::SET_DEFAULT_TRIGGER),
            |ui, rows| {
                let mut trigger = sqyre_hotkeys::HotkeyTrigger::parse(
                    &self.settings.runtime.default_hotkey_trigger,
                );
                crate::widgets::show_combo_ui(
                    ui,
                    "settings_default_hotkey_trigger",
                    trigger.as_str(),
                    crate::widgets::ComboUiOpts::default(),
                    |ui| {
                        ui.selectable_value(
                            &mut trigger,
                            sqyre_hotkeys::HotkeyTrigger::Press,
                            "press",
                        );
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
            },
        );
    }

    /// Defaults stamped onto new macros; action defaults are edited per type
    /// in the Add Action picker.
    fn draw_macro_action_defaults(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);

        rows.labeled(
            ui,
            &SETTING_DEFAULT_DELAYS,
            "New macro delays — key:",
            Some(ht::SET_DEFAULT_DELAYS),
            |ui, rows| {
                if dirty_num(
                    ui,
                    &mut self.settings.runtime.default_keyboard_delay_ms,
                    ht::SET_DEFAULT_DELAYS,
                    |d| d.range(0..=60_000).speed(5).suffix(" ms"),
                ) {
                    rows.mark_dirty();
                }
                ui.label("mouse:");
                if dirty_num(
                    ui,
                    &mut self.settings.runtime.default_mouse_delay_ms,
                    ht::SET_DEFAULT_DELAYS,
                    |d| d.range(0..=60_000).speed(5).suffix(" ms"),
                ) {
                    rows.mark_dirty();
                }
            },
        );

        rows.labeled(
            ui,
            &SETTING_LOG_IMAGE_EDGE,
            "Logged search images capped at:",
            None,
            |ui, rows| {
                if dirty_num(
                    ui,
                    &mut self.settings.runtime.log_image_max_edge,
                    ht::SET_LOG_IMAGE_EDGE,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_LOG_IMAGE_MAX_EDGE
                                ..=sqyre_persist::MAX_LOG_IMAGE_MAX_EDGE,
                        )
                        .speed(32)
                        .suffix(" px")
                    },
                ) {
                    rows.mark_dirty();
                }
            },
        );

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
            "Stop at the first matching icon variant",
            ht::SET_VARIANT_STOP,
        );

        rows.advanced(
            ui,
            "settings_macros_image_search_advanced",
            &[&SETTING_IMAGE_SEARCH_DISTANCE],
            |ui, rows| {
                ui.horizontal(|ui| {
                    ui.label("Ignore nearby duplicate image matches:");
                    if dirty_num(
                        ui,
                        &mut self.settings.runtime.image_search_close_matches_distance,
                        ht::SET_DEDUP_PX,
                        |d| d.range(0..=100).speed(1).suffix(" px"),
                    ) {
                        rows.mark_dirty();
                    }
                });
            },
        );
    }
}
