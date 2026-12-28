//! Every form at every width, measured (`layout.md`).

use sqyre_domain::{
    kind, ActionKind, ActionType, AreaTarget, CellSelection, CoordRef, EntityName, EntityRef,
    ItemRef, Key, ScalarValue, TagFilter, TagName, Visit,
};

use crate::test::tests::TestApp;
use crate::test::Harness;
use crate::view::{ShowCx, View};
use crate::walk::FieldNames;

/// Between two panels of a [`Sheet`].
const GAP: f32 = 20.0;

/// A text longer than a narrow panel's entry box.
const LONG: &str = "Everburning Lantern of the Deep";

/// A form of every kind, with entries in its lists.
fn filled_forms() -> Vec<(String, Box<dyn Visit>)> {
    let keys = || vec![Key::Ctrl, Key::Shift, Key::Alt, Key::A];
    let tags = || {
        ["raid", "Big Farm", "Inventory slots", "x", "potions"]
            .map(TagName::new)
            .to_vec()
    };
    let items = || {
        let of = |n| ItemRef::parse(&format!("Game~Item {n}"));
        let mut items: Vec<ItemRef> = (0..7).map(of).collect();
        items.push(ItemRef::parse("{loot}"));
        items
    };
    let area = || {
        CoordRef::Entity(AreaTarget {
            area: EntityRef::new("Game", "Grid"),
            cells: Some(CellSelection::from_range(1, 1, 2, 2)),
        })
    };
    let hotkeyed = sqyre_domain::MacroMeta {
        hotkey: keys(),
        tags: tags(),
        ..Default::default()
    };
    let item = sqyre_domain::Item {
        tags: tags(),
        ..Default::default()
    };
    let button = sqyre_domain::OverlayButton {
        show_when_found: Some(sqyre_domain::ShowWhenFound {
            targets: items(),
            search_area: area(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut forms: Vec<(String, Box<dyn Visit>)> = vec![
        ("Macro".into(), Box::new(hotkeyed)),
        ("Point".into(), Box::<sqyre_domain::Point>::default()),
        (
            "Search area".into(),
            Box::<sqyre_domain::SearchArea>::default(),
        ),
        ("Item".into(), Box::new(item)),
        ("Mask".into(), Box::<sqyre_domain::Mask>::default()),
        ("Overlay button".into(), Box::new(button)),
    ];
    for ty in ActionType::ALL {
        let mut kind = ActionKind::blank(*ty);
        match &mut kind {
            ActionKind::ImageSearch(search) => {
                search.target_tags = ["+raid", "-Big Farm", "+Inventory slots", "-x"]
                    .map(TagFilter::new)
                    .to_vec();
                search.targets = items();
                search.sort_by = sqyre_domain::ItemSortBy::Tags;
                search.tag_priority = tags();
                search.detection.search_area = area();
            }
            ActionKind::Conditional(c) => {
                c.condition.clauses = vec![Default::default(); 2];
                c.condition.clauses[0].left = ScalarValue::parse_edit(LONG);
            }
            ActionKind::ForEachRow(rows) => {
                rows.sources = vec![Default::default(); 2];
                rows.sources[0].source = LONG.into();
            }
            ActionKind::ForEachCell(cells) => cells.cells = area(),
            ActionKind::SetVariable(set) => {
                set.assignments = vec![Default::default(); 2];
                set.assignments[0].value = ScalarValue::parse_edit(LONG);
            }
            ActionKind::Prompt(prompt) => {
                prompt.questions = vec![Default::default(); 2];
                prompt.questions[0].label = LONG.into();
            }
            ActionKind::Wait(wait) => {
                wait.mode = sqyre_domain::WaitMode::ContinueKey;
                wait.continue_key = keys();
            }
            ActionKind::NavigateKey(key) => key.chord = keys(),
            ActionKind::NavigateSelect(nav) => {
                nav.chords.up = keys();
                nav.chords.back = keys();
            }
            ActionKind::Loop(_)
            | ActionKind::Ocr(_)
            | ActionKind::FindPixel(_)
            | ActionKind::Move(_)
            | ActionKind::Press(_)
            | ActionKind::Scroll(_)
            | ActionKind::Type(_)
            | ActionKind::SaveVariable(_)
            | ActionKind::FocusWindow(_)
            | ActionKind::RunMacro(_)
            | ActionKind::LoopJump(_) => {}
        }
        forms.push((format!("{ty:?}"), Box::new(kind)));
    }
    forms
}

/// The same form in panels of these widths, side by side.
struct Sheet {
    names: FieldNames,
    forms: Vec<(f32, Box<dyn Visit>)>,
}

impl View for Sheet {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        let path = cx.path().clone();
        let names = self.names;
        let (ui, mut rest) = cx.split();
        let mut left = ui.max_rect().left();
        let top = ui.max_rect().top();
        for (index, (width, form)) in self.forms.iter_mut().enumerate() {
            let rect = egui::Rect::from_min_size(egui::pos2(left, top), egui::vec2(*width, 1e4));
            left += *width + GAP;
            let builder = egui::UiBuilder::new().max_rect(rect).id_salt(index);
            ui.scope_builder(builder, |ui| {
                ui.shrink_clip_rect(rect);
                rest.names = names;
                let path = path.child(crate::path::Segment::Index(index));
                rest.at(ui, path).form(&mut **form);
            });
        }
    }
}

/// Know the area, the tags and the items that [`filled_forms`] name.
fn library(app: &mut TestApp<Sheet>) {
    let mut geometries = crate::CoordGeometries::new();
    geometries.insert_area(
        &EntityName::<kind::Program>::new("Game"),
        &EntityName::<kind::SearchArea>::new("Grid"),
        crate::AreaGeometry {
            on: crate::RecordedOn {
                monitor: sqyre_domain::MonitorSlot::FIRST,
                monitor_size: (200, 100),
                scale: 1.0,
            },
            rect: (0, 0, 80, 60),
            grid: (3, 4),
            image: None,
        },
    );
    app.cx.set_library(crate::view::LibraryCx {
        geometries,
        ..Default::default()
    });
    let cells = (0..7).map(|index| {
        let cell = crate::TargetCell {
            name: format!("Item {index}"),
            tint: crate::TargetTint::None,
            variants: Default::default(),
        };
        (ItemRef::parse(&format!("Game~Item {index}")), cell)
    });
    app.cx.set_target_groups(
        vec![
            crate::TargetGroup {
                title: "raid".into(),
                tint: crate::TargetTint::Include,
                cells: cells.clone().collect(),
                others: Vec::new(),
            },
            crate::TargetGroup {
                title: "Items".into(),
                tint: crate::TargetTint::None,
                cells: cells.collect(),
                others: vec![
                    ItemRef::parse("{loot}"),
                    ItemRef::parse("Game~Gone for good"),
                ],
            },
        ]
        .into(),
    );
}

/// How wide the panels are, from the narrowest side panel to a wide window.
const WIDTHS: [f32; 7] = [200.0, 260.0, 320.0, 420.0, 600.0, 960.0, 1200.0];

/// Every form with its lists filled, in panels of all [`WIDTHS`], shows
/// each name and pair whole, apart from the others (`layout.md`).
#[test]
fn every_form_wraps_inside_its_panel_at_every_width() {
    let mut faults = Vec::new();
    for (mode, names) in [("named", FieldNames::Own), ("icons", FieldNames::IconOnly)] {
        let mut each: Vec<_> = WIDTHS.iter().map(|_| filled_forms()).collect();
        while let Some((name, _)) = each[0].last() {
            let name = name.clone();
            let forms = each.iter_mut().map(|forms| forms.pop().expect("a form").1);
            let forms = WIDTHS.into_iter().zip(forms).collect();
            let mut app = TestApp::new(Sheet { names, forms });
            library(&mut app);
            let wide = WIDTHS.iter().map(|width| width + GAP).sum();
            let mut harness = Harness::with_size(app, [wide, 1500.0]);
            harness.run_steps(3);
            harness.open_all_advanced();
            harness.audit_shot(&format!("wrap-{mode}-{name}"));
            let found = harness.layout_faults();
            faults.extend(found.iter().map(|fault| format!("{name}, {mode}: {fault}")));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A keys field's picker and its Record start the next line together, and
/// only when the one before them has no room for both (`fields.md`).
#[test]
fn a_keys_picker_and_record_wrap_together() {
    let mut lines = std::collections::BTreeSet::new();
    for width in (200..420).step_by(3) {
        let form = sqyre_domain::MacroMeta {
            hotkey: vec![Key::Ctrl, Key::Shift, Key::Alt],
            ..Default::default()
        };
        let forms = vec![(width as f32, Box::new(form) as Box<dyn Visit>)];
        let app = TestApp::new(Sheet {
            names: FieldNames::Own,
            forms,
        });
        let mut harness = Harness::with_size(app, [500.0, 400.0]);
        harness.run_steps(3);
        let record = harness.rect_of(egui::Role::Button, "Record Hotkey");
        let picker = harness.rect_of(egui::Role::ComboBox, "Hotkey");
        assert!(
            (record.center().y - picker.center().y).abs() < 1.0,
            "at {width}: {picker:?} and {record:?}"
        );
        assert!(picker.right() < record.left(), "at {width}");
        assert!(record.right() <= width as f32, "at {width}: {record:?}");
        // The key drawn last above the picker or left of it.
        let mut above = harness.pair_frames().into_iter();
        let last = above.rfind(|key| key.top() < picker.top());
        let last = last.expect("the last key");
        let wraps = last.bottom() < picker.top();
        let whole = last.right() + (record.right() - picker.left()) + 4.0;
        // Inside the section's card; within a point of its edge it is
        // rounding that decides.
        let spare = width as f32 - 5.0 - whole;
        assert!(
            spare.abs() < 1.0 || wraps == (spare < 0.0),
            "at {width}: {last:?}, {picker:?}"
        );
        lines.insert(wraps);
    }
    assert_eq!(lines.len(), 2, "it wraps at some width and not at another");
}
