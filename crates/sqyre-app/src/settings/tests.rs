//! Tests of the Settings page: its sections and search, saving settings when they

use sqyre_domain::{ListSort, NameKey, OwnSort};
use sqyre_persist::DataDir;
use sqyre_ui::{App, Intent, Path, Segment};

use super::theme;
use crate::test_support::{fixture_app, macros_view, saved_settings, settings_view};
use crate::view::settings::SettingsSection;
use crate::view::PageKind;
use crate::SqyreApp;

#[test]
fn settings_save_only_when_they_change() {
    let (mut app, dir) = fixture_app();
    let file = dir.path().join("data/settings.yaml");
    app.apply(vec![]);
    app.apply(vec![]);
    assert!(!file.exists(), "an unchanged settings writes nothing");
    *macros_view(&mut app).list.sort = ListSort::Descending;
    let search = Path::root().child(Segment::Field("search"));
    app.apply(vec![Intent::Edited(search)]);
    app.core.settings.file().write_now();
    let text = std::fs::read_to_string(&file).expect("settings saved");
    assert!(text.contains("macro_sort: descending"), "{text}");
    std::fs::remove_file(&file).expect("take the file away");
    app.apply(vec![]);
    app.core.settings.file().write_now();
    assert!(!file.exists(), "a second unchanged batch rewrites nothing");
}

#[test]
fn the_panic_key_reaches_the_bridges_on_change() {
    let (mut app, _dir) = fixture_app();
    assert_eq!(
        app.core.platform.bridges.panic_key.get(),
        Some(sqyre_domain::Key::Esc),
        "the default panic key is synced at load"
    );
    app.core.settings.value.runtime.panic_key =
        Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
    app.apply(vec![]);
    assert_eq!(
        app.core.platform.bridges.panic_key.get(),
        None,
        "an unknown panic key is no panic key"
    );
}

#[test]
fn an_unusable_settings_value_loads_as_written_and_is_reported() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(
        data.settings_file(),
        "runtime:\n  loop_limit: 0\n  panic_key: nonsensekey\n",
    )
    .expect("settings file");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    assert_eq!(app.core.settings.value.runtime.loop_limit, 0);
    let problems = app.core.report.problems.lock();
    let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
    assert!(
        messages.iter().any(|m| m.contains("loop limit is 0")),
        "per-field problem at its walk path: {messages:?}"
    );
}

#[test]
fn quitting_writes_the_settings_that_still_wait() {
    let (mut app, dir) = fixture_app();
    app.core.settings.value.runtime.loop_limit = 5;
    app.apply(vec![]);
    app.exit();
    let data = DataDir::at(dir.path().join("data"));
    let reopened = SqyreApp::load_headless(&data).expect("app loads");
    assert_eq!(reopened.core.settings.value.runtime.loop_limit, 5);
}

/// A settings save that fails says so, instead of dropping
/// the error (settings-preferences.md).
#[test]
fn settings_save_failure_is_reported() {
    let (mut app, _dir) = fixture_app();
    let file = app.core.library.data_dir.settings_file();
    let _ = std::fs::remove_file(&file);
    std::fs::create_dir(&file).expect("settings path blocked by a directory");
    app.core.settings.value.runtime.panic_key =
        Some(sqyre_persist::PanicKey::Unknown("xyz".into()));
    app.apply(vec![]);
    app.core.settings.file().write_now();
    app.poll();
    let problems = app.core.report.problems.lock();
    let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
    assert!(
        messages
            .iter()
            .any(|m| m.contains("Failed to save settings")),
        "the failed save is reported: {messages:?}"
    );
}

/// The panic key row shows its error until a usable key is
/// recorded or it is turned off (settings-preferences.md).
#[test]
fn unknown_panic_key_row_says_so() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(data.settings_file(), "runtime:\n  panic_key: nonsensekey\n")
        .expect("settings file");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    assert!(
        harness.has_label_contains("Unknown key \"nonsensekey\""),
        "the panic key row shows why it cannot be used"
    );
    // From another section, and another page, the status line goes to it.
    for from in ["Sound", "Macros"] {
        harness.click_label(from);
        harness.run_steps(2);
        let status = harness.rects_containing("problem(s): ");
        let status = status.first().expect("the status line names it");
        harness.click_at([status[0] + 20.0, (status[1] + status[3]) / 2.0]);
        harness.run_steps(3);
        assert_eq!(harness.state().page, PageKind::Settings, "{from}");
        assert!(
            harness.has_label("Record key"),
            "{from}: the panic key shows"
        );
    }
}

