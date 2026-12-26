//! Tests of what a run shows, and of the cue sounds.

use std::sync::Arc;

use sqyre_domain::{kind, EntityName};
use sqyre_ports::test_support::RecordingCues;
use sqyre_ports::{Cue, Highlight, Highlighter};
use sqyre_ui::{App as _, Command, Intent, Path};

use crate::test_support::{app_with_macro, wait_for};
use crate::view::PageKind;
use crate::SqyreApp;

#[test]
fn the_running_action_is_marked_only_in_its_own_macros_tree() {
    let (mut app, _dir, _macro_id, action) = app_with_macro();
    let running = |name: &str| Highlight::Running {
        macro_: EntityName::<kind::Macro>::new(name),
        action,
    };
    crate::test_support::pretend_run(&mut app);
    app.core.platform.shared.highlights.emit(running("Farm"));
    assert_eq!(app.run_highlight().running, None, "off by default");

    app.core.settings.value.runtime.highlight_active_action = true;
    app.apply(vec![]);
    let highlights = Arc::clone(&app.core.platform.shared.highlights);
    highlights.emit(running("Farm"));
    assert_eq!(app.run_highlight().running, Some(action));
    highlights.emit(running("Another"));
    assert_eq!(app.run_highlight().running, None, "a macro it runs");
    highlights.emit(running("Farm"));
    app.show_page(PageKind::Settings);
    assert_eq!(app.run_highlight().running, None, "no tree shows");
}

/// Wait for `count` cues, then see them.
fn cues(app: &mut SqyreApp, heard: &RecordingCues, count: usize) -> Vec<(Cue, f32, String)> {
    wait_for(app, "the cue", |_| heard.played().len() >= count);
    heard.played()
}

#[test]
fn adding_and_deleting_sound_as_the_settings_say() {
    let (mut app, _dir, macro_id, _action) = app_with_macro();
    let heard = Arc::new(RecordingCues::default());
    app.core.platform.adapters.cues = heard.clone();
    app.core.settings.value.sound.sound_volume = 9.0;
    app.core.settings.value.sound.add_sound_file = "mine.mp3".to_string();
    app.run_command(&Path::root(), Command::New);
    assert_eq!(
        cues(&mut app, &heard, 1),
        [(Cue::Add, 1.0, "mine.mp3".to_string())]
    );
    let first = Path::macro_(macro_id);
    app.apply(vec![Intent::Run(first.clone(), Command::Delete)]);
    app.apply(vec![Intent::Confirm(first)]);
    assert_eq!(cues(&mut app, &heard, 2)[1].0, Cue::Delete);

    app.core.settings.value.sound.play_add_sound = false;
    app.run_command(&Path::root(), Command::New);
    app.core.settings.value.sound.play_add_sound = true;
    app.core.settings.value.sound.sound_volume = 0.0;
    app.run_command(&Path::root(), Command::New);
    app.core.settings.value.sound.sound_volume = 0.5;
    app.run_command(&Path::root(), Command::New);
    let last = cues(&mut app, &heard, 3);
    assert_eq!(last.len(), 3, "off and silent play nothing");
    assert_eq!(last[2].1, 0.5);
}

#[test]
fn a_run_that_ends_by_itself_sounds_and_a_stopped_one_does_not() {
    let (mut app, _dir, _macro_id, _action) = app_with_macro();
    let heard = Arc::new(RecordingCues::default());
    app.core.platform.adapters.cues = heard.clone();
    let run = |app: &mut SqyreApp| {
        let done = || Ok::<(), sqyre_executor::RunError>(());
        let job = app.core.platform.jobs.spawn(done);
        app.run.started(EntityName::new("Farm"), None, job);
        wait_for(app, "the run", |app| app.core.platform.jobs.is_done(job));
        app.poll_run();
    };
    app.core.platform.bridges.stop.raise();
    run(&mut app);
    app.core.platform.bridges.stop.lower();
    run(&mut app);
    let heard = cues(&mut app, &heard, 1);
    assert_eq!(heard.len(), 1);
    assert_eq!(heard[0].0, Cue::Finish);
}
