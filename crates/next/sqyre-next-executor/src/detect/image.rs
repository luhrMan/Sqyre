//! Image Search: items' icon variants matched in the search area.
//!
//! The targets are the action's items (a `{variable}` read as one item per
//! line) plus those its tags take in, in its sort order. Each item is
//! matched by each variant file; with variant early exit, an item's first
//! variant that is found ends its search. A find lies at the match's
//! top-left plus half the icon. Over a range of cells, each item is matched
//! in each block of cells its size covers, and a found block claims its
//! cells from the items after it.

use super::{Find, ItemFind, Looked, Miss, Searcher};
use crate::coords::{rect, Coords};
use crate::run::{Frame, Runner, Step};
use sqyre_next_domain::{
    expand_image_search_targets, grid_item_placements, kind, ordered_item_targets, Action,
    CatalogItemRef, CoordRef, EntityId, EntityName, ImageSearch, Item, ItemRef, ItemSortInfo,
    ItemTarget, NameKey, Percent, VariableStore, PROGRAM_DELIMITER,
};
use sqyre_next_ports::{Capture, DesktopRect, ImageBuf, SearchInput};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// One item to look for, with its files.
struct Target {
    label: String,
    item: Option<Item>,
    name: String,
    variants: Vec<(String, PathBuf)>,
    mask: Option<PathBuf>,
}

/// The variant a file holds: the stem after `{item}~`, else Original.
pub(crate) fn variant_name(path: &Path, item: &str) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    match stem.split_once(PROGRAM_DELIMITER) {
        Some((head, variant)) if NameKey::of(head) == NameKey::of(item) => variant.to_string(),
        _ => "Original".to_string(),
    }
}

struct Items {
    action: EntityId<kind::Action>,
    area: CoordRef<kind::SearchArea>,
    targets: Vec<Target>,
    blur: u32,
    flip: sqyre_next_domain::PlaneFlip,
    method: sqyre_next_domain::MatchMethod,
    scale: Percent<u32>,
    threshold: f64,
}

impl Items {
    /// `target`'s finds in `region`, whose top-left is `origin` on the
    /// desktop.
    fn match_in(
        &self,
        runner: &Runner<'_>,
        target: &Target,
        region: &ImageBuf,
        origin: (i32, i32),
    ) -> Result<Vec<Find>, Miss> {
        let mut finds = Vec::new();
        for (variant, path) in &target.variants {
            let input = SearchInput {
                region,
                template: path,
                mask: target.mask.as_deref(),
                blur: self.blur,
                flip: self.flip,
                method: self.method,
                scale: self.scale,
                threshold: self.threshold,
                close_distance: runner.kit.options.close_match_distance,
            };
            let out = runner.kit.services.templates.search(&input)?;
            let (w, h) = out.template_size;
            let (w, h) = (i32::try_from(w).unwrap_or(0), i32::try_from(h).unwrap_or(0));
            let item = |name: &str| ItemFind {
                item: target.name.clone(),
                variant: name.to_string(),
                stack_max: target
                    .item
                    .as_ref()
                    .map_or(0, |i| i64::from(i.stack_max.get())),
                rows: target.item.as_ref().map_or(1, |i| i64::from(i.rows.get())),
                cols: target.item.as_ref().map_or(1, |i| i64::from(i.cols.get())),
                width: i64::from(w),
                height: i64::from(h),
            };
            let found = out.hits.len();
            finds.extend(out.hits.iter().map(|hit| Find {
                rect: DesktopRect::new(origin.0 + hit.x, origin.1 + hit.y, w.max(1), h.max(1)),
                name: target.label.clone(),
                item: Some(item(variant)),
            }));
            if runner.verbose() {
                let best = out.best.map_or("none".into(), |b| format!("{b:.3}"));
                runner.log(
                    self.action,
                    format!(
                        "{} {variant}: {found} found, best {best} vs {:.3}",
                        target.label, self.threshold
                    ),
                );
            }
            if found > 0 && runner.kit.options.variant_exit_early {
                break;
            }
        }
        Ok(finds)
    }
}