/// The Settings page: sections left, basic centre, advanced
/// right; edits are live and save when settled.
#[test]
fn settings_page_edits_live_and_saves_when_settled() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    assert_eq!(harness.state().page, PageKind::Settings);
    for label in ["General", "Appearance", "Overlay", "Sound", "Data"] {
        assert!(harness.has_label(label), "section {label} in nav");
    }
    crate::test_support::hide_left(&mut harness);
    assert!(
        !harness.rects_containing("Release held inputs").is_empty(),
        "basic field in the centre"
    );
    crate::test_support::show_right(&mut harness);
    assert!(
        !harness.rects_containing("Restore last macro").is_empty(),
        "advanced field on the right"
    );
    // A live edit saves after the batch, with no draft in between.
    {
        let state = harness.state_mut();
        state.core.settings.value.runtime.loop_limit = 5;
        state.apply(vec![]);
    }
    harness.run_steps(1);
    let state = harness.state();
    assert_eq!(saved_settings(state).runtime.loop_limit, 5);
    // The panic row shows the stored key and can turn it off.
    assert!(harness.has_label_contains("Panic key"));
    // Its value stands in the settings' own column (`layout.md`).
    let panic_key = harness
        .state()
        .core
        .settings
        .value
        .runtime
        .panic_key
        .clone();
    let Some(sqyre_persist::PanicKey::Key(key)) = panic_key else {
        panic!("a panic key is set: {panic_key:?}");
    };
    let shown = harness.label_rect(key.as_str()).expect("the key");
    let above = harness.rects_containing("Click flash");
    assert!(
        above.iter().any(|rect| (rect[0] - shown[0]).abs() < 1.0),
        "{shown:?} vs {above:?}"
    );
    harness.audit_shot("settings-general");
    harness.click_label("Turn off");
    harness.run_steps(2);
    let state = harness.state();
    assert_eq!(state.core.settings.value.runtime.panic_key, None);
    assert_eq!(state.core.platform.bridges.panic_key.get(), None);
}

/// An action colour is a field inside a field: its mark is at its own row.
#[test]
fn an_unusable_action_colour_is_reported_at_its_row() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(
        data.settings_file(),
        "ui:\n  action_colors:\n    wait: nothex\n",
    )
    .expect("settings file");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let row = Path::named("page")
        .child(Segment::Named("advanced"))
        .child(Segment::Field("action_colors"))
        .child(Segment::Field("wait"));
    let problems = app.core.report.problems.lock();
    assert_eq!(
        problems
            .iter()
            .filter(|p| p.scope == row)
            .map(|p| p.message.as_str())
            .collect::<Vec<_>>(),
        ["\"nothex\" is not a colour like #rrggbb"]
    );
}

/// An unusable stored value marks its row on the Settings page.
#[test]
fn settings_page_marks_an_unusable_value() {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    data.create().expect("data dir");
    std::fs::write(data.settings_file(), "runtime:\n  loop_limit: 0\n").expect("settings");
    let app = SqyreApp::load_headless(&data).expect("app loads");
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    assert!(
        !harness.rects_containing("Error: ").is_empty(),
        "the unusable loop limit is marked"
    );
}

