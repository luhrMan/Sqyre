use super::*;
use std::sync::atomic::AtomicUsize;

fn counting(fx: &SharedClickFx) -> Arc<AtomicUsize> {
    let hits = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&hits);
    fx.set_listener(Some(Arc::new(move |x, y| {
        assert_eq!((x, y), (10, 20));
        seen.fetch_add(1, Ordering::SeqCst);
    })));
    hits
}

#[test]
fn a_press_reaches_the_listener_when_on() {
    let fx = SharedClickFx::new();
    let hits = counting(&fx);
    fx.click_at(10, 20);
    assert_eq!(hits.load(Ordering::SeqCst), 1);
    fx.set_enabled(false);
    fx.click_at(10, 20);
    assert_eq!(hits.load(Ordering::SeqCst), 1, "off: nothing delivered");
    fx.set_enabled(true);
    fx.set_listener(None);
    fx.click_at(10, 20);
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "no listener: nothing delivered"
    );
    assert_eq!(
        format!("{fx:?}"),
        "SharedClickFx { enabled: true, listening: false }"
    );
}
