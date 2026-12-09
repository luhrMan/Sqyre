//! Android: when no screen of another app has been saved yet, previews offer an
//! app dropdown that takes a fresh screenshot of the chosen app.

use parking_lot::Mutex;
use sqyre_ui::host::NoSavedScreenUi;
use std::sync::mpsc::TryRecvError;

/// [`NoSavedScreenUi`] for Android previews.
#[derive(Default)]
pub struct PreviewAppShot(Mutex<ShotState>);

/// App dropdown and the in-flight screenshot it starts.
#[derive(Default)]
struct ShotState {
    list: crate::android::app_shot::AppList,
    capture: Option<crate::android::screen_pick::ShotRx>,
    status: String,
}

impl NoSavedScreenUi for PreviewAppShot {
    fn inline(&self, ui: &mut egui::Ui, _err: &str) {
        let mut shot = self.0.lock();
        shot.prepare(ui.ctx());
        shot.paint_status(ui);
        shot.start_if_chosen(ui, "inline_app_shot", None);
    }

    fn panel(&self, ui: &mut egui::Ui, _err: &str) -> egui::Rect {
        let mut shot = self.0.lock();
        sqyre_ui::screen_pick::paint_shot_panel(ui, |ui, combo_w| {
            if shot.status.is_empty() && shot.capture.is_none() {
                ui.label(sqyre_ui::screen_pick::CHOOSE_HEADING);
            } else {
                shot.paint_status(ui);
            }
            shot.prepare(ui.ctx());
            shot.start_if_chosen(ui, "panel_app_shot", Some(combo_w));
        })
    }
}

impl ShotState {
    /// Load the app list and settle a finished screenshot.
    fn prepare(&mut self, ctx: &egui::Context) {
        self.list.ensure_loading(ctx);
        self.list.poll(ctx);
        let Some(rx) = self.capture.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(_)) => {
                self.capture = None;
                self.status.clear();
            }
            Ok(Err(err)) => {
                self.status = err.to_string();
                self.capture = None;
            }
            Err(TryRecvError::Empty) => ctx.request_repaint(),
            Err(TryRecvError::Disconnected) => {
                self.status = "Taking the picture failed.".into();
                self.capture = None;
            }
        }
    }

    fn paint_status(&self, ui: &mut egui::Ui) {
        sqyre_ui::screen_pick::paint_shot_status(ui, self.capture.is_some(), &self.status);
    }

    fn start_if_chosen(&mut self, ui: &mut egui::Ui, id_salt: &str, width: Option<f32>) {
        let Some(app) = self.list.show(ui, id_salt, width) else {
            return;
        };
        if self.capture.is_some() {
            return;
        }
        self.status = sqyre_ui::screen_pick::taking_picture_of(app.shown());
        self.capture = Some(crate::android::screen_pick::spawn_app_shot(
            ui.ctx(),
            app.package,
            app.label,
        ));
    }
}