/// Settings search filters sections by everyday words; the Data
/// section's reload reads the library from disk again.
#[test]
fn settings_search_and_reload() {
    let (app, dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    harness.type_into_label("Search settings", "backup");
    harness.run_steps(2);
    assert!(harness.has_label("Data"), "backup finds Data");
    assert!(!harness.has_label("Appearance"), "others filtered out");
    crate::test_support::show_left(&mut harness);
    harness.click_label("Data");
    harness.run_steps(2);
    assert_eq!(
        harness.state().settings.selected,
        SettingsSection::Data,
        "section selected"
    );
    // External edit on disk, then reload.
    let data_dir = DataDir::at(dir.path().join("data"));
    std::fs::write(
        data_dir.db_file(),
        "macros:\n  External:\n    root:\n      type: loop\n      name: root\nprograms: {}\n",
    )
    .unwrap();
    harness.state_mut().apply(vec![Intent::Edited(
        Path::root().child(Segment::Field("settings-reload")),
    )]);
    assert!(
        harness
            .state()
            .core
            .library
            .handle
            .library()
            .macro_(&NameKey::of("External"))
            .is_some(),
        "reloaded from disk"
    );
}

/// The settings search's "advanced" names every Advanced knob
/// (lists.md): sections holding one stay — General first, so
/// selected — sections with none go, and the knob itself
/// shows in the right panel once that is opened, which never collapses it.
#[test]
fn settings_search_for_advanced_finds_sections_holding_advanced_knobs() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    harness.type_into_label("Search settings", "advanced");
    harness.run_steps(2);
    let state = harness.state();
    assert!(
        state.settings.sections.contains(&SettingsSection::General),
        "General holds advanced knobs"
    );
    assert!(
        state.settings.sections.contains(&SettingsSection::Data),
        "Data holds advanced knobs"
    );
    assert!(
        !state.settings.sections.contains(&SettingsSection::Sound),
        "Sound holds none"
    );
    assert!(
        !state
            .settings
            .sections
            .contains(&SettingsSection::Permissions),
        "Permissions holds none"
    );
    assert_eq!(
        state.settings.selected,
        SettingsSection::General,
        "the first match is selected"
    );
    crate::test_support::show_right(&mut harness);
    assert!(
        !harness.rects_containing("Restore last macro").is_empty(),
        "the advanced knob shows in the right panel"
    );
    assert!(
        !harness.has_label("Sound"),
        "Sound's nav row is filtered out"
    );
}

/// The search hides the settings it does not find, whatever part of a
/// section they are in (settings-preferences.md).
#[test]
fn settings_search_hides_the_settings_it_does_not_find() {
    use SettingsSection::{Appearance, Data, General, Sound};
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    crate::test_support::show_left(&mut harness);
    let labelled = |section: SettingsSection, key: &str| {
        let mut specs = section.specs().iter();
        specs.find(|spec| spec.key == key).expect(key).label
    };
    let volume = labelled(Sound, "sound_volume");
    let finish = labelled(Sound, "play_finish_sound");
    let limit = labelled(General, "loop_limit");
    let border = labelled(Appearance, "window_border");
    let decorations = labelled(Appearance, "window_decorations");
    let scale = labelled(Appearance, "ui_scale");
    let colours = labelled(Appearance, "action_colors");
    let running: &str = &format!("Sqyre {}", crate::VERSION);
    // The query, the section it opens, and what it shows and hides there.
    let cases: [(&str, SettingsSection, &[&str], &[&str]); 9] = [
        ("volume", Sound, &[volume], &[finish]),
        // Its title: all of it.
        ("sound", Sound, &[volume, finish], &[]),
        // A word of its help.
        ("thin", Appearance, &[border], &[decorations, scale]),
        // The title of a group: all of the group.
        ("window", Appearance, &[border, decorations], &[scale]),
        // A setting inside another, under Advanced.
        ("control flow", Appearance, &[colours], &[border]),
        // Only a keyword: all of the section.
        ("behavior", General, &[limit, "Record key"], &[]),
        ("panic", General, &["Record key"], &[limit]),
        ("restore from", Data, &["Restore from backup"], &[running]),
        ("changelog", Data, &[running], &["Back up now"]),
    ];
    for (query, section, shown, hidden) in cases {
        crate::test_support::show_left(&mut harness);
        harness.type_into_label("Search settings", query);
        harness.run_steps(2);
        crate::test_support::show_left(&mut harness);
        harness.click_label(section.label());
        harness.run_steps(2);
        for label in shown {
            assert!(!harness.label_rects(label).is_empty(), "{query}: {label}");
        }
        for label in hidden {
            assert!(harness.label_rects(label).is_empty(), "{query}: {label}");
        }
        crate::test_support::show_left(&mut harness);
        harness.click_label("Clear search");
        harness.run_steps(2);
    }
}

/// A match under Advanced leaves the closed right panel closed, and the
/// middle says where it is; a section asked for from outside shows whole.
#[test]
fn settings_search_leaves_the_right_panel_closed_on_an_advanced_match() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    harness.state_mut().core.settings.value.ui.right_panel_open = false;
    harness.type_into_label("Search settings", "diagnostic");
    harness.run_steps(2);
    let state = harness.state_mut();
    assert!(
        !state.core.settings.value.ui.right_panel_open,
        "typing does not open the panel"
    );
    assert_eq!(state.settings.selected, SettingsSection::General);
    let said = harness.rects_containing("is in the advanced settings");
    assert!(!said.is_empty(), "the middle says so");

    let asked = vec![crate::request::Request::Select(
        SettingsSection::Data.path(),
    )];
    harness.state_mut().carry_out(asked);
    harness.run_steps(2);
    let page = &harness.state().settings;
    assert_eq!(page.selected, SettingsSection::Data);
    assert!(page.query.is_empty(), "the search is dropped");
    assert_eq!(page.sections, SettingsSection::ALL);
}

