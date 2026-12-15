//! Item list ordering for Image Search (display + search).

use crate::{Item, ItemRef, ItemSortBy, ItemSortThen, ItemTarget, NameKey, TagFilter, TagName};
use std::cmp::Ordering;

/// What an Image Search target is ordered by: its item's name, how many
/// cells the item covers, and its tags.
#[derive(Debug, Clone)]
pub struct ItemSortInfo {
    target: ItemRef,
    name: NameKey,
    footprint: u32,
    tags: Vec<TagName>,
}

impl ItemSortInfo {
    /// `target`, sized and tagged as `item` says. A target whose item is
    /// not found (or a `{variable}`) covers one cell and has no tags.
    pub fn new(target: ItemRef, item: Option<&Item>) -> Self {
        let name = match &target {
            ItemRef::Item(t) => t.item.name.key().clone(),
            other => NameKey::of(&other.to_wire()),
        };
        let (footprint, tags) = item.map_or((1, Vec::new()), |item| {
            (
                item.rows.get().saturating_mul(item.cols.get()),
                item.tags.clone(),
            )
        });
        Self {
            target,
            name,
            footprint,
            tags,
        }
    }

    /// The target this info orders.
    pub fn target(&self) -> &ItemRef {
        &self.target
    }
}

/// Earliest index in `tag_priority` that appears on the item (by tag key),
/// or [`usize::MAX`].
fn tag_rank(tags: &[TagName], tag_priority: &[TagName]) -> usize {
    let mut best = usize::MAX;
    for tag in tags {
        if let Some(i) = tag_priority.iter().position(|p| p == tag) {
            best = best.min(i);
        }
    }
    best
}

fn cmp_name(a: &ItemSortInfo, b: &ItemSortInfo, desc: bool) -> Ordering {
    let ord = a.name.cmp(&b.name);
    if desc {
        ord.reverse()
    } else {
        ord
    }
}

fn cmp_footprint(a: &ItemSortInfo, b: &ItemSortInfo, large_first: bool) -> Ordering {
    if large_first {
        b.footprint.cmp(&a.footprint)
    } else {
        a.footprint.cmp(&b.footprint)
    }
}

/// The Then order, ties left in list order.
fn cmp_then(
    a: &ItemSortInfo,
    b: &ItemSortInfo,
    then: ItemSortThen,
    ia: usize,
    ib: usize,
) -> Ordering {
    match then {
        ItemSortThen::NameAsc => cmp_name(a, b, false),
        ItemSortThen::NameDesc => cmp_name(a, b, true),
        ItemSortThen::FootprintLarge => {
            cmp_footprint(a, b, true).then_with(|| cmp_name(a, b, false))
        }
        ItemSortThen::FootprintSmall => {
            cmp_footprint(a, b, false).then_with(|| cmp_name(a, b, false))
        }
        ItemSortThen::ListOrder => Ordering::Equal,
    }
    .then_with(|| ia.cmp(&ib))
}

/// An item of the catalog, with its tags, as tag filters see it.
#[derive(Debug, Clone)]
pub struct CatalogItemRef {
    pub target: ItemTarget,
    pub tags: Vec<TagName>,
}

/// True when the item's tags satisfy every include and none of the excludes,
/// tags compared by key ("Rare" matches "rare").
///
/// Requires at least one include filter; exclude-only lists never match.
/// Blank filters are ignored.
pub fn item_matches_tag_filters(item_tags: &[TagName], filters: &[TagFilter]) -> bool {
    let mut includes = filters
        .iter()
        .filter(|f| f.is_include() && !f.is_blank())
        .peekable();
    if includes.peek().is_none() {
        return false;
    }
    let has = |want: &TagName| item_tags.contains(want);
    let excluded = filters
        .iter()
        .filter(|f| !f.is_include() && !f.is_blank())
        .any(|f| has(f.tag()));
    !excluded && includes.all(|f| has(f.tag()))
}

