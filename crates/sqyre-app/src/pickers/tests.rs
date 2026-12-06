use super::icon_grid::{adaptive_icon_cell, grid_column_count_for_width, item_tooltip_parts};
use super::items_grid::{sort_by_display_name, toggle_select_all_filtered};
use super::query::{query_matches_name_or_tags, query_matches_window};
use super::types::{EDIT_CELL, EDIT_CELL_MAX, EDIT_GAP, GRID_CELL, GRID_GAP};
use crate::window_types::WindowInfo;
use sqyre_persist::{CatalogView, ProgramCatalog, ProgramData, ProgramItem};
use std::collections::BTreeMap;

#[test]
fn sort_by_display_name_orders_case_insensitive() {
    let mut rows = vec![
        ("b".into(), "Zebra".into()),
        ("a".into(), "apple".into()),
        ("c".into(), "Banana".into()),
    ];
    sort_by_display_name(&mut rows);
    assert_eq!(
        rows.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>(),
        vec!["apple", "Banana", "Zebra"]
    );
}

#[test]
fn toggle_select_all_adds_then_clears_filtered() {
    let filtered = vec!["A~1".into(), "A~2".into()];
    let mut selected = vec!["B~9".into()];
    toggle_select_all_filtered(&mut selected, &filtered);
    assert!(selected.contains(&"A~1".into()));
    assert!(selected.contains(&"A~2".into()));
    assert!(selected.contains(&"B~9".into()));
    toggle_select_all_filtered(&mut selected, &filtered);
    assert_eq!(selected, vec!["B~9".to_string()]);
}

#[test]
fn empty_query_matches_anything() {
    assert!(query_matches_name_or_tags("", "Potion", &[]));
    assert!(query_matches_name_or_tags("", "x", &["healing".into()]));
}

#[test]
fn matches_name_substring() {
    assert!(query_matches_name_or_tags("pot", "HealthPotion", &[]));
    assert!(!query_matches_name_or_tags("sword", "HealthPotion", &[]));
}

#[test]
fn matches_name_fuzzy_subsequence() {
    assert!(query_matches_name_or_tags("hlt", "HealthPotion", &[]));
    assert!(query_matches_name_or_tags("HPT", "HealthPotion", &[]));
    assert!(!query_matches_name_or_tags("thl", "HealthPotion", &[])); // wrong order
}

#[test]
fn matches_tag_substring() {
    let tags = vec!["consumable".into(), "healing".into()];
    assert!(query_matches_name_or_tags("heal", "Minor Flask", &tags));
    assert!(query_matches_name_or_tags("CONSUM", "Minor Flask", &tags));
    assert!(!query_matches_name_or_tags("weapon", "Minor Flask", &tags));
}

#[test]
fn item_tooltip_parts_resolves_name_and_tags() {
    let mut cat = ProgramCatalog::default();
    cat.programs_mut().insert(
        "Game".into(),
        ProgramData {
            name: "Game".into(),
            items: BTreeMap::from([(
                "Flask".into(),
                ProgramItem {
                    name: "Health Flask".into(),
                    tags: vec!["healing".into(), "consumable".into()],
                    ..Default::default()
                },
            )]),
            ..Default::default()
        },
    );

    let (name, tags) = item_tooltip_parts(CatalogView::from(&cat), "Game~Flask");
    assert_eq!(name, "Health Flask");
    assert_eq!(tags, vec!["healing", "consumable"]);

    let (name, tags) = item_tooltip_parts(CatalogView::from(&cat), "Game~Flask~v2");
    assert_eq!(name, "Health Flask");
    assert_eq!(tags, vec!["healing", "consumable"]);

    let (name, tags) = item_tooltip_parts(CatalogView::from(&cat), "Missing~Item");
    assert_eq!(name, "Item");
    assert!(tags.is_empty());
}

#[test]
fn window_query_matches_title_name_or_path() {
    let w = WindowInfo {
        title: "Inbox — Mail".into(),
        process_name: "thunderbird".into(),
        process_path: "/usr/lib/thunderbird/thunderbird".into(),
        icon: None,
    };
    assert!(query_matches_window("", &w));
    assert!(query_matches_window("inbox", &w));
    assert!(query_matches_window("THUNDER", &w));
    assert!(query_matches_window("/usr/lib/thunder", &w));
    assert!(!query_matches_window("firefox", &w));
}

#[test]
fn adaptive_icon_cell_uses_max_for_one_item() {
    let cell = adaptive_icon_cell(1, 280.0, EDIT_CELL, EDIT_CELL_MAX, EDIT_GAP);
    assert!((cell - EDIT_CELL_MAX).abs() < f32::EPSILON);
}

#[test]
fn adaptive_icon_cell_shrinks_as_count_grows() {
    let avail = 280.0;
    let sizes: Vec<f32> = [1, 2, 3, 4, 6, 8]
        .into_iter()
        .map(|n| adaptive_icon_cell(n, avail, EDIT_CELL, EDIT_CELL_MAX, EDIT_GAP))
        .collect();
    for pair in sizes.windows(2) {
        assert!(pair[1] <= pair[0] + f32::EPSILON);
    }
    assert!((sizes[0] - EDIT_CELL_MAX).abs() < f32::EPSILON);
    assert!((sizes[sizes.len() - 1] - EDIT_CELL).abs() < f32::EPSILON);
}

