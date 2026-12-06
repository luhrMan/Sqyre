//! Main page implementation (sqyre-lite): concrete app that builds the UI page.
//!
//! One [`sqyre_main_page`] shell every frame; only the middle pane (and
//! optionally toolbar/panel contents) changes with the active
//! [`Page`]. Navigation uses [`PageNav`]; nav widgets only emit a target.
//! Scaffolding only — no page content yet.

use eframe::egui;

use crate::ui::construction::nav::PageNav;
use crate::ui::{sqyre_frameless_button, sqyre_main_page};

use super::Page;

/// Application state.
pub struct SqyreLite {
    /// Page routing: active page + back-stack.
    page_nav: PageNav,
}

impl SqyreLite {
    /// Construct sqyre-lite on the main page.
    pub fn new() -> Self {
        Self {
            page_nav: PageNav::new(Page::MainPage),
        }
    }
}

impl Default for SqyreLite {
    fn default() -> Self {
        Self::new()
    }
}

impl eframe::App for SqyreLite {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // Same layout every frame; only what's displayed changes.
        let active = self.page_nav.active();
        let mut nav_clicked: Option<Page> = None;

        sqyre_main_page(
            ui,
            egui::Id::new("main_page"), // stable id ⇒ panel chrome persists across pages
            |_ui| {},                   // top toolbar
            |_ui| {},                   // left panel list
            |_ui| {},                   // right panel
            |ui| active.render(ui),     // middle pane: match active page
            |_ui| {},                   // floating buttons
            |ui| render_nav(ui, &mut nav_clicked), // persistent icon tab strip, bottom of left panel
        );

        if let Some(target) = nav_clicked {
            self.page_nav.navigate_to(target);
        }
    }
}

/// Render the persistent icon tab strip (horizontal bar across the bottom of
/// the left panel); emit targets, don't route here. Icons only; hover tooltip
/// + accessibility name from the page name. Frameless buttons.
fn render_nav(ui: &mut egui::Ui, nav_clicked: &mut Option<Page>) {
    ui.horizontal(|ui| {
        for (target, icon, name) in Page::NAV_TARGETS {
            if sqyre_frameless_button(ui, icon, name).clicked() {
                *nav_clicked = Some(*target);
            }
        }
    });
}

/// Render the main-page contents in the middle pane (scaffolding only).
pub fn render(_ui: &mut egui::Ui) {}
