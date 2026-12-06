//! App run (sqyre-lite): register egui-phosphor + apply theme, then run.
//!
//! Concrete page implementation lives in [`crate::ui::construction::pages`].

use crate::ui::ui_vars;

use super::pages::mainpage::SqyreLite;

/// Run sqyre-lite: register egui-phosphor + apply theme, then the app.
pub fn run() -> eframe::Result<()> {
    eframe::run_native(
        "sqyre-lite",
        eframe::NativeOptions::default(),
        Box::new(|cc| {
            // Register egui-phosphor + apply sqyre-lite egui theme.
            ui_vars::apply_theme(&cc.egui_ctx);
            Ok(Box::new(SqyreLite::new()))
        }),
    )
}