#[test]
fn adaptive_icon_cell_fits_one_row_between_min_and_max() {
    // 4 cells: (280 - 3*6) / 4 = 65.5, inside [40, 112].
    let cell = adaptive_icon_cell(4, 280.0, EDIT_CELL, EDIT_CELL_MAX, EDIT_GAP);
    assert!((cell - 65.5).abs() < 0.01);
}

#[test]
fn grid_columns_require_eighty_percent_of_next_cell() {
    let cell = GRID_CELL;
    let gap = GRID_GAP;
    let stride = cell + gap;
    // Exactly 5 full columns.
    let five = 5.0 * cell + 4.0 * gap;
    assert_eq!(grid_column_count_for_width(five, cell, gap), 5);
    // Only ~15% of a 6th cell — stay at 5.
    assert_eq!(
        grid_column_count_for_width(five + gap + 0.15 * cell, cell, gap),
        5
    );
    // ≥80% of a 6th cell — allow the extra column.
    assert_eq!(
        grid_column_count_for_width(five + gap + 0.8 * cell, cell, gap),
        6
    );
    // Barely under 80% still refuses the 6th.
    assert_eq!(
        grid_column_count_for_width(five + gap + 0.79 * cell, cell, gap),
        5
    );
    // Sanity: one stride past five full columns is six full columns.
    assert_eq!(grid_column_count_for_width(five + stride, cell, gap), 6);
}

#[test]
fn pick_items_footer_shows_compact_tag_filters_only() {
    use crate::paint_ctx::CatalogPaint;
    use crate::preview_tooltip::PreviewTooltipCache;
    use eframe::egui;
    use sqyre_domain::{ItemSortBy, ItemSortThen};
    use sqyre_persist::CatalogView;

    let cat = crate::tree_chrome::inclusion_demo_catalog();
    let ctx = egui::Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.0);
    let mut picker = super::ActivePicker::Items {
        search: String::new(),
        staged: Vec::new(),
        staged_tags: Some(vec!["+consumable".into(), "-junk".into()]),
        inclusion_sort: Some(super::ItemsPickSort {
            sort_by: ItemSortBy::Name,
            sort_then: ItemSortThen::NameAsc,
            tag_priority: Vec::new(),
        }),
    };
    let mut icons = crate::icon_cache::IconCache::new();
    let mut previews = PreviewTooltipCache::without_capture();
    let mut last = None;
    for _ in 0..3 {
        let mut paint = CatalogPaint {
            catalog: CatalogView::from(&cat),
            icons: &mut icons,
            previews: &mut previews,
        };
        let out = ctx.run_ui(crate::tree_chrome::inclusion_test_input(), |ui| {
            let _ = super::show_active_picker(ui.ctx(), &mut picker, &mut paint, &[], false, None);
        });
        if let Some(prev) = last.replace(out) {
            prev.drop_without_applying_deltas();
        }
    }
    let out = last.expect("picker frame");
    assert_compact_tag_filter_footer(&out.shapes);
    out.drop_without_applying_deltas();
}

/// Tag filters sit in a tree-sized footer row. The resolved search-set "Items" grid is absent.
fn assert_compact_tag_filter_footer(shapes: &[eframe::egui::epaint::ClippedShape]) {
    let include = sqyre_ui::theme::tokens().run_start_tint;
    let exclude = sqyre_ui::theme::tokens().run_stop_tint;
    let mut include_h = 0.0_f32;
    let mut exclude_h = 0.0_f32;
    let mut texts = String::new();
    fn walk(
        shape: &eframe::egui::Shape,
        include: eframe::egui::Color32,
        exclude: eframe::egui::Color32,
        include_h: &mut f32,
        exclude_h: &mut f32,
        texts: &mut String,
    ) {
        match shape {
            eframe::egui::Shape::Rect(rect) => {
                if rect.fill == include {
                    *include_h = include_h.max(rect.rect.height());
                }
                if rect.fill == exclude {
                    *exclude_h = exclude_h.max(rect.rect.height());
                }
            }
            eframe::egui::Shape::Text(text) => {
                texts.push_str(text.galley.text());
                texts.push('\n');
            }
            eframe::egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    walk(shape, include, exclude, include_h, exclude_h, texts);
                }
            }
            _ => {}
        }
    }
    for clipped in shapes {
        walk(
            &clipped.shape,
            include,
            exclude,
            &mut include_h,
            &mut exclude_h,
            &mut texts,
        );
    }
    let row = crate::tree_chrome::image_search_tag_filter_strip_height() + 8.0;
    assert!(
        include_h > 0.0 && include_h <= row,
        "include filter row should be tree-sized, height {include_h}"
    );
    assert!(
        exclude_h > 0.0 && exclude_h <= row,
        "exclude filter row should be tree-sized, height {exclude_h}"
    );
    assert!(texts.contains("consumable"), "{texts}");
    assert!(texts.contains("junk"), "{texts}");
    assert!(
        !texts.lines().any(|line| line == "Items"),
        "picker must not repeat the searched-items list:\n{texts}"
    );
}
