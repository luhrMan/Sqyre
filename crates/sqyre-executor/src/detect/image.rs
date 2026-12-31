//! Image Search: items' icon variants matched in the search area.
//!
//! The targets are the action's items (a `{variable}` read as one item per
//! line) plus those its tags take in, in its sort order. Each item is
//! matched by each variant file; with variant early exit, an item's first
//! variant that is found ends its search. A find lies at the match's
//! top-left plus half the icon. Over a range of cells, each item is matched
//! in each block of cells its size covers, and a found block claims its
//! cells from the items after it.
//!
//! The items, or the blocks one item is matched in, are searched at once on
//! every core; their finds, claims and log lines are then taken in order, as
//! if searched one after another. A stop ends the search before the next
//! variant.

use super::{Cells, Find, ItemFind, Looked, Miss, Searcher};
use crate::coords::{rect, Coords};
use crate::run::{Frame, Runner, Step};
use crate::RunKit;
use rayon::prelude::*;
use sqyre_domain::{
    expand_image_search_targets, grid_item_placements, kind, ordered_item_targets, variant_name,
    Action, CatalogItemRef, CoordRef, EntityId, EntityName, ImageSearch, Item, ItemRef,
    ItemSortInfo, ItemTarget, Mask, NameKey, Percent, VariableStore, PROGRAM_DELIMITER,
};
use sqyre_ports::{Capture, DesktopRect, ImageBuf, SearchError, SearchInput};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

/// One item to look for, with its files.
struct Target {
    label: String,
    item: Option<Item>,
    name: String,
    variants: Vec<(String, PathBuf)>,
    mask: Option<Mask>,
}

/// What matching one target in one region came to.
struct Matched {
    finds: Result<Vec<Find>, Miss>,
    /// What to log of it, once its turn comes.
    lines: Vec<Line>,
}

/// A log line of a search.
enum Line {
    /// Logged each time.
    Each(String),
    /// Logged once however often it comes up in one action.
    Once(String),
}

/// `search` done for every one of `jobs` at once, answered in their order.
/// The matcher spreads a lone search over the cores itself.
fn at_once<J: Sync, T: Send>(jobs: &[J], search: impl Fn(&J) -> T + Sync) -> Vec<T> {
    match jobs {
        [one] => vec![search(one)],
        many => many.par_iter().map(&search).collect(),
    }
}

struct Items {
    action: EntityId<kind::Action>,
    area: CoordRef<kind::SearchArea>,
    targets: Vec<Target>,
    blur: u32,
    flip: sqyre_domain::PlaneFlip,
    method: sqyre_domain::MatchMethod,
    scale: Percent<u32>,
    threshold: f64,
    /// The [`Line::Once`] lines already logged.
    said: HashSet<String>,
}

impl Items {
    /// `target`'s finds in `region`, whose top-left is `origin` on the
    /// desktop.
    fn match_in(
        &self,
        kit: &RunKit,
        target: &Target,
        region: &ImageBuf,
        origin: (i32, i32),
    ) -> Matched {
        let mut lines = Vec::new();
        let finds = self.match_variants(kit, target, region, origin, &mut lines);
        Matched { finds, lines }
    }

    fn match_variants(
        &self,
        kit: &RunKit,
        target: &Target,
        region: &ImageBuf,
        origin: (i32, i32),
        lines: &mut Vec<Line>,
    ) -> Result<Vec<Find>, Miss> {
        let mut finds = Vec::new();
        for (variant, path) in &target.variants {
            if kit.services.stop.is_stopped() {
                return Err(Miss::Stopped);
            }
            let input = SearchInput {
                region,
                template: path,
                mask: target.mask.as_ref(),
                blur: self.blur,
                flip: self.flip,
                method: self.method,
                scale: self.scale,
                threshold: self.threshold,
                close_distance: kit.options.close_match_distance,
            };
            let out = match kit.services.templates.search(&input) {
                Err(e @ SearchError::MaskLeavesNothing { .. }) => {
                    lines.push(Line::Once(format!("{}: {e}", target.label)));
                    continue;
                }
                answer => answer?,
            };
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
            let best = out.best.map_or("none".into(), |b| format!("{b:.3}"));
            lines.push(Line::Each(format!(
                "{} {variant}: {found} found, best {best} vs {:.3}",
                target.label, self.threshold
            )));
            if found > 0 && kit.options.variant_exit_early {
                break;
            }
        }
        Ok(finds)
    }

