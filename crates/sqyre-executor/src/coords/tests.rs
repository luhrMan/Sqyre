use super::*;
use crate::test_support::nz;
use sqyre_domain::{GridSize, Point, SearchArea};
use std::num::NonZeroU32;

struct Layout {
    monitors: Vec<Monitor>,
    scale: Option<f64>,
}

impl MonitorLayout for Layout {
    fn monitors(&self) -> Vec<Monitor> {
        self.monitors.clone()
    }

    fn primary_scale(&self) -> Option<f64> {
        self.scale
    }
}

fn monitor(slot: u32, rect: DesktopRect) -> Monitor {
    Monitor {
        slot: MonitorSlot::new(nz(slot)),
        rect,
    }
}

fn int(v: i32) -> ScalarValue {
    ScalarValue::Int(v.into())
}

fn program() -> Entities<kind::Program, Program> {
    let mut at_hd = Coordinates {
        scale: 1.0,
        ..Default::default()
    };
    at_hd.points.insert(
        EntityName::new("Spot"),
        Point {
            monitor: MonitorSlot::new(nz(2)),
            x: int(10),
            y: int(20),
        },
    );
    at_hd.points.insert(
        EntityName::new("Live"),
        Point {
            monitor: MonitorSlot::new(nz(2)),
            x: ScalarValue::String("{X}".into()),
            y: int(5),
        },
    );
    at_hd.search_areas.insert(
        EntityName::new("Bag"),
        SearchArea {
            monitor: MonitorSlot::FIRST,
            left_x: int(0),
            top_y: int(0),
            right_x: int(30),
            bottom_y: int(20),
            rows: GridSize::new(nz(2)),
            cols: GridSize::new(nz(3)),
        },
    );
    let mut at_small = Coordinates {
        scale: 1.0,
        ..Default::default()
    };
    at_small.points.insert(
        EntityName::new("Spot"),
        Point {
            monitor: MonitorSlot::FIRST,
            x: int(1),
            y: int(2),
        },
    );
    at_small.points.insert(
        EntityName::new("OnlySmall"),
        Point {
            monitor: MonitorSlot::FIRST,
            x: int(3),
            y: int(4),
        },
    );
    let mut p = Program::default();
    p.coordinates
        .insert(Resolution::new(nz(1920), nz(1080)), at_hd);
    p.coordinates
        .insert(Resolution::new(nz(800), nz(600)), at_small);
    let mut programs = Entities::new();
    programs.insert(EntityName::new("Game"), p);
    programs
}

fn two_monitors(scale: f64) -> Layout {
    Layout {
        monitors: vec![
            monitor(1, DesktopRect::new(0, 0, 1920, 1080)),
            monitor(2, DesktopRect::new(1920, 0, 1920, 1080)),
        ],
        scale: Some(scale),
    }
}

fn point(text: &str) -> CoordRef<kind::Point> {
    CoordRef::parse(text)
}

#[test]
fn a_point_is_read_at_the_live_resolution_on_its_monitor() {
    let programs = program();
    let coords = Coords::new(&programs, &two_monitors(1.0));
    let vars = VariableStore::new();
    assert_eq!(coords.point(&point("Game~Spot"), &vars), Ok((1930, 20)));
    assert_eq!(
        coords.point(&point("Game~OnlySmall"), &vars),
        Ok((3, 4)),
        "else the first recording that holds it"
    );
}

#[test]
fn a_point_scales_by_the_live_display_scale() {
    let programs = program();
    let coords = Coords::new(&programs, &two_monitors(1.5));
    assert_eq!(
        coords.point(&point("Game~Spot"), &VariableStore::new()),
        Ok((1935, 30))
    );
}

#[test]
fn a_position_that_reads_a_variable_is_already_live() {
    let programs = program();
    let coords = Coords::new(&programs, &two_monitors(2.0));
    let mut vars = VariableStore::new();
    vars.set("X", int(7));
    assert_eq!(coords.point(&point("Game~Live"), &vars), Ok((7, 5)));
    vars.set("X", ScalarValue::Float(100.7));
    assert_eq!(
        coords.point(&point("Game~Live"), &vars),
        Ok((101, 5)),
        "a decimal is the nearest pixel"
    );
    vars.set("Target", ScalarValue::String("Game~Spot".into()));
    assert_eq!(coords.point(&point("{Target}"), &vars), Ok((1940, 40)));
}

#[test]
fn a_missing_monitor_or_reference_is_an_error() {
    let programs = program();
    let one = Layout {
        monitors: vec![monitor(1, DesktopRect::new(0, 0, 1920, 1080))],
        scale: Some(1.0),
    };
    let coords = Coords::new(&programs, &one);
    let vars = VariableStore::new();
    assert_eq!(
        coords.point(&point("Game~Spot"), &vars),
        Err(CoordError::NoMonitor { slot: 2, live: 1 })
    );
    let none = Layout {
        monitors: Vec::new(),
        scale: None,
    };
    let coords = Coords::new(&programs, &none);
    assert_eq!(
        coords.point(&point("Game~OnlySmall"), &vars),
        Ok((3, 4)),
        "no monitors: slot 1 at 0,0"
    );
    assert!(matches!(
        coords.point(&point("Game~Gone"), &vars),
        Err(CoordError::NoPoint { .. })
    ));
    assert!(matches!(
        coords.point(&point("Nope~Spot"), &vars),
        Err(CoordError::NoProgram { .. })
    ));
    assert_eq!(
        coords.point(&CoordRef::Unset, &vars),
        Err(CoordError::Unset("point"))
    );
    assert!(matches!(
        coords.point(&point("{Unset}"), &vars),
        Err(CoordError::UnsetVariable { .. })
    ));
    let mut bad = VariableStore::new();
    bad.set("V", ScalarValue::String("".into()));
    assert!(matches!(
        coords.point(&point("{V}"), &bad),
        Err(CoordError::NotARef { .. })
    ));
    assert_eq!(
        coords.point(&CoordRef::Malformed("x".into()), &vars),
        Err(CoordError::Malformed("point"))
    );
}

#[test]
fn cells_resolve_through_the_areas_grid() {
    let programs = program();
    let coords = Coords::new(&programs, &two_monitors(1.0));
    let vars = VariableStore::new();
    assert_eq!(coords.point(&point("Game~Bag@1,1-1,1"), &vars), Ok((5, 5)));
    assert_eq!(
        coords.point(&point("Game~Bag@1,1-2,3"), &vars),
        Ok((15, 10)),
        "a block's centre"
    );
    assert_eq!(
        coords.point(&point("Game~Bag@2,3+1,1"), &vars),
        Ok((5, 5)),
        "a list's first cell"
    );
    let area: CoordRef<kind::SearchArea> = CoordRef::parse("Game~Bag@2,2-2,3");
    let target = Coords::target(&area, &vars, "search area").expect("a ref");
    assert_eq!(coords.area(&target, &vars), Ok((10, 10, 30, 20)));
    let outside: CoordRef<kind::SearchArea> = CoordRef::parse("Game~Bag@3,1-3,1");
    let target = Coords::target(&outside, &vars, "search area").expect("a ref");
    assert!(matches!(
        coords.area(&target, &vars),
        Err(CoordError::Cells { .. })
    ));
    assert_eq!(rect((1, 2, 4, 6)), DesktopRect::new(1, 2, 3, 4));
    let _ = NonZeroU32::MIN;
}
