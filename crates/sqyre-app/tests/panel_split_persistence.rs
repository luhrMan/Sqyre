//! Side-panel width persistence app wiring: the saved settings fraction drives
//! the panel across restarts, user drags write back only on release, idle
//! window resize must not rewrite the store. Generic toggle/drag mechanics
//! live in `app_shell` parent tests; this table pins *which* persisted setting
//! each mode writes to and that nothing else is touched. Product-specific
//! cases stay separate below.

mod common;
use common::build_docs_harness;
use sqyre_persist::{UiLayout, UserSettings};

const WIN: [f32; 2] = [1280.0, 800.0];
const RESIZE_TO: [f32; 2] = [900.0, 800.0];
/// Drag the panel's leading edge this many px wider.
const WIDEN_PX: f32 = 120.0;
/// Settings must stay put until the drag is released.
const NO_MOVE_EPSILON: f32 = 0.001;
/// Saved fraction must match the actual panel width within this slack.
const WIDTH_MATCH_EPSILON: f32 = 0.02;

struct PanelCase {
    name: &'static str,
    panel_id: &'static str,
    panel_edge: PanelEdge,
    /// Extra setup to open the surface owning the panel.
    open: fn(&mut sqyre_app::SqyreApp),
    /// Persisted fraction field under test.
    read: fn(&UserSettings) -> f32,
    write: fn(&mut UiLayout, f32),
    default_frac: f32,
    /// Starting persisted fraction for the drag/resize phases.
    start_frac: f32,
}

enum PanelEdge {
    /// Right panel: leading edge is on the left.
    RightLeading,
}

fn panel_size(ctx: &egui::Context, panel_id: &str) -> egui::Vec2 {
    egui::containers::panel::PanelState::load(ctx, egui::Id::new(panel_id))
        .expect("panel state")
        .outer_rect
        .size()
}

const CASES: &[PanelCase] = &[
    PanelCase {
        name: "Main right",
        panel_id: "shell_main_right",
        panel_edge: PanelEdge::RightLeading,
        open: |_| {},
        read: |s| s.ui.main_right_split,
        write: |ui, v| ui.main_right_split = v,
        default_frac: sqyre_persist::DEFAULT_MAIN_RIGHT_FRAC,
        start_frac: sqyre_persist::DEFAULT_MAIN_RIGHT_FRAC,
    },
    PanelCase {
        name: "Data Editor entity panel",
        panel_id: "shell_de_right",
        panel_edge: PanelEdge::RightLeading,
        open: |app| app.open_data_editor_programs_for_docs(),
        read: |s| s.ui.data_editor_right_split,
        write: |ui, v| ui.data_editor_right_split = v,
        default_frac: sqyre_persist::DEFAULT_DATA_EDITOR_RIGHT_FRAC,
        start_frac: sqyre_persist::DEFAULT_DATA_EDITOR_RIGHT_FRAC,
    },
];

