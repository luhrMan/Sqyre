//! Overlay button settings persist + icon picker window.

use super::{DataEditor, DataEditorCtx};
use egui;
use sqyre_domain::{EntityTarget, ProgramEntityKind};
use sqyre_persist::{
    default_overlay_position, CatalogView, EntityOp, OverlayButtonConfig, ProgramCatalog,
    UserSettings, DEFAULT_OVERLAY_BUTTON_SIZE, DEFAULT_OVERLAY_FALLBACK_SCREEN_H,
    DEFAULT_OVERLAY_FALLBACK_SCREEN_W,
};

/// Primary-monitor desktop rect `(x, y, w, h)` for centering new overlay buttons.
pub(crate) fn primary_overlay_screen_rect(catalog: &ProgramCatalog) -> (f32, f32, f32, f32) {
    if let Some(r) = crate::host::get()
        .monitors()
        .preferred_rects()
        .into_iter()
        .find(|r| r.w > 1 && r.h > 1)
    {
        return (r.x as f32, r.y as f32, r.w as f32, r.h as f32);
    }
    let key = catalog.resolution_key();
    if let Some((w, h)) = key.split_once('x') {
        if let (Ok(w), Ok(h)) = (w.parse::<f32>(), h.parse::<f32>()) {
            if w > 1.0 && h > 1.0 {
                return (0.0, 0.0, w, h);
            }
        }
    }
    (
        0.0,
        0.0,
        DEFAULT_OVERLAY_FALLBACK_SCREEN_W,
        DEFAULT_OVERLAY_FALLBACK_SCREEN_H,
    )
}

/// Centered default `(x, y)` for a new overlay button on the primary monitor.
pub(crate) fn default_overlay_xy(catalog: &ProgramCatalog, index: usize) -> (f32, f32) {
    let (sx, sy, sw, sh) = primary_overlay_screen_rect(catalog);
    default_overlay_position(sx, sy, sw, sh, DEFAULT_OVERLAY_BUTTON_SIZE, index)
}

/// The change storing `btn` as its button's new fields.
pub(crate) fn button_update(btn: OverlayButtonConfig) -> EntityOp {
    EntityOp::Update {
        target: EntityTarget::of(ProgramEntityKind::OverlayButton, &btn.program, &btn.name),
        value: btn.into(),
    }
}

impl DataEditor {
    /// Save settings, reporting a failure on the banner.
    pub(crate) fn persist_settings(&mut self, settings: &mut UserSettings) -> bool {
        let saved = crate::settings::save_to_banner(settings, &mut self.status_banner, "settings");
        if saved {
            self.status_banner.clear();
        }
        saved
    }

    /// The change setting `enabled` on the overlay button with viewport id
    /// `id`, for the caller to commit; syncs the open form when it is
    /// selected. `None` when there is no such button.
    pub fn set_overlay_button_enabled(
        &mut self,
        catalog: &ProgramCatalog,
        id: &str,
        enabled: bool,
    ) -> Option<EntityOp> {
        let mut btn = catalog.overlay_button(id)?.clone();
        btn.enabled = enabled;
        if self.selected_overlay_button_id().as_deref() == Some(id) {
            self.drafts.overlay.enabled = enabled;
        }
        Some(button_update(btn))
    }

    /// Keep the open overlay form on the button a renamed macro's button
    /// became.
    pub fn rename_overlay_form_macro(&mut self, old_name: &str, new_name: &str) {
        if self.drafts.overlay.macro_name == old_name {
            self.drafts.overlay.macro_name = new_name.to_string();
        }
        if matches!(
            self.nav.tab,
            super::EditorTab::Entity(ProgramEntityKind::OverlayButton)
        ) && self.nav.selected_entity.as_deref() == Some(old_name)
        {
            self.nav.selected_entity = Some(new_name.to_string());
        }
    }

    /// Drop the Overlay tab's selection when its macro (so its button) was
    /// deleted.
    pub fn forget_overlay_macro(&mut self, name: &str) {
        if self.nav.tab == super::EditorTab::Entity(ProgramEntityKind::OverlayButton)
            && self.nav.selected_entity.as_deref() == Some(name)
        {
            self.nav.selected_entity = None;
            self.prompts.overlay_icon_picker_for = None;
            self.reset_overlay_form();
        }
    }

    /// Save the Overlay form into the selected button. Picking another
    /// macro renames the button (its key is the macro name).
    pub(crate) fn apply_overlay_update(&mut self, env: &mut DataEditorCtx<'_>, ppp: f32) {
        let Some(name) = self.nav.selected_entity.clone() else {
            self.status_banner
                .set_err("Select an overlay button first.");
            return;
        };
        let Some(prog) = self.selected_program_or_err() else {
            return;
        };
        let Some(mut btn) = self
            .selected_overlay_button(CatalogView::new(env.library.catalog()))
            .cloned()
        else {
            self.status_banner.set_err("Overlay button not found.");
            return;
        };
        btn.enabled = self.drafts.overlay.enabled;
        btn.x = self.drafts.overlay.x;
        btn.y = self.drafts.overlay.y;
        btn.size = self.drafts.overlay.size;
        self.drafts.overlay.apply_style_to_config(&mut btn);
        let mut ops = Vec::new();
        if btn.is_quick_access_hub() {
            sqyre_persist::repair_quick_access_hub(&mut btn);
            btn.visibility_gate = Default::default();
            btn.corner_radius = sqyre_persist::bounds::OVERLAY_CORNER_RADIUS.clamp(btn.size * 0.5);
            // Persist edge-docked coords so form X/Y match what the face shows.
            let size_px = (btn.size * ppp.max(0.01)).round().max(1.0);
            let (mon_x, mon_y, mon_w, mon_h) =
                crate::host::desktop::monitor_for_point(btn.x, btn.y);
            let _ = sqyre_persist::snap_hub_button_to_monitor(
                &mut btn, mon_x, mon_y, mon_w, mon_h, size_px,
            );
            self.drafts.overlay.x = btn.x;
            self.drafts.overlay.y = btn.y;
        } else {
            let macro_name = self.drafts.overlay.macro_name.trim().to_string();
            if macro_name.is_empty() {
                self.status_banner.set_err("Pick a macro.");
                return;
            }
            if macro_name != name {
                ops.push(EntityOp::Rename {
                    target: EntityTarget::of(ProgramEntityKind::OverlayButton, &prog, &name),
                    new_name: macro_name.clone(),
                    replace: None,
                });
                btn.set_identity(&prog, &macro_name);
            }
            btn.icon = self.drafts.overlay.icon.clone();
            btn.point = self.drafts.overlay.point.trim().to_string();
            btn.visibility_gate = self.drafts.overlay.gate.to_config();
        }
        let renamed_to = btn.name.clone();
        ops.push(button_update(btn));
        if let Some(committed) = self.commit(env, &ops) {
            self.nav.selected_entity = Some(renamed_to);
            self.say_saved("Saved overlay button.", committed);
        }
    }

