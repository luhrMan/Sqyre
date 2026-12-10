//! The entity tabs' forms beyond their lifecycle ([`FormState`]): the name
//! and fields Update saves, what New starts from, clearing the form and
//! what follows a create. The tools (Screen Cap, Match Check) edit no entity
//! and have none.

use super::form_state::{
    AtlasesForm, FormState, ItemsForm, MasksForm, OverlayForm, PointsForm, ProgramsForm,
    SearchAreasForm,
};
use super::overlay::{default_overlay_xy, overlay_button_from_form};
use super::persist::UpdateError;
use super::{DataEditor, DataEditorCtx, EditorTab};
use sqyre_domain::{EntityChange, EntityTarget, ProgramEntityKind};
use sqyre_persist::{CatalogView, EntityValue, PersistError, ProgramCatalog, ProgramFields};

/// What a form's value is made against.
pub(crate) struct ValueCtx<'a> {
    pub(crate) catalog: &'a ProgramCatalog,
    /// The selected program (the entity tabs need one).
    pub(crate) program: Option<&'a str>,
    /// The name Update gives the entity.
    pub(crate) new_name: &'a str,
    /// Points per pixel, for docking the Quick Access hub.
    pub(crate) ppp: f32,
}

/// The name New asks for and the value it starts from (`None`: the kind's
/// defaults).
pub(crate) struct NewEntity {
    pub(crate) preferred: String,
    pub(crate) value: Option<EntityValue>,
}

pub(crate) trait EntityForm: FormState {
    /// The name Update gives the entity.
    fn draft_name(&self, ed: &DataEditor, _catalog: &ProgramCatalog) -> String {
        ed.drafts.name.trim().to_string()
    }

    /// The entity's fields as the form holds them.
    fn to_value(&self, ed: &mut DataEditor, at: &ValueCtx<'_>) -> Result<EntityValue, UpdateError>;

    /// What New creates: the form's name and the kind's defaults.
    fn new_entity(
        &self,
        ed: &DataEditor,
        _env: &DataEditorCtx<'_>,
        _program: Option<&str>,
    ) -> Result<NewEntity, UpdateError> {
        Ok(NewEntity {
            preferred: ed.drafts.name.clone(),
            value: None,
        })
    }

    /// Clear the form, as with nothing selected.
    fn reset(&self, ed: &mut DataEditor);

    /// After New created and selected the entity; `Some` replaces the
    /// banner's "Created" message.
    fn after_create(
        &self,
        _ed: &mut DataEditor,
        _env: &DataEditorCtx<'_>,
        _msg: &str,
    ) -> Option<String> {
        None
    }
}

/// The form of an entity tab; `None` for the tools.
pub(crate) fn entity_form(tab: EditorTab) -> Option<&'static dyn EntityForm> {
    Some(match tab {
        EditorTab::Programs => &ProgramsForm,
        EditorTab::Entity(ProgramEntityKind::Item) => &ItemsForm,
        EditorTab::Entity(ProgramEntityKind::Point) => &PointsForm,
        EditorTab::Entity(ProgramEntityKind::SearchArea) => &SearchAreasForm,
        EditorTab::Entity(ProgramEntityKind::Mask) => &MasksForm,
        EditorTab::Entity(ProgramEntityKind::Atlas) => &AtlasesForm,
        EditorTab::Entity(ProgramEntityKind::OverlayButton) => &OverlayForm,
        EditorTab::ScreenCap | EditorTab::MatchCheck => return None,
    })
}

fn program_of<'a>(at: &ValueCtx<'a>) -> Result<&'a str, UpdateError> {
    at.program.ok_or(UpdateError::NoProgram)
}

impl EntityForm for ProgramsForm {
    fn to_value(&self, ed: &mut DataEditor, at: &ValueCtx<'_>) -> Result<EntityValue, UpdateError> {
        let mut tags = ed.drafts.tags.clone();
        if let Some(old) = &ed.nav.selected_program {
            // The form's tags follow the rename it makes.
            sqyre_domain::apply_tag_change(
                &mut tags,
                &EntityChange::Renamed {
                    target: EntityTarget::Program(old.clone()),
                    new_name: at.new_name.to_string(),
                },
            );
        }
        Ok(ProgramFields {
            process_path: ed.drafts.program.process_path.clone(),
            window_title: ed.drafts.program.window_title.clone(),
            tags,
        }
        .into())
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.drafts.name.clear();
        ed.drafts.program.process_path.clear();
        ed.drafts.program.window_title.clear();
        ed.drafts.tags.clear();
        ed.drafts.tag_draft.clear();
    }
}

impl EntityForm for ItemsForm {
    fn to_value(
        &self,
        ed: &mut DataEditor,
        _at: &ValueCtx<'_>,
    ) -> Result<EntityValue, UpdateError> {
        Ok(ed.drafts.item().ok_or(UpdateError::ItemGrid)?.into())
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.reset_item_form();
    }
}

impl EntityForm for PointsForm {
    fn to_value(
        &self,
        ed: &mut DataEditor,
        _at: &ValueCtx<'_>,
    ) -> Result<EntityValue, UpdateError> {
        Ok(ed.drafts.point().into())
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.drafts.name.clear();
    }