/// Union explicit Image Search targets with catalog items matching `target_tags`.
///
/// Tag filters compare tags by key with `+` / `-` polarity:
/// an item must have **every** include tag and **none** of the exclude tags.
/// Explicit targets keep their stored order first; matching catalog items are
/// appended in enumeration order. A target already listed (names compared
/// by key) is not listed again.
pub fn expand_image_search_targets(
    explicit: &[ItemRef],
    target_tags: &[TagFilter],
    catalog: &[CatalogItemRef],
) -> Vec<ItemRef> {
    let mut out: Vec<ItemRef> = Vec::new();
    let mut add = |target: ItemRef| {
        if !out.contains(&target) {
            out.push(target);
        }
    };
    for target in explicit {
        add(target.clone());
    }
    if target_tags.iter().any(|f| f.is_include() && !f.is_blank()) {
        for item in catalog {
            if item_matches_tag_filters(&item.tags, target_tags) {
                add(ItemRef::Item(item.target.clone()));
            }
        }
    }
    out
}

/// Return targets ordered for search and UI display.
///
/// `items` must be in the stored `targets` list order: ties keep it.
pub fn ordered_item_targets(
    items: &[ItemSortInfo],
    sort_by: ItemSortBy,
    sort_then: ItemSortThen,
    tag_priority: &[TagName],
) -> Vec<ItemRef> {
    let mut indexed: Vec<(usize, &ItemSortInfo)> = items.iter().enumerate().collect();
    match sort_by {
        ItemSortBy::Manual => {}
        ItemSortBy::Name => {
            let name_desc = matches!(sort_then, ItemSortThen::NameDesc);
            indexed.sort_by(|(ia, a), (ib, b)| {
                cmp_name(a, b, name_desc).then_with(|| match sort_then {
                    // The Then repeats the name: only list order is left.
                    ItemSortThen::NameAsc | ItemSortThen::NameDesc => ia.cmp(ib),
                    other => cmp_then(a, b, other, *ia, *ib),
                })
            });
        }
        ItemSortBy::Footprint => {
            let large_first = !matches!(sort_then, ItemSortThen::FootprintSmall);
            indexed.sort_by(|(ia, a), (ib, b)| {
                cmp_footprint(a, b, large_first).then_with(|| match sort_then {
                    ItemSortThen::FootprintLarge | ItemSortThen::FootprintSmall => {
                        cmp_name(a, b, false).then_with(|| ia.cmp(ib))
                    }
                    other => cmp_then(a, b, other, *ia, *ib),
                })
            });
        }
        ItemSortBy::Tags => {
            indexed.sort_by(|(ia, a), (ib, b)| {
                tag_rank(&a.tags, tag_priority)
                    .cmp(&tag_rank(&b.tags, tag_priority))
                    .then_with(|| cmp_then(a, b, sort_then, *ia, *ib))
            });
        }
    }
    indexed
        .into_iter()
        .map(|(_, item)| item.target.clone())
        .collect()
}

/// Simple single-key order for Data Editor / catalog item grids.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogItemSort {
    #[default]
    NameAsc,
    NameDesc,
    FootprintLarge,
    FootprintSmall,
    /// Tag priority list, then name A→Z within each rank (see `tag_priority`).
    Tags,
}

impl CatalogItemSort {
    pub const ALL: &'static [Self] = &[
        Self::NameAsc,
        Self::NameDesc,
        Self::FootprintLarge,
        Self::FootprintSmall,
        Self::Tags,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "Name A→Z",
            Self::NameDesc => "Name Z→A",
            Self::FootprintLarge => "Larger footprint",
            Self::FootprintSmall => "Smaller footprint",
            Self::Tags => "Tags",
        }
    }
}

