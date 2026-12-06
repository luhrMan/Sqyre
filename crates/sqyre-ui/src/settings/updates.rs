//! Updates settings section.

use super::common::*;
use super::*;

impl SettingsUi {
    pub(super) fn draw_updates(
        &mut self,
        ui: &mut egui::Ui,
        update: &mut dyn Updater,
        q: &str,
        section_hit: bool,
    ) {
        let flatpak = self.avail.features.flatpak;

        if setting_visible(q, section_hit, SETTING_UPDATE_VERSION) {
            ui.label(format!("Current version: {}", update.version()));
        }

        if flatpak {
            if setting_visible(q, section_hit, SETTING_UPDATE_ACTIONS) {
                ui.label(
                    "Flatpak install: updates come from flatpak update or your software center \
                     (in-app self-replace is not supported).",
                );
            }
            return;
        }

        if setting_visible(q, section_hit, SETTING_AUTO_UPDATE)
            && dirty_checkbox(
                ui,
                &mut self.settings.data.auto_update_check,
                "Check for updates on startup",
                ht::SET_UPDATE_CHECK,
            )
        {
            self.mark_dirty();
        }

        if setting_visible(q, section_hit, SETTING_UPDATE_INTERVAL) {
            ui.horizontal(|ui| {
                ui.label("Check for updates every:");
                let mut v = self.settings.data.update_check_interval_hours;
                if ui
                    .add(
                        crate::widgets::num_entry(&mut v)
                            .range(
                                sqyre_persist::MIN_UPDATE_CHECK_INTERVAL_HOURS
                                    ..=sqyre_persist::MAX_UPDATE_CHECK_INTERVAL_HOURS,
                            )
                            .speed(1)
                            .suffix(" hours"),
                    )
                    .on_hover_text(ht::SET_UPDATE_INTERVAL)
                    .changed()
                {
                    self.settings.data.update_check_interval_hours = v;
                    self.mark_dirty();
                }
            });
            ui.label(
                egui::RichText::new("0 hours checks once per launch.")
                    .small()
                    .weak(),
            );
        }

        if setting_visible(q, section_hit, SETTING_UPDATE_PRERELEASE)
            && dirty_checkbox(
                ui,
                &mut self.settings.data.update_include_prerelease,
                "Include pre-release versions",
                ht::SET_UPDATE_PRERELEASE,
            )
        {
            self.mark_dirty();
        }

        if setting_visible(q, section_hit, SETTING_UPDATE_ACTIONS) {
            ui.horizontal(|ui| {
                let busy = update.is_busy();
                if ui
                    .add_enabled(
                        !busy,
                        crate::widgets::IconButton::new(
                            egui_phosphor::regular::ARROW_CLOCKWISE,
                            ht::SET_UPDATE_NOW,
                            None,
                        ),
                    )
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
                                crate::widgets::IconButton::new(
                                    egui_phosphor::regular::DOWNLOAD_SIMPLE,
                                    "Download & install",
                                    None,
                                ),
                            )
                            .clicked() =>
                    {
                        update.start_download();
                    }
                    UpdatePhase::Ready { .. }
                        if crate::widgets::icon_button(
                            ui,
                            egui_phosphor::regular::ARROW_CLOCKWISE,
                            "Restart to finish",
                        )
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
                crate::widgets::loading_line(ui, egui::RichText::new(status).weak().small());
            } else {
                ui.label(egui::RichText::new(status).weak().small());
            }
        }
    }
}