    pub(crate) fn draw_overlay_icon_picker(
        &mut self,
        ctx: &egui::Context,
        settings: &mut UserSettings,
    ) {
        let Some(button_id) = self.prompts.overlay_icon_picker_for.clone() else {
            return;
        };
        if sqyre_persist::is_quick_access_hub_id(&button_id) {
            self.prompts.overlay_icon_picker_for = None;
            return;
        }
        if self.selected_overlay_button_id().as_deref() != Some(button_id.as_str()) {
            self.prompts.overlay_icon_picker_for = None;
            return;
        }
        let current = self.drafts.overlay.icon.clone();
        let mut open = true;
        let mut close = false;
        let constrain = crate::layout::dialog_constrain_rect(ctx).size();
        // Salt bump drops huge sizes persisted from earlier ratchets.
        let picker_id = egui::Id::new(("overlay_icon_picker", "resize_v4"));
        crate::layout::show_floater(
            ctx,
            crate::layout::FloaterOpts::panel(
                "Choose overlay icon",
                picker_id,
                &mut open,
                crate::layout::FLOATER_MIN_MODAL,
                [420.0, 480.0],
            )
            .collapsible(false)
            .default_pos(egui::pos2(120.0, 80.0))
            .max_size(egui::vec2(constrain.x.min(720.0), constrain.y.min(900.0)))
            .escape_closes(true),
            |ui| {
                let body = ui
                    .scope(|ui| {
                        crate::help::label(ui, egui_phosphor::regular::SMILEY, "Icons");
                        if let Some(id) = crate::icons::overlay::show_icon_picker_grid(
                            ui,
                            &current,
                            &mut self.prompts.overlay_icon_search,
                        ) {
                            self.drafts.overlay.icon = id.to_string();
                            close = true;
                        }
                    })
                    .response;
                crate::help::tip(body, crate::help::DE_OVERLAY_ICON_PICKER);
            },
        );
        if !open || close {
            self.prompts.overlay_icon_picker_for = None;
        }
        let _ = settings; // form-edited; persist via Save
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data_editor::form_fields::{FormDrafts, OverlayFields};
    use crate::data_editor::nav::EditorNav;
    use crate::data_editor::EditorTab;
    use sqyre_persist::OverlayButtonConfig;

    fn catalog_with_button() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.create_program("Game").unwrap();
        cat.upsert_entity("Game", OverlayButtonConfig::new("Farm", ""))
            .unwrap();
        cat
    }

    #[test]
    fn set_overlay_button_enabled_syncs_form() {
        let cat = catalog_with_button();
        let mut ed = DataEditor {
            nav: EditorNav {
                tab: EditorTab::Entity(ProgramEntityKind::OverlayButton),
                selected_program: Some("Game".into()),
                selected_entity: Some("Farm".into()),
                ..Default::default()
            },
            drafts: FormDrafts {
                overlay: OverlayFields {
                    enabled: true,
                    ..Default::default()
                },
                ..Default::default()
            },
            ..Default::default()
        };

        let op = ed.set_overlay_button_enabled(&cat, "Game~Farm", false);
        let Some(EntityOp::Update {
            value: sqyre_persist::EntityValue::OverlayButton(btn),
            ..
        }) = op
        else {
            panic!("not a button update: {op:?}");
        };
        assert!(!btn.enabled);
        assert!(
            cat.overlay_button("Game~Farm").unwrap().enabled,
            "unchanged until committed"
        );
        assert!(!ed.drafts.overlay.enabled);
        assert!(ed
            .set_overlay_button_enabled(&cat, "missing", false)
            .is_none());
    }

    #[test]
    fn open_entity_focuses_overlay_button() {
        let cat = catalog_with_button();
        let mut ed = DataEditor::default();
        ed.open_entity(
            EditorTab::Entity(ProgramEntityKind::OverlayButton),
            "Game",
            "Farm",
            &cat,
            &UserSettings::default(),
        );
        assert_eq!(
            ed.nav.tab,
            EditorTab::Entity(ProgramEntityKind::OverlayButton)
        );
        assert_eq!(ed.nav.selected_program.as_deref(), Some("Game"));
        assert_eq!(ed.nav.selected_entity.as_deref(), Some("Farm"));
        assert_eq!(ed.drafts.overlay.macro_name, "Farm");
    }
}
