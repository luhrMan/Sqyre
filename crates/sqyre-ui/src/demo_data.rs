//! Fixed demo data for README / docs screenshots.

use sqyre_domain::EntityKind;
use sqyre_domain::{
    root_loop, ActionKind, CoordinateOutputs, CoordinateRef, Macro, PressState, ScalarValue,
    VariableDecl, VariableType, PROGRAM_DELIMITER,
};
use sqyre_persist::{
    EntityOp, EntityValue, Library, LibraryHandle, LiveHolders, ProgramCatalog, ProgramItem,
    ProgramPoint, ProgramSearchArea, Saves,
};

const DEMO_PROGRAM: &str = "Demo Program";

fn prog_ref(name: &str) -> CoordinateRef {
    CoordinateRef(format!("{DEMO_PROGRAM}{PROGRAM_DELIMITER}{name}"))
}

fn target_ref(item: &str) -> String {
    format!("{DEMO_PROGRAM}{PROGRAM_DELIMITER}{item}")
}

/// Demo program with a point, search area, and image-search item.
pub fn demo_catalog() -> ProgramCatalog {
    let mut catalog = ProgramCatalog::default();
    catalog.set_resolution_key("1920x1080");
    catalog
        .with(&[
            EntityOp::create_program(DEMO_PROGRAM),
            EntityOp::create_in(
                DEMO_PROGRAM,
                ProgramPoint {
                    name: "center".into(),
                    monitor: 1,
                    x: ScalarValue::Int(960),
                    y: ScalarValue::Int(540),
                },
            ),
            EntityOp::create_in(
                DEMO_PROGRAM,
                ProgramSearchArea {
                    name: "Main area".into(),
                    monitor: 1,
                    left_x: ScalarValue::Int(100),
                    top_y: ScalarValue::Int(100),
                    right_x: ScalarValue::Int(900),
                    bottom_y: ScalarValue::Int(600),
                    rows: 1,
                    cols: 1,
                },
            ),
            EntityOp::create_in(
                DEMO_PROGRAM,
                ProgramItem {
                    name: "Find button".into(),
                    mask: String::new(),
                    stack_max: 0,
                    grid_cols: 0,
                    grid_rows: 0,
                    tags: Vec::new(),
                },
            ),
        ])
        .expect("demo catalog")
}

/// Primary demo macro: focus → move → image search (found/else) → loop.
pub(crate) fn demo_macro() -> Macro {
    let mut focus = sqyre_domain::Action::blank(sqyre_domain::ActionType::FocusWindow);
    if let ActionKind::FocusWindow {
        process_path,
        window_title,
        ..
    } = &mut focus.kind
    {
        // Satisfies validate so the main-window golden has no red error banner.
        *process_path = "/usr/bin/gedit".into();
        *window_title = "Text Editor".into();
    }

    let mut move_act = sqyre_domain::Action::blank(sqyre_domain::ActionType::Move);
    if let ActionKind::Move { point, smooth, .. } = &mut move_act.kind {
        *point = prog_ref("center");
        *smooth = true;
    }

    let mut click = sqyre_domain::Action::blank(sqyre_domain::ActionType::Click);
    if let ActionKind::Click { button, state } = &mut click.kind {
        *button = sqyre_domain::ClickButton::Left;
        *state = PressState::Down;
    }

    let mut type_act = sqyre_domain::Action::blank(sqyre_domain::ActionType::Type);
    if let ActionKind::Type { text, delay_ms } = &mut type_act.kind {
        *text = "Hello, Sqyre!".into();
        *delay_ms = 40;
    }

    let mut wait = sqyre_domain::Action::blank(sqyre_domain::ActionType::Wait);
    if let ActionKind::Wait { time, .. } = &mut wait.kind {
        *time = ScalarValue::Int(500);
    }

    let mut image_search = sqyre_domain::Action::blank(sqyre_domain::ActionType::ImageSearch);
    if let ActionKind::ImageSearch(d) = &mut image_search.kind {
        d.name = "Find button".into();
        d.targets = vec![target_ref("Find button")];
        d.search_area = prog_ref("Main area");
        d.tolerance = 0.95;
        d.blur = 5;
        d.detection.coords = CoordinateOutputs::defaults();
        d.detection.subactions = vec![click];
        d.detection.else_actions = vec![type_act, wait];
    }

    let mut key = sqyre_domain::Action::blank(sqyre_domain::ActionType::Key);
    if let ActionKind::Key { key, state } = &mut key.kind {
        *key = sqyre_domain::Key::Enter;
        *state = PressState::Down;
    }

    let mut loop_act = sqyre_domain::Action::blank(sqyre_domain::ActionType::Loop);
    if let ActionKind::Loop {
        count, subactions, ..
    } = &mut loop_act.kind
    {
        *count = ScalarValue::Int(3);
        *subactions = vec![key];
    }

    let mut m = Macro::new(
        "Demo Macro",
        0,
        vec![
            sqyre_domain::Key::Ctrl,
            sqyre_domain::Key::Shift,
            sqyre_domain::Key::F9,
        ],
    );
    m.tags = vec!["demo".into(), "desktop".into()];
    m.variable_decls = vec![
        VariableDecl {
            name: "retry_count".into(),
            type_: VariableType::Number,
            initial_value: "3".into(),
            description: "Retries before giving up".into(),
        },
        VariableDecl {
            name: "greeting".into(),
            type_: VariableType::Text,
            initial_value: "Hello, Sqyre!".into(),
            description: String::new(),
        },
    ];
    m.root = root_loop(vec![focus, move_act, image_search, loop_act]);
    m
}

/// Second macro so the Macros sidebar shows tags / hotkeys.
pub(crate) fn demo_utility_macro() -> Macro {
    let mut wait = sqyre_domain::Action::blank(sqyre_domain::ActionType::Wait);
    if let ActionKind::Wait { time, .. } = &mut wait.kind {
        *time = ScalarValue::Int(250);
    }
    let mut m = Macro::new("Quick Pause", 0, vec![sqyre_domain::Key::F8]);
    m.tags = vec!["utils".into()];
    m.root = root_loop(vec![wait]);
    m
}

/// In-memory macros used by docs / kittest harnesses.
pub fn demo_macros() -> Vec<Macro> {
    vec![demo_macro(), demo_utility_macro()]
}

/// The demo catalog with the demo macros, each added by a commit; it never
/// saves.
pub fn demo_library() -> LibraryHandle {
    let mut library = LibraryHandle::writable(
        Library::new(Vec::new(), Default::default(), demo_catalog()),
        Saves::Never,
    );
    let ops: Vec<_> = demo_macros()
        .into_iter()
        .map(|m| EntityOp::Create {
            kind: EntityKind::Macro,
            owner: None,
            preferred: m.name.clone(),
            value: Some(EntityValue::Macro(Box::new(m))),
        })
        .collect();
    library
        .writer()
        .and_then(|w| {
            w.commit(
                &ops,
                LiveHolders {
                    hotkey_tag_filters: &mut Vec::new(),
                },
            )
        })
        .expect("the demo macros are valid");
    library
}