/// Order catalog items for Data Editor / picker grids.
///
/// `tag_priority` is used when `sort` is [`CatalogItemSort::Tags`]; ignored otherwise.
pub fn ordered_catalog_items(
    items: &[ItemSortInfo],
    sort: CatalogItemSort,
    tag_priority: &[TagName],
) -> Vec<ItemRef> {
    match sort {
        CatalogItemSort::NameAsc => {
            ordered_item_targets(items, ItemSortBy::Name, ItemSortThen::NameAsc, &[])
        }
        CatalogItemSort::NameDesc => {
            ordered_item_targets(items, ItemSortBy::Name, ItemSortThen::NameDesc, &[])
        }
        CatalogItemSort::FootprintLarge => ordered_item_targets(
            items,
            ItemSortBy::Footprint,
            ItemSortThen::FootprintLarge,
            &[],
        ),
        CatalogItemSort::FootprintSmall => ordered_item_targets(
            items,
            ItemSortBy::Footprint,
            ItemSortThen::FootprintSmall,
            &[],
        ),
        CatalogItemSort::Tags => {
            ordered_item_targets(items, ItemSortBy::Tags, ItemSortThen::NameAsc, tag_priority)
        }
    }
}

/// Move `from` → `to` in display order, write back to `targets`, and force Manual.
///
/// Returns `true` when `targets` / `sort_by` changed.
pub fn apply_display_reorder(
    targets: &mut Vec<ItemRef>,
    sort_by: &mut ItemSortBy,
    sort_then: ItemSortThen,
    tag_priority: &[TagName],
    infos: &[ItemSortInfo],
    from: usize,
    to: usize,
) -> bool {
    if from == to || infos.len() != targets.len() {
        return false;
    }
    let mut order = ordered_item_targets(infos, *sort_by, sort_then, tag_priority);
    if from >= order.len() || to >= order.len() {
        return false;
    }
    if from < to {
        order[from..=to].rotate_left(1);
    } else {
        order[to..=from].rotate_right(1);
    }
    let changed = *targets != order || *sort_by != ItemSortBy::Manual;
    *targets = order;
    *sort_by = ItemSortBy::Manual;
    changed
}

