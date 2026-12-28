//! The pages at several window widths, measured (`layout.md`).

use sqyre_domain::{kind, Atlas, AtlasMember, AtlasTarget, EntityName, Mask, ProgramMeta};
use sqyre_persist::{InProgram, Op};
use sqyre_ui::test::Harness;
use sqyre_ui::{App, Intent, Path};

use crate::test_support::*;
use crate::view::data::DataTab;
use crate::view::macros::MacroCenterKind;
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

/// Windows whose right panel goes from narrow to wide.
const WIDTHS: [f32; 4] = [760.0, 960.0, 1200.0, 1900.0];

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
    if !entity.is_empty() {
        harness.pointer_click_largest_label_containing(entity);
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
        for section in [
            SettingsSection::General,
            SettingsSection::ActionDefaults,
            SettingsSection::Appearance,
            SettingsSection::Overlay,
            SettingsSection::Sound,
            SettingsSection::Permissions,
            SettingsSection::Data,
        ] {
            harness.state_mut().apply(vec![
                Intent::Select(PageKind::Settings.path()),
                Intent::Select(section.path()),
            ]);
            let name = format!("settings-{section:?}");
            faults.extend(scene(&mut harness, &name, width));
        }
        for view in MacroCenterKind::LANDED {
            harness.state_mut().apply(vec![
                Intent::Select(PageKind::Macros.path()),
                Intent::Select(view.path()),
            ]);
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
/// value starts at one x (`layout.md`).
#[test]
fn an_entitys_name_starts_where_its_forms_values_do() {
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
        let name = harness.value_left("Name");
        let other = harness.value_left(other);
        assert!((name - other).abs() < 1.0, "{tab:?}: {name} and {other}");
    }
}
