//! Sound settings section.

use super::common::*;
use super::*;

settings_section! {
    SOUND_SECTION "Sound" ["sound", "audio", "cue"] {
        SOUND_ROWS "" [] => SettingsUi::draw_sound {
            SETTING_FINISH_SOUND "Play a sound when a macro finishes" help ht::SET_FINISH_CUE ["finish sound", "macro finishes", "complete"],
            SETTING_UI_SOUNDS ["ui sounds", "adding", "deleting", "add/delete"],
            SETTING_SOUND_VOLUME ["volume", "sound volume"],
            SETTING_SOUND_FILES ["sound file", "custom sound", "mp3", "cue file", "built-in"],
        }
    }
}

impl SettingsUi {
    fn draw_sound(&mut self, cx: &mut SectionCx<'_, '_>) {
        let (ui, rows) = (&mut *cx.ui, &mut *cx.rows);
        rows.checkbox(
            ui,
            &SETTING_FINISH_SOUND,
            &mut self.settings.sound.play_finish_sound,
        );

        if rows.shows(&SETTING_UI_SOUNDS) {
            rows.check(
                ui,
                &mut self.settings.sound.play_add_sound,
                "Play a sound when adding",
                ht::SET_ADD_DEL_CUES,
            );
            rows.check(
                ui,
                &mut self.settings.sound.play_delete_sound,
                "Play a sound when deleting",
                ht::SET_ADD_DEL_CUES,
            );
        }

        if rows.shows(&SETTING_SOUND_VOLUME) {
            ui.horizontal(|ui| {
                ui.label("Sound volume:");
                let mut pct = (self.settings.sound.sound_volume * 100.0).round() as i32;
                if ui
                    .add(
                        egui::Slider::new(&mut pct, {
                            let b = sqyre_persist::bounds::SOUND_VOLUME;
                            (b.min * 100.0) as i32..=(b.max * 100.0) as i32
                        })
                        .suffix("%"),
                    )
                    .on_hover_text(ht::SET_CUE_VOLUME)
                    .changed()
                {
                    self.settings.sound.sound_volume = pct as f32 / 100.0;
                    rows.mark_dirty();
                }
            });
        }

        if rows.shows(&SETTING_SOUND_FILES) {
            self.sound_file_row(
                ui,
                rows,
                "Finish sound:",
                PickPurpose::FinishSound,
                ht::SET_FINISH_FILE,
                |s| &mut s.sound.finish_sound_file,
            );
            self.sound_file_row(
                ui,
                rows,
                "Add sound:",
                PickPurpose::AddSound,
                ht::SET_ADD_FILE,
                |s| &mut s.sound.add_sound_file,
            );
            self.sound_file_row(
                ui,
                rows,
                "Delete sound:",
                PickPurpose::DeleteSound,
                ht::SET_DELETE_FILE,
                |s| &mut s.sound.delete_sound_file,
            );
        }
    }

    /// Cue-sound file row: current file name, a picker, and a built-in reset.
    fn sound_file_row(
        &mut self,
        ui: &mut egui::Ui,
        rows: &mut SettingsRows<'_>,
        label: &str,
        purpose: PickPurpose,
        help: &str,
        field: impl Fn(&mut UserSettings) -> &mut String,
    ) {
        ui.horizontal(|ui| {
            ui.label(label).on_hover_text(help);
            let path = field(&mut self.settings);
            let name = if path.trim().is_empty() {
                "built-in".to_string()
            } else {
                std::path::Path::new(path.trim())
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.trim().to_string())
            };
            ui.label(crate::text::caption(name));
            if crate::host::get().can_pick_file(purpose)
                && settings_choose_btn(ui, "Choose…").clicked()
            {
                crate::host::get().pick_file(purpose, "Choose cue sound", None);
            }
            if !field(&mut self.settings).trim().is_empty()
                && ui
                    .add(crate::widgets::Button::icon(
                        egui_phosphor::regular::HOUSE,
                        "Use built-in sound",
                    ))
                    .clicked()
            {
                field(&mut self.settings).clear();
                rows.mark_dirty();
            }
        });
    }
}
