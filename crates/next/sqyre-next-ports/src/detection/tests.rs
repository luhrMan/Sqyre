use super::*;

fn counter() -> (Arc<SpanCounter>, Arc<Mutex<Vec<&'static str>>>) {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let (h, s) = (Arc::clone(&calls), Arc::clone(&calls));
    let spans = SpanCounter::new(move || h.lock().push("hide"), move || s.lock().push("show"));
    (spans, calls)
}

#[test]
fn nested_spans_hide_once_and_show_after_the_last() {
    let (spans, calls) = counter();
    let outer = spans.enter();
    let inner = spans.enter();
    assert!(spans.held());
    drop(inner);
    assert_eq!(*calls.lock(), ["hide"]);
    drop(outer);
    assert_eq!(*calls.lock(), ["hide", "show"]);
    assert!(!spans.held());
}

#[test]
fn buttons_in_detection_are_never_hidden() {
    let (spans, calls) = counter();
    spans.set_buttons_in_detection(true);
    let span = spans.enter();
    drop(span);
    assert!(calls.lock().is_empty());
}

#[test]
fn turning_the_setting_during_a_span_hides_or_shows_now() {
    let (spans, calls) = counter();
    let span = spans.enter();
    spans.set_buttons_in_detection(true);
    spans.set_buttons_in_detection(false);
    drop(span);
    assert_eq!(*calls.lock(), ["hide", "show", "hide", "show"]);
}

#[test]
fn a_none_span_does_nothing() {
    let span = DetectionSpan::none();
    assert_eq!(format!("{span:?}"), "DetectionSpan { live: false }");
}
