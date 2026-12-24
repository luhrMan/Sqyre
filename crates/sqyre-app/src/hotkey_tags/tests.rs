//! Tests of the hotkey tags: which hotkeys are armed, and the list's switches.

use sqyre_domain::{kind, EntityName, Key, MacroMeta, TagName};
use sqyre_persist::{DataDir, Op, Settings};
use sqyre_ui::{Command, Path};

use crate::test_support::fixture_app;
use crate::SqyreApp;

fn add(app: &mut SqyreApp, name: &str, tags: &[&str]) {
    let meta = MacroMeta {
        hotkey: vec![Key::F1],
        tags: tags.iter().map(|t| TagName::new(*t)).collect(),
        ..MacroMeta::default()
    };
    let op = Op::create::<MacroMeta>(EntityName::<kind::Macro>::new(name), meta);
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
}

fn armed(app: &SqyreApp) -> Vec<String> {
    let bindings = app.core.platform.bridges.chords.bindings();
    bindings
        .iter()
        .map(|b| b.macro_.as_str().to_string())
        .collect()
}

fn tagged_app() -> (SqyreApp, tempfile::TempDir) {
    let (mut app, dir) = fixture_app();
    add(&mut app, "Bake", &["Farm/Wheat"]);
    add(&mut app, "Fight", &["Raid"]);
    add(&mut app, "Plow", &["farm"]);
    add(&mut app, "Solo", &[]);
    (app, dir)
}

#[test]
fn hotkey_tags_arm_only_their_macros_and_none_arms_all() {
    let (mut app, _dir) = tagged_app();
    for (chosen, want) in [
        (vec![], vec!["Bake", "Fight", "Plow", "Solo"]),
        (vec!["Farm"], vec!["Bake", "Plow"]),
        (vec!["FARM / wheat"], vec!["Bake"]),
        (vec![""], vec!["Solo"]),
        (vec!["raid", ""], vec!["Fight", "Solo"]),
    ] {
        app.core.library.live_filters = chosen.iter().map(|t| TagName::new(*t)).collect();
        app.bind_hotkeys();
        assert_eq!(armed(&app), want, "chosen {chosen:?}");
    }
}

#[test]
fn a_groups_hotkey_switch_arms_it_alone_and_is_saved() {
    let (app, dir) = tagged_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Hotkeys of Wheat");
    harness.run_steps(2);
    assert_eq!(armed(harness.state()), ["Bake"]);
    // The tag above takes the one under it in.
    harness.click_label("Hotkeys of Farm");
    harness.run_steps(2);
    assert_eq!(armed(harness.state()), ["Bake", "Plow"]);
    let filters = |harness: &sqyre_ui::test::Harness<SqyreApp>| {
        harness.state().core.library.live_filters.clone()
    };
    assert_eq!(filters(&harness), [TagName::new("Farm")]);
    harness.click_label("Hotkeys of Wheat");
    harness.run_steps(2);
    assert_eq!(
        filters(&harness),
        [TagName::new("Farm")],
        "a covered group's switch does nothing"
    );
    let data = DataDir::at(dir.path().join("data"));
    let saved = Settings::load(&data).expect("settings load");
    assert_eq!(saved.runtime.hotkey_tag_filters, ["Farm"]);
    let reopened = SqyreApp::load_headless(&data).expect("app loads");
    assert_eq!(armed(&reopened), ["Bake", "Plow"]);
    harness.click_label("Hotkeys of Farm");
    harness.run_steps(2);
    assert_eq!(armed(harness.state()).len(), 4, "no tag chosen arms all");
}

#[test]
fn a_chosen_tag_goes_with_its_last_macro() {
    let (mut app, _dir) = tagged_app();
    app.core.library.live_filters = vec![TagName::new("Raid")];
    app.refresh_derived();
    assert_eq!(armed(&app), ["Fight"]);
    let id = app
        .macro_names
        .iter()
        .find(|row| row.1 == "Fight")
        .expect("Fight")
        .0;
    app.run_command(&Path::macro_(id), Command::Delete);
    app.confirm_delete(&Path::macro_(id));
    app.refresh_if_changed();
    assert_eq!(armed(&app), ["Bake", "Plow", "Solo"]);
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
#[test]
fn hotkey_tags_follow_the_focused_program_and_leave_the_choice_alone() {
    use crate::test_support::commit_bound_program;
    use sqyre_ports::test_support::window;

    let (mut app, _dir) = tagged_app();
    add(&mut app, "Dig", &["Mine"]);
    let _ = commit_bound_program(&mut app, "Raid", "/games/raid", "");
    let _ = commit_bound_program(&mut app, "Mine", "/games/other", "");
    app.core.library.live_filters = vec![TagName::new("Farm")];
    app.bind_hotkeys();
    let raid = || Some(window("Raid", "raid", "/games/raid"));

    app.follow_focused_window(raid());
    assert_eq!(armed(&app), ["Bake", "Plow"], "the setting is off");

    app.core.settings.value.runtime.hotkey_tags_while_focused = true;
    app.follow_focused_window(None);
    assert_eq!(armed(&app), ["Bake", "Plow"], "no program seen yet");
    app.follow_focused_window(raid());
    assert_eq!(armed(&app), ["Fight"]);
    app.follow_focused_window(None);
    assert_eq!(armed(&app), ["Fight"], "Sqyre in front keeps the last one");
    let blocked = app.macro_rows.iter().all(|row| match row {
        crate::view::macros::MacroListRow::Group { hotkeys, .. } => {
            hotkeys.as_ref().is_none_or(|switch| switch.follows)
        }
        _ => true,
    });
    assert!(blocked, "the switches wait");

    // A bound program comes before one whose name the window has.
    app.follow_focused_window(Some(window("Mine", "raid", "/games/raid")));
    assert_eq!(armed(&app), ["Fight"]);
    // A new macro of the followed program is armed at once.
    add(&mut app, "Loot", &["Raid"]);
    assert_eq!(armed(&app), ["Fight", "Loot"]);
    app.follow_focused_window(Some(window("Notes", "notes", "/bin/notes")));
    assert_eq!(armed(&app).len(), 6, "no program of its own: all are armed");

    app.core.settings.value.runtime.hotkey_tags_while_focused = false;
    app.follow_focused_window(None);
    assert_eq!(armed(&app), ["Bake", "Plow"], "the choice is back");
    let saved = &app.core.settings.value.runtime.hotkey_tag_filters;
    assert_eq!(saved, &["Farm"]);
}
