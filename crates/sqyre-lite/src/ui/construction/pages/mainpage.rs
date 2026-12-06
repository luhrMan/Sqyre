//! Main page implementation (sqyre-lite): concrete app that builds the UI page.
//!
//! One [`sqyre_main_page`] shell every frame; only the middle pane (and
//! optionally toolbar/panel contents) changes with the active
//! [`Page`]. Navigation uses [`PageNav`]; nav widgets only emit a target.
//! Scaffolding only — no page content yet.

use eframe::egui;

use crate::ui::construction::nav::PageNav;
use crate::ui::nav::{sqyre_back_button, sqyre_nav_button};
use crate::ui::sqyre_main_page;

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
        let can_go_back = self.page_nav.can_go_back();
        let mut nav_clicked: Option<Page> = None;
        let mut go_back = false;

        sqyre_main_page(
            ui,
            egui::Id::new("main_page"), // stable id ⇒ panel chrome persists across pages
            |_ui| {},                   // top toolbar
            |ui| render_nav(ui, can_go_back, &mut nav_clicked, &mut go_back), // left panel
            |_ui| {},                   // right panel
            |ui| active.render(ui),     // middle pane: match active page
            |_ui| {},                   // floating buttons
        );

        if go_back {
            self.page_nav.go_back();
        } else if let Some(target) = nav_clicked {
            self.page_nav.navigate_to(target);
        }
    }
}

/// Render the left-panel nav; emit targets, don't route here.
fn render_nav(
    ui: &mut egui::Ui,
    can_go_back: bool,
    nav_clicked: &mut Option<Page>,
    go_back: &mut bool,
) {
    // Page back is separate from page selection.
    if can_go_back && sqyre_back_button(ui).clicked() {
        *go_back = true;
    }

    for (target, icon, name) in Page::NAV_TARGETS {
        let response = sqyre_nav_button(ui, icon, name);
        if response.clicked() {
            *nav_clicked = Some(*target);
        }
    }
}

/// Render the main-page contents in the middle pane (scaffolding only).
pub fn render(_ui: &mut egui::Ui) {}