/// A section opened from outside the page may be one the search hides:
/// no shown row is selected, so ↓ starts at the first (lists.md).
#[test]
fn arrows_start_at_the_ends_when_the_search_hides_the_section() {
    use sqyre_ui::test::TestKey;
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Settings");
    harness.run_steps(2);
    crate::test_support::show_left(&mut harness);
    harness.type_into_label("Search settings", "advanced");
    harness.run_steps(2);
    let shown = harness.state().settings.sections.clone();
    assert!(shown.len() > 1, "there is a second row to land on");
    for (key, expected) in [
        (TestKey::ArrowDown, shown[0]),
        (TestKey::ArrowUp, shown[shown.len() - 1]),
    ] {
        harness.state_mut().settings.selected = SettingsSection::Sound;
        harness.run_steps(1);
        crate::test_support::show_left(&mut harness);
        harness.focus_label(shown[0].label());
        harness.run_steps(1);
        harness.press_test_key(key);
        harness.run_steps(2);
        assert_eq!(harness.state().settings.selected, expected);
    }
}

/// The zoom shortcuts edit the UI scale a tenth at a time, within its range.
#[test]
fn zoom_shortcuts_edit_the_ui_scale() {
    use sqyre_ui::test::TestKey;

    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let mut press = |key: TestKey| {
        harness.press_command_test_key(key);
        harness.run_steps(2);
        harness.state().core.settings.value.ui.ui_scale
    };
    assert_eq!(press(TestKey::Equals), 1.1);
    assert_eq!(press(TestKey::Equals), 1.2);
    assert_eq!(press(TestKey::Num0), 1.0);
    for _ in 0..8 {
        press(TestKey::Minus);
    }
    assert_eq!(press(TestKey::Minus), 0.5, "the smallest there is");
}

/// The appearance settings make the look: the window's title bar and line,
/// the font, the zoom and each action colour, where it is one.
#[test]
fn the_look_follows_the_appearance_settings() {
    let (mut app, _dir) = fixture_app();
    let usual = theme(&app.core.settings.value.ui);
    let ui = &mut app.core.settings.value.ui;
    ui.action_colors.wait = "#102030".into();
    ui.action_colors.detection = "nonsense".into();
    ui.ui_font_family = sqyre_persist::Retained::Known(sqyre_persist::UiFontFamily::Monospace);
    ui.window_decorations = false;
    ui.line_wrap = false;
    ui.ui_scale = 99.0;
    let look = theme(&app.core.settings.value.ui);
    let (fills, before) = (
        look.palette().action_pastels,
        usual.palette().action_pastels,
    );
    assert_eq!(fills.wait, sqyre_theme::Color::rgb(16, 32, 48));
    assert_eq!(fills.detection, before.detection);
    assert!(look.mono_ui() && !usual.mono_ui());
    assert!(usual.line_wrap() && !look.line_wrap());
    assert!(look.window().border && !look.window().decorations);
    assert_eq!((usual.zoom(), look.zoom()), (1.0, 2.5));
    app.core.settings.value.ui.window_border = false;
    assert!(!theme(&app.core.settings.value.ui).window().border);
}

