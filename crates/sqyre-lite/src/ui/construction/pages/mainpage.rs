//! Main page implementation (sqyre-lite): concrete app that builds the UI page.
//!
//! One [`sqyre_main_page`] shell every frame; only the middle pane (and
//! optionally toolbar/panel contents) changes with the active
//! [`Page`]. Navigation uses [`PageNav`]; nav widgets only emit a target.
//! Scaffolding only — no page content yet.

use eframe::egui;

use crate::ui::construction::nav::PageNav;
use crate::ui::ui_vars::{NAME_ICON, NAME_LABEL};
use crate::ui::{pair_labeled, sqyre_frameless_button, sqyre_list, sqyre_main_page};

use super::Page;

/// A selectable right-panel entry. Minimal sqyre-lite model (no domain wiring).
#[derive(Debug, Clone)]
pub struct Item {
    /// Display name; also the value bound to the top-toolbar Name pair.
    pub name: String,
}

impl Item {
    /// Construct an item with `name`.
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into() }
    }
}

/// Application state.
pub struct SqyreLite {
    /// Page routing: active page + back-stack.
    page_nav: PageNav,
    /// Right-panel items (placeholder seeds; minimal model).
    items: Vec<Item>,
    /// Currently selected right-panel item, if any.
    selected: Option<usize>,
}

impl SqyreLite {
    /// Construct sqyre-lite on the main page with placeholder items, nothing selected.
    pub fn new() -> Self {
        Self {
            page_nav: PageNav::new(Page::MainPage),
            items: placeholder_items(),
            selected: None,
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
        let items = &self.items;
        let selected = self.selected;
        let mut nav_clicked: Option<Page> = None;
        let mut rename: Option<(usize, String)> = None;
        let mut selection_change: Option<usize> = None;

        sqyre_main_page(
            ui,
            egui::Id::new("main_page"), // stable id ⇒ panel chrome persists across pages
            // top toolbar: Name pair bound to the selected right-panel item
            |ui| render_name_pair(ui, items, selected, &mut rename),
            |_ui| {}, // left panel list
            // right panel: minimal app-wide selectable vertical list
            |ui| render_right_panel(ui, items, selected, &mut selection_change),
            |ui| active.render(ui), // middle pane: match active page
            |_ui| {},               // floating buttons
            |ui| render_nav(ui, &mut nav_clicked), // persistent icon tab strip, bottom of left panel
        );

        // Apply edits after painting; keep a single source of truth.
        apply_rename(&mut self.items, rename);
        if let Some(idx) = selection_change {
            self.selected = Some(idx);
        }
        if let Some(target) = nav_clicked {
            self.page_nav.navigate_to(target);
        }
    }
}

/// Top-toolbar **Name** paired widget: semantic icon + name, editable; bound to
/// the selected right-panel item. Editing renames that item (two-way). With no
/// selection the Name is empty + still paired, and editing is a no-op.
fn render_name_pair(
    ui: &mut egui::Ui,
    items: &[Item],
    selected: Option<usize>,
    rename_out: &mut Option<(usize, String)>,
) {
    let mut name = selected
        .and_then(|i| items.get(i))
        .map(|item| item.name.clone())
        .unwrap_or_default();

    let inner = pair_labeled(ui, NAME_ICON, NAME_LABEL, |ui| {
        ui.add(egui::TextEdit::singleline(&mut name))
    });

    if inner.inner.changed() {
        if let Some(idx) = selected {
            *rename_out = Some((idx, name));
        }
    }
}

/// Right panel: minimal app-wide selectable vertical list; clicking a row
/// selects it. Renamed items reflect their current `name`.
fn render_right_panel(
    ui: &mut egui::Ui,
    items: &[Item],
    selected: Option<usize>,
    selection_out: &mut Option<usize>,
) {
    sqyre_list(ui, |ui| {
        for (i, item) in items.iter().enumerate() {
            if ui
                .selectable_label(selected == Some(i), item.name.as_str())
                .clicked()
            {
                *selection_out = Some(i);
            }
        }
    });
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

/// Apply a recorded rename to `items`, ignoring out-of-range indices.
fn apply_rename(items: &mut [Item], rename: Option<(usize, String)>) {
    if let Some((idx, name)) = rename {
        if let Some(item) = items.get_mut(idx) {
            item.name = name;
        }
    }
}

/// Minimal placeholder items seeding the right-panel list (no domain model).
fn placeholder_items() -> Vec<Item> {
    vec![
        Item::new("Item 1"),
        Item::new("Item 2"),
        Item::new("Item 3"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn painted_text(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Text(text) => Some(text.galley.text().to_owned()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn name_pair_shows_selected_item_name() {
        let items = vec![Item::new("Alpha"), Item::new("Beta")];
        let mut rename = None;
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_name_pair(ui, &items, Some(1), &mut rename);
        });
        let painted = painted_text(&output);
        assert!(
            painted.iter().any(|t| t.contains("Beta")),
            "selected name must paint: {painted:?}"
        );
        assert!(rename.is_none(), "passive frame must not record a rename");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn name_pair_empty_and_still_paired_when_nothing_selected() {
        let items = vec![Item::new("Alpha")];
        let mut rename = None;
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_name_pair(ui, &items, None, &mut rename);
        });
        let painted = painted_text(&output);
        assert!(
            !painted.iter().any(|t| t.contains("Alpha")),
            "no selection ⇒ empty name, not another item's name: {painted:?}"
        );
        assert!(rename.is_none(), "no selection ⇒ rename is a no-op");
        // One shared pair frame still paints (one filled rect).
        let filled = output
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => rect.fill.a() > 0,
                _ => false,
            })
            .count();
        assert_eq!(filled, 1, "Name pair stays paired when empty");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn right_panel_lists_every_item() {
        let items = vec![Item::new("One"), Item::new("Two"), Item::new("Three")];
        let mut selection_change = None;
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            render_right_panel(ui, &items, None, &mut selection_change);
        });
        let painted = painted_text(&output);
        for name in ["One", "Two", "Three"] {
            assert!(
                painted.iter().any(|t| t.contains(name)),
                "{name} missing: {painted:?}"
            );
        }
        assert!(selection_change.is_none(), "passive frame selects nothing");
        output.drop_without_applying_deltas();
    }

    #[test]
    fn apply_rename_renames_selected_and_ignores_out_of_range() {
        let mut items = vec![Item::new("a"), Item::new("b")];
        apply_rename(&mut items, Some((1, "renamed".to_owned())));
        assert_eq!(items[0].name, "a");
        assert_eq!(items[1].name, "renamed");

        apply_rename(&mut items, Some((9, "x".to_owned())));
        assert_eq!(items.len(), 2, "out-of-range index adds nothing");
        assert_eq!(
            items[1].name, "renamed",
            "out-of-range index renames nothing"
        );

        apply_rename(&mut items, None);
        assert_eq!(items[1].name, "renamed", "no rename ⇒ unchanged");
    }
}
