//! The pages at several window widths, measured (`layout.md`).

use sqyre_domain::{kind, Atlas, AtlasMember, AtlasTarget, EntityName, Mask, ProgramMeta};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::{Harness, TestKey};
use sqyre_ui::{App, Intent, Path};

use crate::test_support::*;
use crate::view::data::DataTab;
use crate::view::macros::MacroCenterKind;
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

/// Windows whose right panel goes from narrow to wide.
const WIDTHS: [f32; 5] = [500.0, 760.0, 960.0, 1200.0, 1900.0];

/// An app with something of every kind, long names among them.
fn full_app() -> (SqyreApp, tempfile::TempDir) {
    let (mut app, dir, farm, _) = app_with_macro();
    for name in ["count", "a variable with a long name"] {
        commit_variable(&mut app, farm, name);
    }
    let (game, ..) = commit_atlas_game(&mut app);
    for name in ["Bag", "Everburning Lantern of the Deep", "Rope"] {
        let item = commit_item(&mut app, game, name);
        for variant in ["Original", "Gold", "Silver", "Worn", "Ruby"] {
            commit_variant(&mut app, item, variant, &ONE_PIXEL_PNG);
        }
    }
    commit_mask(&mut app, game, "Round", Mask::default());
    let program = app.core.library.handle.library();
    let program = program.target(game).expect("Game");
    let member = |target| AtlasMember {
        target,
        enabled: true,
    };
    let long = "The point beside the upper bank window";
    let atlas = Op::create::<Atlas>(
        InProgram {
            program,
            at: (),
            name: EntityName::<kind::Atlas>::new("Big"),
        },
        Atlas {
            members: vec![
                member(AtlasTarget::Point(EntityName::new("Close"))),
                member(AtlasTarget::Point(EntityName::new(long))),
                member(AtlasTarget::SearchArea(EntityName::new("Tiny"))),
            ],
        },
    );
    assert!(app.core.commit(vec![atlas], &Path::root()));
    let library = app.core.library.handle.library();
    let program = library.target(game).expect("Game");
    let mut meta = library.draft::<ProgramMeta>(program).expect("Game's draft");
    meta.value.process_path = "/games/farm".into();
    meta.value.window_title = "The farm beside the river, a game of quiet days".into();
    assert!(app.core.commit(vec![Op::update(meta)], &Path::root()));
    app.refresh_derived();
    select_program(&mut app, game);
    (app, dir)
}

/// What is wrong with the page `harness` shows, as the scene `name`.
fn scene(harness: &mut Harness<SqyreApp>, name: &str, width: f32) -> Vec<String> {
    harness.run_steps(4);
    harness.open_all_advanced();
    harness.audit_shot(&format!("wrap-{name}-{width}"));
    let faults = harness.layout_faults().into_iter();
    faults
        .map(|fault| format!("{name} at {width}: {fault}"))
        .collect()
}

/// Open `tab` of the Data Editor, and the entity named `entity` there.
fn show_tab(harness: &mut Harness<SqyreApp>, tab: DataTab, entity: &str) {
    harness.state_mut().apply(vec![
        Intent::Select(PageKind::Data.path()),
        Intent::Select(tab.path()),
    ]);
    harness.run_steps(3);
    crate::test_support::use_middle(harness);
    if !entity.is_empty() {
        harness.pointer_click_largest_label_containing(entity);
        harness.run_steps(3);
        crate::test_support::show_right(harness);
    } else if matches!(tab, DataTab::OverlayButtons | DataTab::MatchCheck) {
        crate::test_support::show_right(harness);
    }
    harness.run_steps(3);
}