#[test]
fn side_panel_persisted_setting_smoke() {
    for case in CASES {
        // Saved fraction drives the panel on open.
        let mut h = build_docs_harness(WIN, |app| {
            (case.write)(&mut app.docs_settings_mut().ui, case.start_frac);
            (case.open)(app);
        });
        h.run_ok();
        let size = panel_size(&h.ctx, case.panel_id);
        let start_w = size.x;
        assert!(
            (start_w - WIN[0] * case.start_frac).abs() < 2.0,
            "{}: panel should open at the saved fraction, got {size:?}",
            case.name
        );

        // Drag widen → exactly this field changes, disk round-trip, restart.
        let edge_x = match case.panel_edge {
            PanelEdge::RightLeading => h.ctx.content_rect().right() - start_w,
        };
        let start = egui::pos2(edge_x + 2.0, WIN[1] / 2.0);
        let end = egui::pos2(edge_x - WIDEN_PX, WIN[1] / 2.0);
        h.hover_at(start);
        h.drag_at(start);
        h.hover_at(end);
        h.run_ok();
        let mid = (case.read)(h.state().docs_settings());
        assert!(
            (mid - case.start_frac).abs() < NO_MOVE_EPSILON,
            "{}: setting must stay until drag_stopped, got {mid}",
            case.name
        );
        h.drop_at(end);
        h.run_ok();

        let frac = (case.read)(h.state().docs_settings());
        let size2 = panel_size(&h.ctx, case.panel_id);
        assert!(
            size2.x > start_w,
            "{}: drag should widen the panel, {size:?} -> {size2:?}",
            case.name
        );
        assert!(
            (frac - size2.x / WIN[0]).abs() < WIDTH_MATCH_EPSILON,
            "{}: saved split {frac} should match panel width {size2:?}",
            case.name
        );
        let reloaded = UserSettings::load_default().unwrap();
        assert!(
            ((case.read)(&reloaded) - frac).abs() < NO_MOVE_EPSILON,
            "{}: settings file split != in-memory {frac}",
            case.name
        );

        // Fresh ctx + no PanelState restores the saved width.
        let mut h2 = build_docs_harness(WIN, |app| {
            (case.write)(&mut app.docs_settings_mut().ui, frac);
            (case.open)(app);
        });
        h2.run_ok();
        let size3 = panel_size(&h2.ctx, case.panel_id);
        assert!(
            (size3.x - size2.x).abs() < 2.0,
            "{}: restart should restore {size2:?}, got {size3:?}",
            case.name
        );

        // Idle window resize tracks the fraction without rewriting it.
        let saved_file = UserSettings::load_default().unwrap();
        h.set_size(egui::vec2(RESIZE_TO[0], RESIZE_TO[1]));
        h.run_ok();
        assert!(
            ((case.read)(h.state().docs_settings()) - frac).abs() < NO_MOVE_EPSILON,
            "{}: idle resize must not rewrite the saved split",
            case.name
        );
        let size4 = panel_size(&h.ctx, case.panel_id);
        assert!(
            (size4.x - RESIZE_TO[0] * frac).abs() < 2.0,
            "{}: panel should track the fraction at the new size, got {size4:?}",
            case.name
        );
        let reloaded_after = UserSettings::load_default().unwrap();
        assert!(
            ((case.read)(&reloaded_after) - (case.read)(&saved_file)).abs() < NO_MOVE_EPSILON,
            "{}: idle resize must not rewrite the settings file",
            case.name
        );
    }
}

#[test]
fn default_split_opens_at_default_frac() {
    for case in CASES {
        let mut h = build_docs_harness(WIN, |app| (case.open)(app));
        h.run_ok();
        let frac = (case.read)(h.state().docs_settings());
        assert!(
            (frac - case.default_frac).abs() < NO_MOVE_EPSILON,
            "{}: default split should be {}, got {frac}",
            case.name,
            case.default_frac
        );
        let size = panel_size(&h.ctx, case.panel_id);
        assert!(
            (size.x - WIN[0] * frac).abs() < 2.0,
            "{}: panel should open at the default fraction, got {size:?}",
            case.name
        );
    }
}

/// Product-specific: a stale egui `PanelState` must not override the saved
/// Main-right fraction.
#[test]
fn main_right_stale_panel_state_yields_to_settings() {
    let mut h = build_docs_harness(WIN, |app| {
        app.docs_settings_mut().ui.main_right_split = sqyre_persist::DEFAULT_MAIN_RIGHT_FRAC;
    });
    h.run_ok();

    let right = h.ctx.content_rect().right();
    let stale = egui::containers::panel::PanelState {
        outer_rect: egui::Rect::from_min_max(
            egui::pos2(right - 900.0, 0.0),
            egui::pos2(right, 700.0),
        ),
    };
    h.ctx
        .data_mut(|d| d.insert_persisted(egui::Id::new("shell_main_right"), stale));
    h.run_ok();

    let size = panel_size(&h.ctx, "shell_main_right");
    assert!(
        (size.x - WIN[0] * sqyre_persist::DEFAULT_MAIN_RIGHT_FRAC).abs() < 2.0,
        "stale 900px state should realign to the saved fraction, got {size:?}"
    );
}