    /// Log what matching came to, and take its finds.
    fn take(
        &self,
        runner: &Runner<'_>,
        matched: Matched,
        said: &mut HashSet<String>,
    ) -> Result<Vec<Find>, Miss> {
        for line in matched.lines {
            match line {
                Line::Once(text) if !said.insert(text.clone()) => {}
                Line::Each(text) | Line::Once(text) => runner.log(self.action, text),
            }
        }
        matched.finds
    }

    /// What `capture` holds; `said` are the [`Line::Once`] lines logged.
    fn look(
        &self,
        runner: &Runner<'_>,
        capture: &Capture,
        vars: &VariableStore,
        said: &mut HashSet<String>,
    ) -> Result<Looked, Miss> {
        let kit = runner.kit;
        let origin = (capture.rect.x, capture.rect.y);
        let mut finds = Vec::new();
        let target = Coords::target(&self.area, vars, "search area")?;
        let Some(selection) = target.cells else {
            if self.targets.len() > 1 {
                kit.services
                    .templates
                    .prepare(&capture.image, self.blur, self.scale);
            }
            let matched = at_once(&self.targets, |target| {
                self.match_in(kit, target, &capture.image, origin)
            });
            for matched in matched {
                finds.extend(self.take(runner, matched, said)?);
            }
            return Ok(finds.into());
        };
        let grid = runner.coords.grid(&target.area, vars)?;
        let mut occupied: HashSet<(i32, i32)> = HashSet::new();
        // Each block is cut out once for every item: the search keeps what it
        // prepares for the same pixels.
        let mut cut: HashMap<DesktopRect, Option<ImageBuf>> = HashMap::new();
        for target in &self.targets {
            let size = target.item.as_ref().map_or((1, 1), |i| {
                (
                    i32::try_from(i.rows.get()).unwrap_or(1),
                    i32::try_from(i.cols.get()).unwrap_or(1),
                )
            });
            let mut free =
                grid_item_placements(grid.edges, (grid.rows, grid.cols), &selection, size);
            free.retain(|placement| !placement.overlaps_occupied(&occupied));
            let blocks: Vec<_> = free
                .into_iter()
                .filter_map(|placement| {
                    let r = rect(placement.rect);
                    let local = DesktopRect::new(r.x - origin.0, r.y - origin.1, r.w, r.h);
                    let region = cut
                        .entry(local)
                        .or_insert_with(|| capture.image.crop(local))
                        .clone()?;
                    let at = (origin.0 + local.x.max(0), origin.1 + local.y.max(0));
                    Some((placement, region, at))
                })
                .collect();
            let matched = at_once(&blocks, |(_, region, at)| {
                self.match_in(kit, target, region, *at)
            });
            for ((placement, ..), matched) in blocks.into_iter().zip(matched) {
                // A block of the same item found before it may have claimed
                // its cells.
                if placement.overlaps_occupied(&occupied) {
                    continue;
                }
                let found = self.take(runner, matched, said)?;
                if !found.is_empty() {
                    placement.claim_into(&mut occupied);
                }
                finds.extend(found);
            }
        }
        Ok(finds.into())
    }
}

impl Searcher for Items {
    fn search(
        &mut self,
        runner: &Runner<'_>,
        capture: &Capture,
        // Its blocks of cells leave the holes out by themselves.
        _cells: Option<&Cells>,
        vars: &VariableStore,
    ) -> Result<Looked, Miss> {
        let mut said = std::mem::take(&mut self.said);
        let looked = self.look(runner, capture, vars, &mut said);
        self.said = said;
        looked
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
                        item: sqyre_domain::EntityRef {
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
                .and_then(|i| programs.get(program)?.mask_of(i))
                .cloned();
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
            said: HashSet::new(),
        };
        self.detect(action, &search.detection, frame, &mut items)
    }
}