/// Display-name order by [`NameKey`], the original string breaking ties so
/// the order is stable.
pub fn cmp_display_name(a: &str, b: &str) -> std::cmp::Ordering {
    NameKey::of(a).cmp(&NameKey::of(b)).then_with(|| a.cmp(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::GridSize;
    use std::num::NonZeroU32;

    fn r(text: &str) -> ItemRef {
        ItemRef::parse(text)
    }

    fn refs(texts: &[&str]) -> Vec<ItemRef> {
        texts.iter().map(|t| r(t)).collect()
    }

    fn grid(n: u32) -> GridSize {
        GridSize::new(NonZeroU32::new(n).unwrap())
    }

    fn info(target: &str, rows: u32, cols: u32, tags: &[&str]) -> ItemSortInfo {
        let item = Item {
            rows: grid(rows),
            cols: grid(cols),
            tags: tags.iter().map(|t| TagName::new(*t)).collect(),
            ..Item::default()
        };
        ItemSortInfo::new(r(target), Some(&item))
    }

    #[test]
    fn name_then_asc() {
        let items = vec![
            info("P~bravo", 1, 1, &[]),
            info("P~Alpha", 1, 1, &[]),
            info("P~charlie", 1, 1, &[]),
        ];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Name, ItemSortThen::NameAsc, &[]),
            refs(&["P~Alpha", "P~bravo", "P~charlie"])
        );
    }

    #[test]
    fn a_name_in_two_programs_keeps_list_order() {
        let items = vec![info("B~Potion", 1, 1, &[]), info("A~potion", 1, 1, &[])];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Name, ItemSortThen::NameAsc, &[]),
            refs(&["B~Potion", "A~potion"])
        );
    }

    #[test]
    fn tags_then_name_asc() {
        let items = vec![
            info("P~c", 1, 1, &["other"]),
            info("P~z", 1, 1, &["heal"]),
            info("P~a", 1, 1, &["heal"]),
            info("P~b", 1, 1, &["rare"]),
        ];
        let priority = vec!["rare".into(), "heal".into()];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Tags, ItemSortThen::NameAsc, &priority),
            refs(&["P~b", "P~a", "P~z", "P~c"])
        );
    }

    #[test]
    fn matches_tag_filters_ignores_blank_entries() {
        let tags = vec![TagName::new("rare")];
        // Blank filters are skipped; an include must remain to match.
        assert!(!item_matches_tag_filters(&tags, &[" ".into()]));
        assert!(!item_matches_tag_filters(&tags, &["-rare".into()]));
        assert!(item_matches_tag_filters(
            &tags,
            &[" ".into(), "+rare".into(), "-trash".into()]
        ));
    }

    #[test]
    fn name_desc_and_list_order_thens() {
        let items = vec![
            info("P~bravo", 1, 1, &[]),
            info("P~alpha", 1, 1, &[]),
            info("P~charlie", 1, 1, &[]),
        ];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Name, ItemSortThen::NameDesc, &[]),
            refs(&["P~charlie", "P~bravo", "P~alpha"])
        );
        // ListOrder keeps stored order.
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Tags, ItemSortThen::ListOrder, &[]),
            refs(&["P~bravo", "P~alpha", "P~charlie"])
        );
        // Equal footprints fall through to the Then comparator.
        let tied = vec![info("P~b", 1, 1, &[]), info("P~a", 1, 1, &[])];
        assert_eq!(
            ordered_item_targets(
                &tied,
                ItemSortBy::Footprint,
                ItemSortThen::FootprintSmall,
                &[]
            ),
            refs(&["P~a", "P~b"])
        );
    }

    #[test]
    fn footprint_then_name() {
        let items = vec![
            info("P~small", 1, 1, &[]),
            info("P~big", 2, 2, &[]),
            info("P~mid", 1, 2, &[]),
        ];
        assert_eq!(
            ordered_item_targets(
                &items,
                ItemSortBy::Footprint,
                ItemSortThen::FootprintLarge,
                &[]
            ),
            refs(&["P~big", "P~mid", "P~small"])
        );
    }

    #[test]
    fn an_item_not_found_covers_one_cell() {
        let items = vec![
            ItemSortInfo::new(r("P~gone"), None),
            info("P~big", 2, 1, &[]),
        ];
        assert_eq!(
            ordered_item_targets(
                &items,
                ItemSortBy::Footprint,
                ItemSortThen::FootprintLarge,
                &[]
            ),
            refs(&["P~big", "P~gone"])
        );
    }

    #[test]
    fn catalog_tags_priority_then_name() {
        let items = vec![
            info("P~b", 1, 1, &["zeta"]),
            info("P~a", 1, 1, &["alpha"]),
            info("P~c", 1, 1, &["alpha"]),
        ];
        let priority = vec!["alpha".into()];
        assert_eq!(
            ordered_catalog_items(&items, CatalogItemSort::Tags, &priority),
            refs(&["P~a", "P~c", "P~b"])
        );
    }

    #[test]
    fn drag_switches_to_manual() {
        let infos = vec![info("P~bravo", 1, 1, &[]), info("P~alpha", 1, 1, &[])];
        let mut targets = refs(&["P~bravo", "P~alpha"]);
        let mut sort_by = ItemSortBy::Name;
        assert!(apply_display_reorder(
            &mut targets,
            &mut sort_by,
            ItemSortThen::NameAsc,
            &[],
            &infos,
            0,
            1
        ));
        assert_eq!(sort_by, ItemSortBy::Manual);
        assert_eq!(targets, refs(&["P~bravo", "P~alpha"]));
    }

    fn catalog(target: &str, tags: &[&str]) -> CatalogItemRef {
        let ItemRef::Item(target) = r(target) else {
            panic!("{target} names an item");
        };
        CatalogItemRef {
            target,
            tags: tags.iter().map(|t| TagName::new(*t)).collect(),
        }
    }

    #[test]
    fn expand_tags_exact_across_programs() {
        let catalog = vec![
            catalog("Game~Sword", &["weapon", "melee"]),
            catalog("Game~Potion", &["heal"]),
            catalog("Other~Axe", &["weapon"]),
            catalog("Game~Shield", &["armor"]),
        ];
        assert_eq!(
            expand_image_search_targets(&[], &["+weapon".into()], &catalog),
            refs(&["Game~Sword", "Other~Axe"])
        );
    }

    #[test]
    fn expand_tags_include_and_exclude() {
        let catalog = vec![
            catalog("P~a", &["construction material", "holy"]),
            catalog("P~b", &["construction material"]),
            catalog("P~c", &["construction material", "legendary"]),
            catalog("P~d", &["other"]),
        ];
        assert_eq!(
            expand_image_search_targets(
                &[],
                &[
                    "+construction material".into(),
                    "-holy".into(),
                    "-legendary".into()
                ],
                &catalog
            ),
            refs(&["P~b"])
        );
    }

    #[test]
    fn an_explicit_target_survives_an_excluding_tag_filter() {
        let catalog = vec![
            catalog("Game~Amulet", &["holy"]),
            catalog("Game~Gem", &["rare"]),
        ];
        // The picked Amulet is excluded by -holy and does not match
        // +rare, yet a picked item is never dropped by a filter.
        assert_eq!(
            expand_image_search_targets(
                &refs(&["Game~Amulet"]),
                &["+rare".into(), "-holy".into()],
                &catalog
            ),
            refs(&["Game~Amulet", "Game~Gem"])
        );
    }

    #[test]
    fn expand_tags_requires_all_includes() {
        let catalog = vec![
            catalog("P~a", &["weapon", "melee"]),
            catalog("P~b", &["weapon"]),
        ];
        assert_eq!(
            expand_image_search_targets(&[], &["+weapon".into(), "+melee".into()], &catalog),
            refs(&["P~a"])
        );
    }

    #[test]
    fn expand_tags_union_dedupes_explicit() {
        let catalog = vec![
            catalog("P~a", &["rare", "heal"]),
            catalog("P~b", &["heal"]),
            catalog("P~c", &["other"]),
        ];
        // "p~B" names the same item as the catalog's "P~b".
        let explicit = refs(&["p~B", "P~extra"]);
        // Single include: only items with heal (AND semantics for multiple includes).
        assert_eq!(
            expand_image_search_targets(&explicit, &["+heal".into()], &catalog),
            refs(&["p~B", "P~extra", "P~a"])
        );
    }

    #[test]
    fn expand_tags_ignores_hierarchical_prefix() {
        let catalog = vec![catalog("P~a", &["combat/pve"]), catalog("P~b", &["combat"])];
        assert_eq!(
            expand_image_search_targets(&[], &["+combat".into()], &catalog),
            refs(&["P~b"])
        );
    }

    #[test]
    fn expand_exclude_only_does_not_match_catalog() {
        let catalog = vec![catalog("P~a", &["holy"]), catalog("P~b", &["other"])];
        assert!(expand_image_search_targets(&[], &["-holy".into()], &catalog).is_empty());
    }

    #[test]
    fn tag_filters_match_tags_by_key() {
        let catalog = vec![
            catalog("P~a", &["Rare", "holy"]),
            catalog("P~b", &["RARE"]),
            catalog("P~c", &["common"]),
        ];
        assert_eq!(
            expand_image_search_targets(&[], &["rare".into(), "-HOLY".into()], &catalog),
            refs(&["P~b"])
        );
    }

    #[test]
    fn expand_then_sort_by_name() {
        let catalog = vec![catalog("P~z", &["t"]), catalog("P~a", &["t"])];
        let expanded = expand_image_search_targets(&refs(&["P~m"]), &["+t".into()], &catalog);
        let infos: Vec<_> = expanded
            .into_iter()
            .map(|t| ItemSortInfo::new(t, None))
            .collect();
        assert_eq!(
            ordered_item_targets(&infos, ItemSortBy::Name, ItemSortThen::NameAsc, &[]),
            refs(&["P~a", "P~m", "P~z"])
        );
    }
}