    /// A new point records its position from the next click.
    fn after_create(
        &self,
        _ed: &mut DataEditor,
        env: &DataEditorCtx<'_>,
        msg: &str,
    ) -> Option<String> {
        if env.screen_click.is_armed() {
            return None;
        }
        env.screen_click.arm_point();
        Some(format!("{msg} Recording… left-click to capture X/Y."))
    }
}

impl EntityForm for SearchAreasForm {
    fn to_value(
        &self,
        ed: &mut DataEditor,
        _at: &ValueCtx<'_>,
    ) -> Result<EntityValue, UpdateError> {
        Ok(ed
            .drafts
            .search_area()
            .ok_or(UpdateError::SearchAreaGrid)?
            .into())
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.drafts.name.clear();
    }

    /// A new search area records its corners from the next two clicks.
    fn after_create(
        &self,
        _ed: &mut DataEditor,
        env: &DataEditorCtx<'_>,
        msg: &str,
    ) -> Option<String> {
        if env.screen_click.is_armed() {
            return None;
        }
        env.screen_click.arm_search_area();
        Some(format!("{msg} Recording… click two corners."))
    }
}

impl EntityForm for MasksForm {
    fn to_value(
        &self,
        ed: &mut DataEditor,
        _at: &ValueCtx<'_>,
    ) -> Result<EntityValue, UpdateError> {
        Ok(ed.drafts.mask().ok_or(UpdateError::MaskShape)?.into())
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.reset_mask_form();
    }
}

impl EntityForm for AtlasesForm {
    fn to_value(&self, ed: &mut DataEditor, at: &ValueCtx<'_>) -> Result<EntityValue, UpdateError> {
        check_atlas_members(ed, at.catalog, program_of(at)?)?;
        Ok(ed.drafts.atlas().into())
    }

    fn new_entity(
        &self,
        ed: &DataEditor,
        _env: &DataEditorCtx<'_>,
        _program: Option<&str>,
    ) -> Result<NewEntity, UpdateError> {
        if ed.drafts.atlas.members.is_empty() {
            return Err(UpdateError::EmptyAtlas);
        }
        Ok(NewEntity {
            preferred: ed.drafts.name.clone(),
            value: Some(ed.drafts.atlas().into()),
        })
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.reset_atlas_form();
    }
}

/// Every member of the form's atlas is in `prog`.
fn check_atlas_members(
    ed: &DataEditor,
    catalog: &ProgramCatalog,
    prog: &str,
) -> Result<(), UpdateError> {
    if ed.drafts.atlas.members.is_empty() {
        return Err(UpdateError::EmptyAtlas);
    }
    let res = catalog.resolution_key().to_string();
    let Some(p) = catalog.get(prog) else {
        return Ok(());
    };
    for member in &ed.drafts.atlas.members {
        let present = p
            .entity_names(member.kind.entity_kind(), &res)
            .iter()
            .any(|(key, _)| *key == member.name);
        if !present {
            return Err(UpdateError::MissingMember {
                kind: member.kind,
                name: member.name.clone(),
                program: prog.to_string(),
            });
        }
    }
    Ok(())
}

impl EntityForm for OverlayForm {
    /// A button is named after its macro; the Quick Access hub keeps its
    /// name.
    fn draft_name(&self, ed: &DataEditor, catalog: &ProgramCatalog) -> String {
        match ed.selected_overlay_button(CatalogView::new(catalog)) {
            Some(btn) if btn.is_quick_access_hub() => btn.name.clone(),
            _ => ed.drafts.overlay.macro_name.trim().to_string(),
        }
    }

    fn to_value(&self, ed: &mut DataEditor, at: &ValueCtx<'_>) -> Result<EntityValue, UpdateError> {
        let program = program_of(at)?;
        let btn = ed
            .selected_overlay_button(CatalogView::new(at.catalog))
            .cloned()
            .ok_or(UpdateError::NoOverlayButton)?;
        Ok(overlay_button_from_form(ed, btn, program, at.new_name, at.ppp).into())
    }

    /// A new button in `program` for the first macro without one there.
    fn new_entity(
        &self,
        _ed: &DataEditor,
        env: &DataEditorCtx<'_>,
        program: Option<&str>,
    ) -> Result<NewEntity, UpdateError> {
        let prog = program.ok_or(UpdateError::NoProgram)?;
        let catalog = env.library.catalog();
        let taken = catalog
            .get(prog)
            .map(|p| p.overlay_buttons.len())
            .unwrap_or_default();
        let Some(m) = env
            .library
            .macros()
            .iter()
            .find(|m| !catalog.has_entity(ProgramEntityKind::OverlayButton, prog, &m.name))
        else {
            return Err(PersistError::Message(format!(
                "Every macro already has an overlay button in {prog}."
            ))
            .into());
        };
        let mut btn = env.settings.overlay.new_button(&m.name, prog);
        btn.icon = crate::icons::overlay::DEFAULT_ICON_ID.into();
        (btn.x, btn.y) = default_overlay_xy(catalog, taken);
        Ok(NewEntity {
            preferred: btn.name.clone(),
            value: Some(btn.into()),
        })
    }

    fn reset(&self, ed: &mut DataEditor) {
        ed.reset_overlay_form();
    }
}