/// Every themed part is the accent until it has a colour of its own, which
/// changes it alone (settings-preferences.md).
#[test]
fn every_part_follows_the_accent_unless_it_has_its_own_colour() {
    use crate::settings::palette;
    use sqyre_persist::PartColorPrefs;
    use sqyre_theme::{Color, Parts};

    type Setting = fn(&mut PartColorPrefs) -> &mut String;
    type Part = fn(&mut Parts) -> &mut Color;
    let parts: [(Setting, Part); 10] = [
        (|own| &mut own.window_border, |to| &mut to.window_border),
        (|own| &mut own.headers, |to| &mut to.headers),
        (|own| &mut own.lines, |to| &mut to.lines),
        (|own| &mut own.selection, |to| &mut to.selection),
        (|own| &mut own.toolbar_shield, |to| &mut to.toolbar_shield),
        (|own| &mut own.window_icon, |to| &mut to.window_icon),
        (|own| &mut own.tray_icon, |to| &mut to.tray_icon),
        (|own| &mut own.hub_button, |to| &mut to.hub_button),
        (|own| &mut own.overlay_buttons, |to| &mut to.overlay_buttons),
        (|own| &mut own.desktop_marks, |to| &mut to.desktop_marks),
    ];
    let mut ui = sqyre_persist::UiSettings::default();
    assert_eq!(palette(&ui).parts, Parts::all(sqyre_theme::BRAND_GOLD));
    ui.accent_color = "#285ae6".into();
    let blue = Parts::all(Color::rgb(40, 90, 230));
    assert_eq!(palette(&ui).parts, blue);
    for (setting, part) in parts {
        let mut ui = ui.clone();
        *setting(&mut ui.part_colors) = "#102030".into();
        let mut want = blue;
        *part(&mut want) = Color::rgb(16, 32, 48);
        assert_eq!(palette(&ui).parts, want);
        *setting(&mut ui.part_colors) = "nonsense".into();
        assert_eq!(palette(&ui).parts, blue);
    }
}

/// Each colour in Settings has a picker, which writes it as `#rrggbb`.
#[test]
fn every_colour_setting_has_a_picker() {
    use sqyre_domain::{FieldKind, FieldRef, FieldSpec, Visit};

    fn colours(specs: &'static [FieldSpec], out: &mut Vec<&'static str>) {
        for spec in specs {
            match spec.kind {
                FieldKind::HexColor => out.push(spec.label),
                FieldKind::Nested(inner) => colours(inner, out),
                _ => {}
            }
        }
    }
    fn held(value: &dyn Visit, out: &mut Vec<String>) {
        value.visit(&mut |_, field| match field {
            FieldRef::HexColor(text) if !text.is_empty() => out.push(text.to_string()),
            FieldRef::Nested(inner) => held(inner, out),
            _ => {}
        });
    }

    let mut found = 0;
    for section in [SettingsSection::Appearance, SettingsSection::Overlay] {
        let mut labels = Vec::new();
        colours(section.specs(), &mut labels);
        found += labels.len();
        for label in labels {
            let (app, _dir) = fixture_app();
            let mut harness = sqyre_ui::test::Harness::with_size(app, [1600.0, 1600.0]);
            harness.run_steps(2);
            harness.click_label("Settings");
            harness.run_steps(2);
            harness.click_label(section.label());
            harness.run_steps(2);
            let button = format!("Pick {label}");
            harness.click_label(&button);
            harness.run_steps(4);
            let [left, _, _, bottom] = harness.label_rect(&button).expect("its button");
            // By the window's right edge it opens further left.
            harness.click_at([(left + 100.0).min(1400.0), bottom + 180.0]);
            harness.run_steps(2);
            harness.audit_shot(&format!("settings-color-{label}"));
            let settings = &harness.state().core.settings.value;
            let mut texts = Vec::new();
            held(&settings.ui, &mut texts);
            held(&settings.overlay, &mut texts);
            assert_eq!(texts.len(), 1, "{label}: {texts:?}");
            let picked = sqyre_domain::Rgb::parse(&texts[0]).expect("a colour");
            assert_eq!(texts[0], picked.to_string(), "{label}");
        }
    }
    assert_eq!(
        found, 18,
        "accent, ten parts, six action colours and a new button's icon"
    );
}

/// With the title bar off the toolbar has the window's buttons.
#[test]
fn the_toolbar_has_the_windows_buttons_while_the_title_bar_is_off() {
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    let names = ["Minimize", "Maximize", "Close window"];
    assert!(names.iter().all(|name| !harness.has_label(name)));
    harness
        .state_mut()
        .core
        .settings
        .value
        .ui
        .window_decorations = false;
    harness.run_steps(2);
    assert!(names.iter().all(|name| harness.has_label(name)));
}

