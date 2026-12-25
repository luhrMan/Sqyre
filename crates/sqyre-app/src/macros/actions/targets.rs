//! What the action tree's rows show of the library: an Image Search's items
//! and each referenced program's icon.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::{Action, ActionKind, ItemRef, Macro, NameKey};
use sqyre_persist::Library;
use sqyre_ui::{Segment, TargetCell, TargetGroup, TargetLook, TargetTint, TreeNode, TreeRow};

use crate::catalog::{item_icon, variant_icon, EntityImages};
use crate::core::LibraryData;
use crate::view;

/// Tint one item by a filter list (`action-tree.md`): an
/// exclude it carries wins over an include it carries;
/// neither is untinted.
fn tint_for_tags(
    tags: &[sqyre_domain::TagName],
    filters: &[sqyre_domain::TagFilter],
) -> TargetTint {
    let has = |filter: &sqyre_domain::TagFilter| {
        !filter.is_blank() && tags.iter().any(|tag| tag == filter.tag())
    };
    if filters.iter().filter(|f| !f.is_include()).any(&has) {
        TargetTint::Exclude
    } else if filters.iter().filter(|f| f.is_include()).any(has) {
        TargetTint::Include
    } else {
        TargetTint::None
    }
}

/// Every program item in `library` as a catalog ref with its
/// tags, for resolving Image Search target sets.
fn catalog_item_refs(library: &sqyre_persist::Library) -> Vec<sqyre_domain::CatalogItemRef> {
    library
        .programs()
        .entries()
        .flat_map(|(_, program_name, program)| {
            program
                .items
                .entries()
                .map(move |(_, item_name, item)| sqyre_domain::CatalogItemRef {
                    target: sqyre_domain::ItemTarget {
                        item: sqyre_domain::EntityRef {
                            program: program_name.clone(),
                            name: item_name.clone(),
                        },
                        variant: None,
                    },
                    tags: item.tags.clone(),
                })
        })
        .collect()
}

/// One Image Search's tooltip grids (`action-tree.md`): each
/// tag filter's items, then the set it will search, all in
/// search order.
fn image_search_targets(
    search: &sqyre_domain::ImageSearch,
    library: &sqyre_persist::Library,
    icons: &EntityImages,
) -> Arc<[TargetGroup]> {
    let catalog = catalog_item_refs(library);
    let item_of = |target: &sqyre_domain::ItemTarget| {
        let items = &library.program(target.item.program.key())?.items;
        let id = items.id(target.item.name.key())?;
        items.by_id(id).map(|(_, item)| (id, item))
    };
    let cell = |target: ItemRef| {
        let ItemRef::Item(target) = target else {
            return None;
        };
        let found = item_of(&target);
        let variants = found.and_then(|(id, _)| match &target.variant {
            // A target naming one variant searches only that one.
            Some(only) => Some(Arc::from([variant_icon(library, icons, id, only)?])),
            None => icons.get(&Segment::Item(id)).cloned(),
        });
        Some(TargetCell {
            name: target.item.name.as_str().to_string(),
            tint: tint_for_tags(
                found.map_or(&[], |(_, item)| item.tags.as_slice()),
                &search.target_tags,
            ),
            variants: variants.unwrap_or_default(),
        })
    };
    let cells = |targets: Vec<ItemRef>| -> Vec<TargetCell> {
        let infos: Vec<sqyre_domain::ItemSortInfo> = targets
            .into_iter()
            .map(|target| {
                let item = match &target {
                    ItemRef::Item(found) => item_of(found).map(|(_, item)| item),
                    _ => None,
                };
                sqyre_domain::ItemSortInfo::new(target, item)
            })
            .collect();
        sqyre_domain::ordered_item_targets(
            &infos,
            search.sort_by,
            search.sort_then,
            &search.tag_priority,
        )
        .into_iter()
        .filter_map(cell)
        .collect()
    };
    let filters = search.target_tags.iter().filter(|f| !f.is_blank());
    let mut groups: Vec<TargetGroup> = filters
        .map(|filter| {
            let members = catalog.iter().filter(|item| {
                item.tags.contains(filter.tag())
                    && (!filter.is_include()
                        || sqyre_domain::item_matches_tag_filters(&item.tags, &search.target_tags))
            });
            TargetGroup {
                title: filter.tag().as_str().to_string(),
                tint: if filter.is_include() {
                    TargetTint::Include
                } else {
                    TargetTint::Exclude
                },
                cells: cells(
                    members
                        .map(|item| ItemRef::Item(item.target.clone()))
                        .collect(),
                ),
            }
        })
        .collect();
    let searched = cells(sqyre_domain::expand_image_search_targets(
        &search.targets,
        &search.target_tags,
        &catalog,
    ));
    if !searched.is_empty() {
        groups.push(TargetGroup {
            title: "Items".to_string(),
            tint: TargetTint::None,
            cells: searched,
        });
    }
    groups.into()
}

