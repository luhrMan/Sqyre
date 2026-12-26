//! Tests of the settings file, which is written off the UI thread.

use sqyre_ui::App;

use crate::test_support::{fixture_app, wait_for};

#[test]
fn changes_close_together_are_written_once_in_the_background() {
    let (mut app, _dir) = fixture_app();
    let path = app.core.library.data_dir.settings_file();
    let file = app.core.settings.file();
    // A disk that takes its time: no write gets past this.
    let busy = file.0.writing.lock();
    for limit in [5, 6, 7] {
        app.core.settings.value.runtime.loop_limit = limit;
        app.apply(vec![]);
    }
    let waiting = file.0.waiting.lock().clone().expect("one write waits");
    assert_eq!(waiting.runtime.loop_limit, 7, "for the last change");
    assert!(!path.exists(), "and the UI did not wait for it");
    drop(busy);
    wait_for(&mut app, "the background write", |_| path.exists());
    let text = std::fs::read_to_string(&path).expect("settings saved");
    assert!(text.contains("loop_limit: 7"), "{text}");
}