impl Searcher for Items {
    fn search(
        &mut self,
        runner: &Runner<'_>,
        capture: &Capture,
        vars: &VariableStore,
    ) -> Result<Looked, Miss> {
        let origin = (capture.rect.x, capture.rect.y);
        let mut finds = Vec::new();
        let target = Coords::target(&self.area, vars, "search area")?;
        let Some(selection) = target.cells else {
            for target in &self.targets {
                finds.extend(self.match_in(runner, target, &capture.image, origin)?);
            }
            return Ok(finds.into());
        };
        let grid = runner.coords.grid(&target.area, vars)?;
        let mut occupied: HashSet<(i32, i32)> = HashSet::new();
        for target in &self.targets {
            let size = target.item.as_ref().map_or((1, 1), |i| {
                (
                    i32::try_from(i.rows.get()).unwrap_or(1),
                    i32::try_from(i.cols.get()).unwrap_or(1),
                )
            });
            for placement in
                grid_item_placements(grid.edges, (grid.rows, grid.cols), &selection, size)
            {
                if placement.overlaps_occupied(&occupied) {
                    continue;
                }
                let r = rect(placement.rect);
                let local = DesktopRect::new(r.x - origin.0, r.y - origin.1, r.w, r.h);
                let Some(region) = capture.image.crop(local) else {
                    continue;
                };
                let at = (origin.0 + local.x.max(0), origin.1 + local.y.max(0));
                let found = self.match_in(runner, target, &region, at)?;
                if !found.is_empty() {
                    placement.claim_into(&mut occupied);
                }
                finds.extend(found);
            }
        }
        Ok(finds.into())
    }

    fn outputs(&self, _vars: &mut VariableStore, _looked: &Looked) {}
}

impl Runner<'_> {
    pub(crate) fn image_search(
        &mut self,
        action: &Action,
        search: &ImageSearch,
        frame: &mut Frame<'_>,
    ) -> Step {
        let explicit = crate::text::item_targets(&search.targets, &frame.vars)
            .into_iter()
            .map(ItemRef::Item)
            .collect::<Vec<_>>();
        let programs = self.coords.programs();
        let catalog: Vec<CatalogItemRef> = programs
            .iter()
            .flat_map(|(program, p)| {
                p.items.iter().map(move |(name, item)| CatalogItemRef {
                    target: ItemTarget {
                        item: sqyre_next_domain::EntityRef {
                            program: program.clone(),
                            name: name.clone(),
                        },
                        variant: None,
                    },
                    tags: item.tags.clone(),
                })
            })
            .collect();
        let expanded = expand_image_search_targets(&explicit, &search.target_tags, &catalog);
        let item_of = |t: &ItemTarget| {
            programs
                .get(t.item.program.key())
                .and_then(|p| p.items.get(t.item.name.key()))
        };
        let infos: Vec<ItemSortInfo> = expanded
            .iter()
            .map(|r| {
                let item = match r {
                    ItemRef::Item(t) => item_of(t),
                    _ => None,
                };
                ItemSortInfo::new(r.clone(), item)
            })
            .collect();
        let ordered = ordered_item_targets(
            &infos,
            search.sort_by,
            search.sort_then,
            &search.tag_priority,
        );
        let mut targets = Vec::new();
        for r in ordered {
            let ItemRef::Item(t) = r else { continue };
            let item = item_of(&t).cloned();
            let program = t.item.program.key();
            let files = self.kit.catalog.variant_files(program, t.item.name.key());
            let name = t.item.name.as_str().to_string();
            let variants: Vec<(String, PathBuf)> = files
                .into_iter()
                .map(|path| (variant_name(&path, &name), path))
                .filter(|(v, _)| {
                    t.variant
                        .as_ref()
                        .is_none_or(|want: &EntityName<kind::Variant>| {
                            NameKey::of(v) == *want.key()
                        })
                })
                .collect();
            let label = format!("{}{PROGRAM_DELIMITER}{name}", t.item.program);
            if variants.is_empty() {
                self.log(action.id, format!("{label} has no icon to look for"));
                continue;
            }
            let mask = item
                .as_ref()
                .filter(|i| !i.mask.is_empty())
                .and_then(|i| self.kit.catalog.mask_file(program, i.mask.key()));
            targets.push(Target {
                label,
                item,
                name,
                variants,
                mask,
            });
        }
        let mut items = Items {
            action: action.id,
            area: search.detection.search_area.clone(),
            targets,
            blur: u32::try_from(search.blur).unwrap_or(0),
            flip: search.plane_flip,
            method: search.match_method,
            scale: Percent(u32::try_from(search.match_scale_percent.0).unwrap_or(100)),
            threshold: search.tolerance,
        };
        self.detect(action, &search.detection, frame, &mut items)
    }
}