/// The looks of an Image Search's picked targets, aligned by index for the
/// form's rows (`action-tree.md`). `None` for another action.
pub(super) fn looks(action: &Action, data: &LibraryData) -> Option<Vec<TargetLook>> {
    let ActionKind::ImageSearch(search) = &action.kind else {
        return None;
    };
    let library = data.handle.library();
    let look = |target: &ItemRef| match target {
        ItemRef::Item(found) => {
            let program = found.item.program.key();
            let items = library.program(program).map(|program| &program.items);
            let id = items.and_then(|items| items.id(found.item.name.key()));
            let item = id.and_then(|id| items?.by_id(id));
            let icon = id.and_then(|id| match &found.variant {
                Some(only) => variant_icon(library, &data.images, id, only),
                None => item_icon(library, &data.images, id),
            });
            TargetLook {
                tint: tint_for_tags(
                    item.map_or(&[], |(_, item)| item.tags.as_slice()),
                    &search.target_tags,
                ),
                saved_icon: icon.or_else(|| data.program_icons.get(program).cloned()),
            }
        }
        ItemRef::Var(_) | ItemRef::Malformed(_) => TargetLook::default(),
    };
    Some(search.targets.iter().map(look).collect())
}

/// The rows of the tree of `macro_` (`action-tree.md`), each Image Search's
/// with its tinted target lines, and each with the icon of the first
/// program its action references, or the one a Focus Window's binding
/// names.
pub(super) fn tree_rows(macro_: &Macro, data: &LibraryData) -> Vec<TreeRow> {
    let library = data.handle.library();
    let mut rows = view::summary::build_tree_rows(&macro_.root);
    for row in &mut rows {
        let TreeNode::Action(id) = row.node else {
            continue;
        };
        let Some(action) = macro_.root.find_by_id(id) else {
            continue;
        };
        if let ActionKind::ImageSearch(search) = &action.kind {
            row.targets_tip = image_search_targets(search, library, &data.images);
        }
        row.program_icon = action_program_icon(action, library, &data.program_icons);
    }
    rows
}

/// The saved icon of the program `action` leads its row with:
/// its first referenced program's, or — for a Focus Window
/// not focusing the previous window — the bound program its
/// process path (and title, when set) names.
fn action_program_icon(
    action: &Action,
    library: &Library,
    icons: &std::collections::HashMap<NameKey, Arc<[u8]>>,
) -> Option<Arc<[u8]>> {
    let key = match &action.kind {
        ActionKind::FocusWindow(focus) if !focus.previous => library
            .programs()
            .entries()
            .find(|(_, _, program)| {
                let path = program.meta.process_path.trim();
                !path.is_empty()
                    && path == focus.process_path.trim()
                    && (focus.window_title.trim().is_empty()
                        || program.meta.window_title.trim() == focus.window_title.trim())
            })
            .map(|(_, name, _)| name.key().clone()),
        _ => view::summary::first_referenced_program(action),
    }?;
    icons.get(&key).cloned()
}
