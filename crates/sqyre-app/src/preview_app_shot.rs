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
    list: crate::app_shot::AppList,
    capture: Option<crate::screen_pick::ShotRx>,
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
        let desired = sqyre_ui::preview_tooltip::panel_viewport_size(ui);
        let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
        ui.painter().rect_filled(
            rect,
            sqyre_ui::theme::RADIUS_SM,
            sqyre_ui::theme::tokens().canvas_raised,
        );
        let body = rect.shrink(12.0);
        let combo_w = (body.width() - 8.0).clamp(120.0, 360.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            ui.set_max_width(combo_w);
            if shot.status.is_empty() && shot.capture.is_none() {
                ui.label(crate::app_shot::CHOOSE_HEADING);
            } else {
                shot.paint_status(ui);
            }
            shot.prepare(ui.ctx());
            shot.start_if_chosen(ui, "panel_app_shot", Some(combo_w));
        });
        sqyre_ui::data_editor_preview::paint_preview_frame(ui.painter(), rect);
        rect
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
        if self.capture.is_some() {
            ui.label(self.status.as_str());
        } else if !self.status.is_empty() {
            ui.colored_label(sqyre_ui::theme::tokens().danger, self.status.as_str());
        }
    }

    fn start_if_chosen(&mut self, ui: &mut egui::Ui, id_salt: &str, width: Option<f32>) {
        let Some(app) = self.list.show(ui, id_salt, width) else {
            return;
        };
        if self.capture.is_some() {
            return;
        }
        self.status = crate::app_shot::taking_picture_of(app.shown());
        self.capture = Some(crate::screen_pick::spawn_app_shot(
            ui.ctx(),
            app.package,
            app.label,
        ));
    }
}
