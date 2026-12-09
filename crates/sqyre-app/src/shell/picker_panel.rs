//! A picker opened from an edit view takes over the visible page's right
//! panel. Nothing is stored: each frame the shell asks which host has a
//! picker open, so closing the picker (Save, Esc, ×) or dismissing its parent
//! puts the page's own panel back.

use eframe::egui;

use super::Page;
use crate::app::SqyreApp;

/// Who owns the open picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerHost {
    /// Data Editor form (window, point, search area, overlay icon).
    DataEditorForm,
    /// Macro tree action edit tip.
    TreeTip,
    /// Add-action defaults edit tip.
    ActionDefaults,
    /// The Add Action picker itself (blank actions to insert).
    AddAction,
    /// Record review edit tip (a dialog over any page).
    RecordTip,
}

/// The host whose picker takes over `page`'s right panel, if any.
pub fn open_host(app: &SqyreApp, page: Page) -> Option<PickerHost> {
    match page {
        Page::DataEditor if app.data_editor.picker_open() => Some(PickerHost::DataEditorForm),
        Page::MacroPage if app.tree.tooltip.picker_open() => Some(PickerHost::TreeTip),
        Page::MacroPage if app.add_action_picker.picker_open() => Some(PickerHost::ActionDefaults),
        Page::MacroPage if app.add_action_picker.is_open() => Some(PickerHost::AddAction),
        _ if app.macro_record.picker_open() => Some(PickerHost::RecordTip),
        _ => None,
    }
}

/// Right-panel slots painting `host`'s picker.
pub fn right_panel(host: PickerHost) -> sqyre_ui::layout::PanelSlots<'static, SqyreApp> {
    sqyre_ui::layout::PanelSlots::middle(move |ui: &mut egui::Ui, app: &mut SqyreApp| {
        paint(app, ui, host);
    })
}

fn paint(app: &mut SqyreApp, ui: &mut egui::Ui, host: PickerHost) {
    if host == PickerHost::AddAction {
        super::macro_page::paint_add_action(app, ui);
        return;
    }
    if host == PickerHost::DataEditorForm {
        let de_ctx = ui.ctx().clone();
        app.data_editor.paint_form_picker(
            ui,
            crate::data_editor_ctx!(app, &de_ctx),
            &mut app.assets.preview_tooltips,
        );
        return;
    }
    let macros: Vec<(String, Vec<String>)> = app
        .workspace
        .macros
        .iter()
        .map(|m| (m.name.clone(), m.tags.clone()))
        .collect();
    let compact = app.settings_ui.settings().ui.compact_program_headers;
    let mut paint = sqyre_ui::paint_ctx::CatalogPaint {
        catalog: sqyre_persist::CatalogView::new(&app.workspace.catalog),
        icons: &mut app.assets.icon_cache,
        previews: &mut app.assets.preview_tooltips,
    };
    match host {
        PickerHost::DataEditorForm | PickerHost::AddAction => {}
        PickerHost::TreeTip => app
            .tree
            .tooltip
            .paint_picker(ui, &mut paint, &macros, compact),
        PickerHost::ActionDefaults => {
            app.add_action_picker
                .paint_picker(ui, &mut paint, &macros, compact);
        }
        PickerHost::RecordTip => {
            if let Some(tip) = app.macro_record.tooltip_mut() {
                tip.paint_picker(ui, &mut paint, &macros, compact);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_ui::action_tooltip::TooltipState;
    use sqyre_ui::pickers::ActivePicker;

    fn frame_texts(app: &mut SqyreApp, ctx: &egui::Context, frame: u32) -> Vec<String> {
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(900.0, 640.0),
                )),
                time: Some(f64::from(frame) * 0.1),
                ..Default::default()
            },
            |ui| super::super::show_panels(app, ui),
        );
        let texts = out
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            })
            .collect();
        out.drop_without_applying_deltas();
        texts
    }

    /// Add Action is a picker: it takes over the macro page's right panel and
    /// closing it puts the macro list back.
    #[test]
    fn add_action_takes_over_the_right_panel_until_closed() {
        let mut app = SqyreApp::for_tests();
        let ctx = egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        crate::shell::navigate_to(&mut app, Page::Settings);
        app.run_command(
            &ctx,
            sqyre_ui::command_palette::CommandKind::OpenAddActionPicker,
        );
        assert_eq!(app.shell.page, Page::MacroPage);
        assert_eq!(
            open_host(&app, Page::MacroPage),
            Some(PickerHost::AddAction)
        );
        let label = sqyre_domain::action_type_table()[0].label;
        let mut shown = false;
        for frame in 0..3 {
            shown |= frame_texts(&mut app, &ctx, frame)
                .iter()
                .any(|t| t == label);
        }
        assert!(shown, "the Add Action picker paints in the right panel");

        app.add_action_picker.close();
        assert_eq!(open_host(&app, Page::MacroPage), None);
        let texts = frame_texts(&mut app, &ctx, 4);
        assert!(!texts.iter().any(|t| t == label));
    }

    #[test]
    fn edit_tip_picker_takes_over_the_collapsed_right_panel_until_closed() {
        let mut app = SqyreApp::for_tests();
        let ctx = egui::Context::default();
        sqyre_ui::theme::install_fonts(&ctx, Default::default());
        app.shell.right_open = false;
        let action = app.workspace.macros[0].root.children()[0].clone();
        app.tree
            .tooltip
            .open_edit(&action, egui::pos2(200.0, 200.0));
        if let TooltipState::Edit(edit) = &mut app.tree.tooltip {
            edit.session.picker = ActivePicker::Macro {
                search: String::new(),
                value: String::new(),
                scroll_to_selection: false,
            };
        }
        assert_eq!(open_host(&app, Page::MacroPage), Some(PickerHost::TreeTip));
        let mut shown = false;
        for frame in 0..3 {
            shown |= frame_texts(&mut app, &ctx, frame)
                .iter()
                .any(|t| t == "Pick macro");
        }
        assert!(shown, "the picker paints in the right panel");
        assert!(
            !app.shell.right_open,
            "the stored panel state is left alone during the takeover"
        );

        if let TooltipState::Edit(edit) = &mut app.tree.tooltip {
            edit.session.picker = ActivePicker::None;
        }
        assert_eq!(open_host(&app, Page::MacroPage), None);
        let texts = frame_texts(&mut app, &ctx, 4);
        assert!(!texts.iter().any(|t| t == "Pick macro"));
        assert!(app.tree.tooltip.is_editing(), "the parent tip stays open");
    }
}
