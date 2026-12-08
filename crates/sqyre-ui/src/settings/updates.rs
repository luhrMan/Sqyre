//! Updates settings section.

use super::common::*;
use super::*;

settings_section! {
    UPDATES_SECTION "Updates" ["updates", "github", "release", "version"] {
        UPDATES_ROWS "" [] => SettingsUi::draw_updates {
            SETTING_UPDATE_VERSION ["current version", "version"],
            SETTING_AUTO_UPDATE ["check for updates", "startup", "auto update", "automatic"] if |f| !f.flatpak,
            SETTING_UPDATE_INTERVAL ["interval", "check every", "hours", "frequency", "update check"] if |f| !f.flatpak,
            SETTING_UPDATE_PRERELEASE ["prerelease", "pre-release", "beta", "release candidate", "rc"] if |f| !f.flatpak,
            SETTING_UPDATE_ACTIONS ["check now", "download", "install", "restart", "update status"],
        }
    }
}

impl SettingsUi {
    fn draw_updates(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows, update) = (&mut *cx.ui, &mut *cx.rows, &mut *cx.updater);
        if rows.shows(&SETTING_UPDATE_VERSION) {
            ui.label(format!("Current version: {}", update.version()));
        }

        if rows.features().flatpak {
            if rows.shows(&SETTING_UPDATE_ACTIONS) {
                ui.label(
                    "Flatpak install: updates come from flatpak update or your software center \
                     (in-app self-replace is not supported).",
                );
            }
            return;
        }

        rows.checkbox(
            ui,
            &SETTING_AUTO_UPDATE,
            &mut self.settings.data.auto_update_check,
            "Check for updates on startup",
            ht::SET_UPDATE_CHECK,
        );

        rows.row(&SETTING_UPDATE_INTERVAL, || {
            let changed = dirty_labeled_num(
                ui,
                &mut self.settings.data.update_check_interval_hours,
                "Check for updates every:",
                ht::SET_UPDATE_INTERVAL,
                |e| {
                    e.range(
                        sqyre_persist::MIN_UPDATE_CHECK_INTERVAL_HOURS
                            ..=sqyre_persist::MAX_UPDATE_CHECK_INTERVAL_HOURS,
                    )
                    .speed(1)
                    .suffix(" hours")
                },
            );
            ui.label(crate::text::caption("0 hours checks once per launch."));
            changed
        });

        rows.checkbox(
            ui,
            &SETTING_UPDATE_PRERELEASE,
            &mut self.settings.data.update_include_prerelease,
            "Include pre-release versions",
            ht::SET_UPDATE_PRERELEASE,
        );

        if rows.shows(&SETTING_UPDATE_ACTIONS) {
            ui.horizontal(|ui| {
                let busy = update.is_busy();
                if ui
                    .add_enabled(!busy, crate::widgets::Button::refresh(ht::SET_UPDATE_NOW))
                    .clicked()
                {
                    update.start_check(self.settings.data.update_include_prerelease);
                    ui.ctx().request_repaint();
                }
                match update.phase() {
                    UpdatePhase::Available { .. }
                        if ui
                            .add_enabled(
                                !busy,
                                crate::widgets::Button::icon(
                                    egui_phosphor::regular::DOWNLOAD_SIMPLE,
                                    "Download & install",
                                ),
                            )
                            .clicked() =>
                    {
                        update.start_download();
                    }
                    UpdatePhase::Ready { .. }
                        if ui
                            .add(crate::widgets::Button::icon(
                                egui_phosphor::regular::ARROW_CLOCKWISE,
                                "Restart to finish",
                            ))
                            .clicked() =>
                    {
                        self.restart_requested = true;
                    }
                    _ => {}
                }
            });

            let phase = update.phase();
            let status = match &phase {
                UpdatePhase::Idle => "Update status: idle".to_string(),
                UpdatePhase::Unavailable { reason } => reason.clone(),
                UpdatePhase::Checking => "Checking for updates…".to_string(),
                UpdatePhase::UpToDate => "You are up to date.".to_string(),
                UpdatePhase::Available { version, .. } => {
                    format!("Update available: v{version}")
                }
                UpdatePhase::Downloading { version } => {
                    format!("Downloading v{version}…")
                }
                UpdatePhase::Ready { version } => {
                    format!("v{version} installed. Restart to finish.")
                }
                UpdatePhase::Failed { message } => format!("Update check failed: {message}"),
            };
            if phase.is_working() {
                crate::widgets::loading_line(ui, crate::text::caption(status));
            } else {
                ui.label(crate::text::caption(status));
            }
        }
    }
}
