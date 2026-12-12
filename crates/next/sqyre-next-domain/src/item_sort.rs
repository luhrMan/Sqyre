//! Item list ordering for Image Search (display + search).

use crate::{ItemSortBy, ItemSortThen, NameKey, TagFilter, TagName, PROGRAM_DELIMITER};
use std::cmp::Ordering;

/// Catalog-facing fields used to order Image Search targets.
#[derive(Debug, Clone)]
pub struct ItemSortInfo {
    pub target: String,
    pub name: String,
    pub footprint: i32,
    pub tags: Vec<TagName>,
}

impl ItemSortInfo {
    /// Build sort info from a target ref and optional catalog fields.
    ///
    /// Missing meta uses the item key as the name and a 1×1 footprint.
    pub fn from_parts(
        target: impl Into<String>,
        name: impl Into<String>,
        rows: i32,
        cols: i32,
        tags: Vec<TagName>,
    ) -> Self {
        let target = target.into();
        let name = {
            let n = name.into();
            if n.is_empty() {
                item_key_from_target(&target).to_string()
            } else {
                n
            }
        };
        let footprint = rows.max(1).saturating_mul(cols.max(1));
        Self {
            target,
            name,
            footprint,
            tags,
        }
    }
}

fn item_key_from_target(target: &str) -> &str {
    target
        .split_once(PROGRAM_DELIMITER)
        .map(|(_, rest)| {
            rest.split_once(PROGRAM_DELIMITER)
                .map(|(base, _)| base)
                .unwrap_or(rest)
        })
        .unwrap_or(target)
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
    let ord = NameKey::of(&a.name).cmp(&NameKey::of(&b.name));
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

fn cmp_then(
    a: &ItemSortInfo,
    b: &ItemSortInfo,
    then: ItemSortThen,
    ia: usize,
    ib: usize,
) -> Ordering {
    match then {
        ItemSortThen::NameAsc => cmp_name(a, b, false).then_with(|| ia.cmp(&ib)),
        ItemSortThen::NameDesc => cmp_name(a, b, true).then_with(|| ia.cmp(&ib)),
        ItemSortThen::FootprintLarge => cmp_footprint(a, b, true)
            .then_with(|| cmp_name(a, b, false))
            .then_with(|| ia.cmp(&ib)),
        ItemSortThen::FootprintSmall => cmp_footprint(a, b, false)
            .then_with(|| cmp_name(a, b, false))
            .then_with(|| ia.cmp(&ib)),
        ItemSortThen::ListOrder => ia.cmp(&ib),
    }
}

/// Catalog entry used when expanding Image Search tag targets.
#[derive(Debug, Clone)]
pub struct CatalogItemRef {
    /// `program~item` target string.
    pub target: String,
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
/// appended in enumeration order (deduped).
pub fn expand_image_search_targets(
    explicit: &[String],
    target_tags: &[TagFilter],
    catalog: &[CatalogItemRef],
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::<String>::new();

    for target in explicit {
        let t = target.trim();
        if t.is_empty() {
            continue;
        }
        if seen.insert(t.to_string()) {
            out.push(t.to_string());
        }
    }

    let has_include = target_tags.iter().any(|f| f.is_include() && !f.is_blank());
    if !has_include {
        return out;
    }

    for item in catalog {
        if !item_matches_tag_filters(&item.tags, target_tags) {
            continue;
        }
        let t = item.target.trim();
        if t.is_empty() {
            continue;
        }
        if seen.insert(t.to_string()) {
            out.push(t.to_string());
        }
    }
    out
}

/// Return targets ordered for search and UI display.
///
/// `items` must be in the stored `targets` list order (Manual / list-order ties).
pub fn ordered_item_targets(
    items: &[ItemSortInfo],
    sort_by: ItemSortBy,
    sort_then: ItemSortThen,
    tag_priority: &[TagName],
) -> Vec<String> {
    let mut indexed: Vec<(usize, &ItemSortInfo)> = items.iter().enumerate().collect();
    match sort_by {
        ItemSortBy::Manual => {}
        ItemSortBy::Name => {
            let name_desc = matches!(sort_then, ItemSortThen::NameDesc);
            indexed.sort_by(|(ia, a), (ib, b)| {
                let primary = cmp_name(a, b, name_desc);
                if primary != Ordering::Equal {
                    return primary.then_with(|| a.target.cmp(&b.target));
                }
                // Same name (or Then was Name*): apply Then only when it adds another key.
                match sort_then {
                    ItemSortThen::NameAsc | ItemSortThen::NameDesc => {
                        a.target.cmp(&b.target).then_with(|| ia.cmp(ib))
                    }
                    other => cmp_then(a, b, other, *ia, *ib).then_with(|| a.target.cmp(&b.target)),
                }
            });
        }
        ItemSortBy::Footprint => {
            let large_first = !matches!(sort_then, ItemSortThen::FootprintSmall);
            indexed.sort_by(|(ia, a), (ib, b)| {
                let primary = cmp_footprint(a, b, large_first);
                if primary != Ordering::Equal {
                    return primary;
                }
                match sort_then {
                    ItemSortThen::FootprintLarge | ItemSortThen::FootprintSmall => {
                        cmp_name(a, b, false)
                            .then_with(|| a.target.cmp(&b.target))
                            .then_with(|| ia.cmp(ib))
                    }
                    other => cmp_then(a, b, other, *ia, *ib).then_with(|| a.target.cmp(&b.target)),
                }
            });
        }
        ItemSortBy::Tags => {
            indexed.sort_by(|(ia, a), (ib, b)| {
                let primary = tag_rank(&a.tags, tag_priority).cmp(&tag_rank(&b.tags, tag_priority));
                if primary != Ordering::Equal {
                    return primary;
                }
                cmp_then(a, b, sort_then, *ia, *ib).then_with(|| a.target.cmp(&b.target))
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
) -> Vec<String> {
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
    targets: &mut Vec<String>,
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

    fn info(target: &str, name: &str, rows: i32, cols: i32, tags: &[&str]) -> ItemSortInfo {
        ItemSortInfo::from_parts(
            target,
            name,
            rows,
            cols,
            tags.iter().map(|t| TagName::new(*t)).collect(),
        )
    }

    #[test]
    fn name_then_asc() {
        let items = vec![
            info("P~b", "bravo", 1, 1, &[]),
            info("P~a", "Alpha", 1, 1, &[]),
            info("P~c", "charlie", 1, 1, &[]),
        ];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Name, ItemSortThen::NameAsc, &[]),
            vec!["P~a", "P~b", "P~c"]
        );
    }

    #[test]
    fn tags_then_name_asc() {
        let items = vec![
            info("P~c", "c", 1, 1, &["other"]),
            info("P~z", "z", 1, 1, &["heal"]),
            info("P~a", "a", 1, 1, &["heal"]),
            info("P~b", "b", 1, 1, &["rare"]),
        ];
        let priority = vec!["rare".into(), "heal".into()];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Tags, ItemSortThen::NameAsc, &priority),
            vec!["P~b", "P~a", "P~z", "P~c"]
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
            info("P~b", "bravo", 1, 1, &[]),
            info("P~a", "alpha", 1, 1, &[]),
            info("P~c", "charlie", 1, 1, &[]),
        ];
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Name, ItemSortThen::NameDesc, &[]),
            vec!["P~c", "P~b", "P~a"]
        );
        // ListOrder keeps stored order.
        assert_eq!(
            ordered_item_targets(&items, ItemSortBy::Tags, ItemSortThen::ListOrder, &[]),
            vec!["P~b", "P~a", "P~c"]
        );
        // Equal footprints fall through to the Then comparator.
        let tied = vec![info("P~b", "b", 1, 1, &[]), info("P~a", "a", 1, 1, &[])];
        assert_eq!(
            ordered_item_targets(
                &tied,
                ItemSortBy::Footprint,
                ItemSortThen::FootprintSmall,
                &[]
            ),
            vec!["P~a", "P~b"]
        );
    }

    #[test]
    fn footprint_then_name() {
        let items = vec![
            info("P~small", "a", 1, 1, &[]),
            info("P~big", "z", 2, 2, &[]),
            info("P~mid", "m", 1, 2, &[]),
        ];
        assert_eq!(
            ordered_item_targets(
                &items,
                ItemSortBy::Footprint,
                ItemSortThen::FootprintLarge,
                &[]
            ),
            vec!["P~big", "P~mid", "P~small"]
        );
    }

    #[test]
    fn catalog_tags_priority_then_name() {
        let items = vec![
            info("P~b", "b", 1, 1, &["zeta"]),
            info("P~a", "a", 1, 1, &["alpha"]),
            info("P~c", "c", 1, 1, &["alpha"]),
        ];
        let priority = vec!["alpha".into()];
        assert_eq!(
            ordered_catalog_items(&items, CatalogItemSort::Tags, &priority),
            vec!["P~a", "P~c", "P~b"]
        );
    }

    #[test]
    fn drag_switches_to_manual() {
        let infos = vec![
            info("P~b", "bravo", 1, 1, &[]),
            info("P~a", "alpha", 1, 1, &[]),
        ];
        let mut targets = vec!["P~b".into(), "P~a".into()];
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
        assert_eq!(targets, vec!["P~b", "P~a"]);
    }

    fn catalog(target: &str, tags: &[&str]) -> CatalogItemRef {
        CatalogItemRef {
            target: target.into(),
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
            vec!["Game~Sword", "Other~Axe"]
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
            vec!["P~b"]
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
            vec!["P~a"]
        );
    }

    #[test]
    fn expand_tags_union_dedupes_explicit() {
        let catalog = vec![
            catalog("P~a", &["rare", "heal"]),
            catalog("P~b", &["heal"]),
            catalog("P~c", &["other"]),
        ];
        let explicit = vec!["P~b".into(), "P~extra".into()];
        // Single include: only items with heal (AND semantics for multiple includes).
        assert_eq!(
            expand_image_search_targets(&explicit, &["+heal".into()], &catalog),
            vec!["P~b", "P~extra", "P~a"]
        );
    }

    #[test]
    fn expand_tags_ignores_hierarchical_prefix() {
        let catalog = vec![catalog("P~a", &["combat/pve"]), catalog("P~b", &["combat"])];
        assert_eq!(
            expand_image_search_targets(&[], &["+combat".into()], &catalog),
            vec!["P~b"]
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
            vec!["P~b"]
        );
    }

    #[test]
    fn expand_then_sort_by_name() {
        let catalog = vec![catalog("P~z", &["t"]), catalog("P~a", &["t"])];
        let expanded = expand_image_search_targets(&["P~m".into()], &["+t".into()], &catalog);
        let infos: Vec<_> = expanded
            .iter()
            .map(|t| {
                let name = t
                    .rsplit_once(PROGRAM_DELIMITER)
                    .map(|(_, n)| n)
                    .unwrap_or(t);
                info(t, name, 1, 1, &[])
            })
            .collect();
        assert_eq!(
            ordered_item_targets(&infos, ItemSortBy::Name, ItemSortThen::NameAsc, &[]),
            vec!["P~a", "P~m", "P~z"]
        );
    }
}
