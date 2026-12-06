//! Concrete pages built on [`crate::ui::layout`] + [`crate::ui::widgets`].
//!
//! Every page shares the same layout (`sqyre_main_page`); [`Page`] selects what
//! is displayed. Navigation lives in [`crate::ui::construction::nav`].

pub mod dataeditor;
pub mod mainpage;
pub mod settings;

pub use mainpage::SqyreLite;

use eframe::egui;

/// Which page is being displayed. Exhaustive; no stringly routing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Page {
    /// Main page (default landing).
    #[default]
    MainPage,
    /// Settings page.
    Settings,
    /// Data editor page.
    DataEditor,
}

impl Page {
    /// `(target, icon, name)` icon-only nav tabs, in display order.
    /// `icon` = egui-phosphor glyph; `name` = hover tooltip + accessibility name.
    pub const NAV_TARGETS: &'static [(Page, &'static str, &'static str)] = &[
        (Page::MainPage, egui_phosphor::regular::HOUSE, "Home"),
        (Page::Settings, egui_phosphor::regular::GEAR, "Settings"),
        (
            Page::DataEditor,
            egui_phosphor::regular::FOLDER,
            "Data Editor",
        ),
    ];

    /// Render this page's contents in the middle pane (same surrounding layout).
    pub fn render(self, ui: &mut egui::Ui) {
        match self {
            Page::MainPage => mainpage::render(ui),
            Page::Settings => settings::render(ui),
            Page::DataEditor => dataeditor::render(ui),
        }
    }
}
