use super::*;

fn farm() -> EntityName<kind::Macro> {
    EntityName::new("Farm")
}

#[test]
fn running_progress_and_done_follow_the_run() {
    let h = SharedHighlighter::new();
    let (a, b) = (ActionId::new(), ActionId::new());
    h.emit(Highlight::Running {
        macro_: farm(),
        action: a,
    });
    h.emit(Highlight::Progress {
        macro_: farm(),
        action: b,
        fill: 1.5,
    });
    let snap = h.snapshot();
    assert_eq!(snap.macro_, Some(farm()));
    assert_eq!(snap.running, Some(a));
    assert_eq!(snap.fills.get(&b), Some(&1.0), "a fill is clamped to 1");
    h.emit(Highlight::Done { action: a });
    h.emit(Highlight::Done { action: b });
    let snap = h.snapshot();
    assert_eq!(snap.running, None);
    assert!(snap.fills.is_empty());
}

#[test]
fn off_shows_nothing_but_clear_all_still_clears() {
    let h = SharedHighlighter::new();
    let a = ActionId::new();
    h.emit(Highlight::Running {
        macro_: farm(),
        action: a,
    });
    h.set_enabled(false);
    assert_eq!(h.snapshot(), HighlightSnapshot::default());
    h.emit(Highlight::Running {
        macro_: farm(),
        action: a,
    });
    assert_eq!(h.snapshot().running, None);
    h.set_enabled(true);
    h.emit(Highlight::Running {
        macro_: farm(),
        action: a,
    });
    h.emit(Highlight::ClearAll);
    assert_eq!(h.snapshot(), HighlightSnapshot::default());
}
