//! Views that keep entity names or cached images follow a committed change
//! through [`ChangeObserver`]; the app hands every [`ChangeReport`] to all of
//! them in one place.

use sqyre_domain::{EntityChange, EntityTarget, ProgramEntityKind};
use sqyre_persist::{CatalogView, ChangeReport};

/// A view that follows the library's changes.
pub trait ChangeObserver {
    fn observe(&mut self, report: &ChangeReport, catalog: CatalogView<'_>);
}

/// Every target `report` touched, under its old name for renames and
/// deletes and its new one for creates, updates and renames.
pub(crate) fn touched(report: &ChangeReport) -> Vec<EntityTarget> {
    let mut out: Vec<EntityTarget> = report
        .created
        .iter()
        .chain(&report.updated)
        .chain(&report.replaced)
        .cloned()
        .collect();
    for change in &report.changes {
        match change {
            EntityChange::Renamed { target, new_name } => {
                out.push(target.clone());
                out.push(target.renamed(new_name));
            }
            EntityChange::Deleted(target) => out.push(target.clone()),
        }
    }
    out
}

/// The item a target's icon files belong to: an item, or a variant's item.
pub(crate) fn item_of(target: &EntityTarget) -> Option<(&str, &str)> {
    match target {
        EntityTarget::Of {
            kind: ProgramEntityKind::Item,
            program,
            name,
        }
        | EntityTarget::Variant {
            program,
            item: name,
            ..
        } => Some((program, name)),
        _ => None,
    }
}

/// The host's cached search templates and masks, which are read from the
/// item icons and entity images a change rewrites.
pub struct SearchTemplates;

impl ChangeObserver for SearchTemplates {
    fn observe(&mut self, report: &ChangeReport, catalog: CatalogView<'_>) {
        let host = crate::host::get();
        for target in touched(report) {
            if let Some((program, item)) = item_of(&target) {
                host.search_images_changed(&catalog.icons_dir(program).join(item));
            } else if let EntityTarget::Of {
                kind: ProgramEntityKind::Mask | ProgramEntityKind::SearchArea,
                ..
            } = &target
            {
                host.search_images_changed(&catalog.entity_image(&target));
            }
        }
    }
}

impl ChangeObserver for crate::icons::cache::IconCache {
    fn observe(&mut self, report: &ChangeReport, catalog: CatalogView<'_>) {
        for target in touched(report) {
            if let Some((program, item)) = item_of(&target) {
                self.invalidate_item(catalog, program, item);
            } else if let EntityTarget::Of {
                kind: ProgramEntityKind::Mask | ProgramEntityKind::SearchArea,
                ..
            } = &target
            {
                self.invalidate_path(&catalog.entity_image(&target));
            }
        }
    }
}

impl ChangeObserver for crate::preview_tooltip::PreviewTooltipCache {
    fn observe(&mut self, report: &ChangeReport, _catalog: CatalogView<'_>) {
        for target in touched(report) {
            if let EntityTarget::Of {
                kind: ProgramEntityKind::Point | ProgramEntityKind::SearchArea,
                name,
                ..
            } = &target
            {
                self.invalidate_entity(name);
            }
        }
    }
}

impl ChangeObserver for crate::macro_page::yaml_builder::MacroYamlBuilderUi {
    fn observe(&mut self, report: &ChangeReport, _catalog: CatalogView<'_>) {
        for change in &report.changes {
            match change {
                EntityChange::Renamed {
                    target: EntityTarget::Macro(old),
                    new_name,
                } => self.on_macro_renamed(old, new_name),
                EntityChange::Deleted(EntityTarget::Macro(name)) => self.on_macro_deleted(name),
                EntityChange::Renamed { .. } | EntityChange::Deleted(_) => {}
            }
        }
    }
}

impl ChangeObserver for crate::data_editor::DataEditor {
    fn observe(&mut self, report: &ChangeReport, catalog: CatalogView<'_>) {
        for change in &report.changes {
            match change {
                EntityChange::Renamed {
                    target: EntityTarget::Macro(old),
                    new_name,
                } => self.rename_overlay_form_macro(old, new_name),
                EntityChange::Deleted(EntityTarget::Macro(name)) => self.forget_overlay_macro(name),
                EntityChange::Renamed { .. } | EntityChange::Deleted(_) => {}
            }
        }
        self.close_icon_picker_if_gone(catalog);
    }
}