/// Every setting's icon tells it apart from the others under its
/// heading (`layout.md`), and so do Match Check's own settings.
#[test]
fn every_setting_has_its_own_icon() {
    use sqyre_domain::Fields;

    for (form, fields) in [
        ("General", sqyre_persist::RuntimeSettings::FIELDS),
        ("Appearance", sqyre_persist::UiSettings::FIELDS),
        ("Overlay", sqyre_persist::OverlaySettings::FIELDS),
        ("Sound", sqyre_persist::SoundSettings::FIELDS),
        ("Data", sqyre_persist::DataSettings::FIELDS),
        ("Logging", sqyre_persist::LoggingSettings::FIELDS),
        ("Match Check", crate::data::tools::MatchSettings::FIELDS),
    ] {
        sqyre_ui::test::assert_field_icons(form, fields);
    }
}

#[test]
fn the_settings_sections_sort() {
    let (mut app, _dir) = fixture_app();
    app.apply(vec![Intent::Select(PageKind::Settings.path())]);
    let mut sorted = |sort| {
        *settings_view(&mut app).sort = sort;
        let search = Path::root().child(Segment::Field("search"));
        app.apply(vec![Intent::Edited(search)]);
        settings_view(&mut app).sections.to_vec()
    };
    let mut labels: Vec<_> = SettingsSection::ALL.iter().map(|s| s.label()).collect();
    labels.sort_unstable();
    labels.reverse();
    let shown: Vec<_> = sorted(OwnSort::Descending)
        .iter()
        .map(|section| section.label())
        .collect();
    assert_eq!(shown, labels);
    assert_eq!(sorted(OwnSort::Own), SettingsSection::ALL);
}

/// The terminal shows the log types that are ticked
/// (settings-preferences.md). What it shows is one state for the whole
/// process, so this reads the setting it follows.
#[test]
fn a_log_type_ticked_in_settings_shows_in_the_terminal() {
    use sqyre_domain::LogType;
    let (app, _dir) = fixture_app();
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 1000.0]);
    harness.run_steps(2);
    let shows = |harness: &sqyre_ui::test::Harness<SqyreApp>, log_type| {
        let settings = &harness.state().core.settings.value;
        settings.logging.shows(log_type)
    };
    assert!(!shows(&harness, LogType::ModifierKeys));
    harness.click_label("Settings");
    harness.run_steps(2);
    harness.click_label("Logging");
    harness.run_steps(2);
    harness.click_checkbox_label("Modifier keys");
    harness.run_steps(2);
    assert!(shows(&harness, LogType::ModifierKeys));
    assert!(!shows(&harness, LogType::InputFrames));
}

/// With room for icons alone the sections are their icons, which select
/// them as their rows do (`layout.md`).
#[test]
fn a_narrow_section_list_selects_by_icon() {
    let (mut app, _dir) = fixture_app();
    app.apply(vec![Intent::Select(PageKind::Settings.path())]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::hide_left(&mut harness);
    harness.audit_shot("settings-narrow");
    let row = harness.label_rect("Overlay").expect("Overlay");
    assert!(row[2] < 60.0, "its icon alone: {row:?}");
    harness.click_label("Overlay");
    harness.run_steps(2);
    let app = harness.state();
    assert_eq!(app.settings.selected, SettingsSection::Overlay);
    assert!(!app.core.settings.value.ui.left_panel_open);
}

/// Open panels on hover, on at first, picks what opens a closed side
/// panel from its strip: resting on it, or only a click (`layout.md`).
#[test]
fn a_click_on_empty_space_of_the_settings_sections_keeps_the_selection() {
    let (mut app, _dir) = fixture_app();
    app.apply(vec![Intent::Select(PageKind::Settings.path())]);
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    crate::test_support::show_left(&mut harness);
    assert_eq!(harness.state().settings.selected, SettingsSection::General);
    let [left, _, right, bottom] = harness.label_rect("Logging").expect("Logging");
    harness.click_at([(left + right) / 2.0, bottom + 48.0]);
    harness.run_steps(2);
    assert_eq!(harness.state().settings.selected, SettingsSection::General);
}

/// Open panels on hover, on at first, picks what opens a closed side
/// panel from its strip: resting on it, or only a click (`layout.md`).
#[test]
fn open_panels_on_hover_picks_what_opens_a_closed_panel() {
    use sqyre_ui::PanelOpening;
    let (mut app, _dir) = fixture_app();
    assert!(app.core.settings.value.ui.open_panels_on_hover);
    for (on, opening) in [(false, PanelOpening::Click), (true, PanelOpening::Hover)] {
        app.core.settings.value.ui.open_panels_on_hover = on;
        app.refresh_derived();
        assert_eq!(app.core.cx.panel_opening(), opening, "on: {on}");
    }
}