/// Every Settings section, macro view and entity's form shows its texts and
/// pairs whole and apart from each other, a member too long for its atlas's
/// row cut short before the row's buttons (`layout.md`).
#[test]
fn every_page_wraps_inside_its_panels_at_every_width() {
    let mut faults = Vec::new();
    for width in WIDTHS {
        let (app, _dir) = full_app();
        let mut harness = Harness::with_size(app, [width, 1000.0]);
        harness.run_steps(3);
        crate::test_support::hide_left(&mut harness);
        for &section in SettingsSection::ALL {
            harness.state_mut().apply(vec![
                Intent::Select(PageKind::Settings.path()),
                Intent::Select(section.path()),
            ]);
            crate::test_support::hide_right(&mut harness);
            let name = format!("settings-{section:?}");
            faults.extend(scene(&mut harness, &name, width));
            crate::test_support::show_right(&mut harness);
            faults.extend(scene(&mut harness, &format!("{name}-advanced"), width));
        }
        for view in MacroCenterKind::LANDED {
            harness.state_mut().apply(vec![
                Intent::Select(PageKind::Macros.path()),
                Intent::Select(view.path()),
            ]);
            crate::test_support::hide_right(&mut harness);
            faults.extend(scene(&mut harness, &format!("macros-{view:?}"), width));
        }
        for (tab, entity) in [
            (DataTab::Programs, ""),
            (DataTab::Items, "Bag"),
            (DataTab::Points, "Close"),
            (DataTab::SearchAreas, "Tiny"),
            (DataTab::Masks, "Round"),
            (DataTab::Atlases, "Big"),
            (DataTab::OverlayButtons, ""),
            (DataTab::MatchCheck, ""),
        ] {
            show_tab(&mut harness, tab, entity);
            if tab == DataTab::Atlases {
                assert!(harness.has_label("Remove point The point beside the upper bank window"));
            }
            faults.extend(scene(&mut harness, &format!("data-{tab:?}"), width));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// The names shown around an entity's form stand in its column, so every
/// value has the same two edges (`layout.md`).
#[test]
fn an_entitys_name_stands_where_its_forms_values_do() {
    let (app, _dir) = full_app();
    let mut harness = Harness::with_size(app, [1200.0, 1000.0]);
    harness.run_steps(3);
    for (tab, entity, other) in [
        (DataTab::Programs, "", "Tags"),
        (DataTab::Items, "Bag", "Variant name"),
        (DataTab::Points, "Close", "Monitor"),
        (DataTab::SearchAreas, "Tiny", "Monitor"),
        (DataTab::Masks, "Round", "Shape"),
    ] {
        show_tab(&mut harness, tab, entity);
        if tab == DataTab::Programs {
            crate::test_support::hide_right(&mut harness);
        }
        let name = harness.value_edges("Name");
        let other = harness.value_edges(other);
        for (name, other) in name.into_iter().zip(other) {
            assert!((name - other).abs() < 1.0, "{tab:?}: {name} and {other}");
        }
    }
}

/// A tree too deep for its panel scrolls sideways: each row is whole, its
/// grip after all it shows, and an arrow key brings the row it selects into
/// view; dragging a row scrolls the tree. One that fits does not scroll
/// (`action-tree.md`).
#[test]
fn a_tree_too_deep_for_its_panel_scrolls_sideways() {
    use sqyre_domain::ActionType;

    let sideways = |harness: &Harness<SqyreApp>| {
        let bars = harness.sideways_scrollbar_rects().into_iter();
        let tree = |bar: &[f32; 4]| bar[3] < 970.0;
        bars.filter(tree).count()
    };
    for (levels, scrolls) in [
        (2, [false, false, false, false, false]),
        (16, [true, false, false, false, false]),
    ] {
        for (width, scrolls) in WIDTHS.into_iter().zip(scrolls) {
            let (mut app, _dir, ..) = app_with_macro();
            for _ in 0..levels {
                insert_action(&mut app, ActionType::Loop);
            }
            insert_action(&mut app, ActionType::Wait);
            let mut harness = Harness::with_size(app, [width, 1000.0]);
            harness.run_steps(6);
            crate::test_support::use_middle(&mut harness);
            harness.audit_shot(&format!("tree-{levels}-{width}"));
            let what = format!("{levels} deep at {width}");
            assert_eq!(sideways(&harness) > 0, scrolls, "{what}");
            let grips = harness.label_rects("Drag to move");
            assert_eq!(grips.len(), levels + 2, "{what}: {grips:?}");
            for grip in &grips {
                assert_eq!(grip[2], grips[0][2], "{what}: {grips:?}");
            }
            let last = grips[grips.len() - 1];
            // The last action added is selected, so it is in view.
            let row = |harness: &Harness<SqyreApp>| {
                let rows = harness.rects_containing("Wait").into_iter();
                rows.filter(|row| row[1] < last[3] && last[1] < row[3])
                    .min_by(|a, b| a[2].total_cmp(&b[2]))
                    .expect("the Wait's row")
            };
            let wait = row(&harness);
            assert!(wait[2] <= last[0] + 1.0, "{what}: {wait:?} under {last:?}");
            if !scrolls {
                continue;
            }
            let panel = harness.label_rect("Add action").expect("the tree's foot")[0];
            assert!(wait[0] > panel, "{what}: {wait:?} is out of view");
            // The first row is wide enough to stand where it is dragged.
            let y = (grips[0][1] + grips[0][3]) / 2.0;
            harness.drag(false, [panel + 60.0, y], [panel + 160.0, y]);
            harness.run_steps(20);
            let dragged = row(&harness);
            assert!(dragged[0] > wait[0] + 20.0, "{what}: {dragged:?}, {wait:?}");
            // From the last row to the first, and back.
            harness.press_test_key(TestKey::ArrowDown);
            harness.run_steps(4);
            assert!(row(&harness)[0] >= dragged[0], "{what}: the first row");
            harness.press_test_key(TestKey::ArrowUp);
            harness.run_steps(4);
            assert_eq!(row(&harness), wait, "{what}: the last row");
        }
    }
}
