//! General settings section.

use super::common::*;
use super::*;

settings_section! {
    GENERAL_SECTION "General" ["general", "application", "behavior"] {
        GENERAL_ROWS "" [] => SettingsUi::draw_general {
            SETTING_LOG_META ["log meta images", "meta images", "ocr", "debug frames", "memory", "action log", "log entries", "log cap"],
            SETTING_WORKER_THREADS ["cpu", "cpus", "threads", "worker", "workers", "rayon", "parallel", "cores", "image work"] if |f| f.worker_threads,
            SETTING_LAST_MACRO "Re-select the last used macro on launch" help ht::SET_LAST_MACRO ["restore", "last macro", "remember", "reopen", "selected"],
            SETTING_CLOSE_TO_TRAY "Closing the window minimizes to the tray" help ht::SET_CLOSE_TO_TRAY ["close", "close to tray", "tray", "minimize", "quit", "exit"],
            SETTING_START_MINIMIZED "Start in the tray" help ht::SET_START_MINIMIZED ["start minimized", "tray", "startup", "launch", "hidden"],
            SETTING_AUTOSTART "Launch on login" help ht::SET_AUTOSTART ["autostart", "launch on login", "login", "boot", "startup"] if |f| f.autostart,
            SETTING_SUSPEND_CAPTURE "Sleep screen capture when idle" help ht::SET_SUSPEND_CAPTURE ["sleep", "idle", "screen capture", "screen sharing", "wake", "suspend", "pipewire"] if |f| f.idle_capture_suspend,
        }
        GENERAL_DIAGNOSTICS "Diagnostics" [] => SettingsUi::draw_diagnostics {
            SETTING_DIAGNOSTICS "Write diagnostic log (diag.log)" help ht::SET_DIAG_LOG ["diagnostic", "diagnostics", "diag", "diag.log", "debug", "troubleshoot", "crash", "log file"] if |f| f.diagnostics,
            SETTING_MEMORY_LOG ["memory", "memory log", "mem.log", "rss", "leak", "sample", "interval"] if |f| f.diagnostics,
        }
    }
}

impl SettingsUi {
    fn draw_general(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);
        if rows.shows(&SETTING_LOG_META) {
            ui.horizontal(|ui| {
                rows.check(
                    ui,
                    &mut self.settings.runtime.save_meta_images,
                    "Log Meta Images",
                    crate::help::SETTING_LOG_META,
                );
                ui.label("Keep at most:");
                rows.num(
                    ui,
                    &mut self.settings.runtime.action_log_max_entries,
                    ht::SET_LOG_CAP,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_ACTION_LOG_MAX_ENTRIES
                                ..=sqyre_persist::MAX_ACTION_LOG_MAX_ENTRIES,
                        )
                        .speed(100)
                        .suffix(" entries")
                    },
                );
            });
        }

        if rows.shows(&SETTING_WORKER_THREADS) {
            let max = sqyre_persist::available_worker_threads();
            let tip = format!(
                    "How many CPU threads Sqyre may use for image search, find pixel, and capture conversion (1–{max} on this machine). Default is {} (16 or fewer). Restart Sqyre after changing.",
                    sqyre_persist::default_worker_threads()
                );
            ui.horizontal(|ui| {
                ui.label("CPU threads for image work:");
                rows.num(ui, &mut self.settings.runtime.worker_threads, &tip, |e| {
                    e.range(sqyre_persist::MIN_WORKER_THREADS..=max).speed(1)
                });
                ui.label(format!("of {max}"));
            });
            ui.label(crate::text::caption(
                "Restart Sqyre for a new thread count to take effect.",
            ));
        }

        rows.checkbox(
            ui,
            &SETTING_LAST_MACRO,
            &mut self.settings.runtime.restore_last_macro,
        );
        rows.checkbox(
            ui,
            &SETTING_CLOSE_TO_TRAY,
            &mut self.settings.data.close_to_tray,
        );
        rows.checkbox(
            ui,
            &SETTING_START_MINIMIZED,
            &mut self.settings.data.start_minimized,
        );
        rows.checkbox(
            ui,
            &SETTING_AUTOSTART,
            &mut self.settings.data.launch_on_login,
        );
        rows.checkbox(
            ui,
            &SETTING_SUSPEND_CAPTURE,
            &mut self.settings.runtime.suspend_screen_capture_when_idle,
        );
    }

    fn draw_diagnostics(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);
        rows.checkbox(
            ui,
            &SETTING_DIAGNOSTICS,
            &mut self.settings.runtime.diagnostic_logging,
        );
        if rows.shows(&SETTING_MEMORY_LOG) {
            ui.horizontal(|ui| {
                rows.check(
                    ui,
                    &mut self.settings.runtime.memory_logging,
                    "Sample memory (mem.log)",
                    ht::SET_MEM_LOG,
                );
                ui.label("every");
                rows.num(
                    ui,
                    &mut self.settings.runtime.memory_logging_interval_ms,
                    ht::SET_MEM_INTERVAL,
                    |e| {
                        e.range(
                            sqyre_persist::MIN_MEMORY_SAMPLE_INTERVAL_MS
                                ..=sqyre_persist::MAX_MEMORY_SAMPLE_INTERVAL_MS,
                        )
                        .speed(500)
                        .suffix(" ms")
                    },
                );
            });
        }
    }
}
