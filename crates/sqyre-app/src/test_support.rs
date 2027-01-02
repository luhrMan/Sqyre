//! Fixtures the app tests share: a loaded app, its entities and image picks.

use sqyre_domain::{
    kind, Action, ActionKind, ActionType, Atlas, EntityId, EntityName, GridSize, ImageSearch, Item,
    MacroMeta, Mask, NameKey, OverlayButton, Point, ProgramMeta, Resolution, ScalarValue,
    SearchArea, TagName, VariableDecl,
};
use sqyre_persist::{DataDir, InItem, InMacro, InProgram, Op, Settings};
use sqyre_ui::{App, Command, Intent, Path, Segment, Submenu};

use crate::data::{self, draft::DataDraft};
use crate::macros::{MacroEdits, Shown};
use crate::run::RunState;
use crate::settings::action_defaults::new_action;
use crate::view::data::program_path;
use crate::view::macros::{group_key, macro_settings_path, ListName, MacroListRow};
use crate::view::settings::SettingsPageView;
use crate::SqyreApp;

pub(crate) fn fixture_app() -> (SqyreApp, tempfile::TempDir) {
    let dir = tempfile::tempdir().expect("tempdir");
    let data = DataDir::at(dir.path().join("data"));
    let app = SqyreApp::load_headless(&data).expect("app loads on an empty data dir");
    (app, dir)
}

/// The colour emojis' font.
pub(crate) fn noto() -> Vec<u8> {
    include_bytes!("../../sqyre-ui/assets/emoji/Noto-COLRv1.ttf").to_vec()
}

/// Record a click at each of the places, and press Esc.
pub(crate) fn record_clicks(app: &mut SqyreApp, places: &[(i32, i32)]) {
    use sqyre_domain::MouseButton;
    let recording = app.core.platform.bridges.recording.clone();
    recording.arm();
    for (x, y) in places {
        recording.pointer_at(*x, *y);
        recording.on_button(MouseButton::Left, true);
        recording.on_button(MouseButton::Left, false);
    }
    assert!(recording.on_escape(), "esc finished it");
    app.poll();
}

/// The settings as the file holds them, once what waits is written.
pub(crate) fn saved_settings(app: &SqyreApp) -> Settings {
    app.core.settings.file().write_now();
    Settings::load(&app.core.library.data_dir).expect("settings load")
}

/// Poll until `done` answers yes; a background job that never gets there
/// fails the test.
pub(crate) fn wait_for(
    app: &mut SqyreApp,
    what: &str,
    mut done: impl FnMut(&mut SqyreApp) -> bool,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !done(app) {
        assert!(std::time::Instant::now() < deadline, "{what} never came");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
}

/// Draw frames until `done` answers yes; a background job that never gets
/// there fails the test.
pub(crate) fn settle(
    harness: &mut sqyre_ui::test::Harness<SqyreApp>,
    what: &str,
    mut done: impl FnMut(&SqyreApp) -> bool,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while !done(harness.state()) {
        assert!(std::time::Instant::now() < deadline, "{what} never came");
        std::thread::sleep(std::time::Duration::from_millis(1));
        harness.run_steps(1);
    }
}

/// An app on a temp data dir with macro "Farm" holding one named
/// Image Search action, selected with its draft open.
pub(crate) fn app_with_macro() -> (
    SqyreApp,
    tempfile::TempDir,
    EntityId<kind::Macro>,
    EntityId<kind::Action>,
) {
    let (mut app, dir) = fixture_app();
    let scope = Path::root();
    let created =
        Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
    assert!(app.core.commit(vec![created], &scope));
    app.refresh_derived();
    let macro_id = first_macro(&app);
    let root_id = app
        .core
        .library
        .handle
        .library()
        .macros()
        .by_id(macro_id)
        .expect("macro")
        .1
        .root
        .id;
    let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
        name: "Find".to_string(),
        ..Default::default()
    })));
    let insert = Op::create::<Action>(
        sqyre_persist::InTree {
            parent: sqyre_domain::TreeNodeRef::Action(root_id),
            slot: sqyre_domain::InsertSlot::Last,
        },
        action,
    );
    assert!(app.core.commit(vec![insert], &scope));
    app.refresh_derived();
    app.macros.select_macro(&app.core, macro_id);
    let action_id = macros_view(&mut app).rows[1].node.owner();
    app.macros
        .select_rows(vec![sqyre_ui::TreeNode::Action(action_id)]);
    app.sync_forms();
    (app, dir, macro_id, action_id)
}

pub(crate) fn tagged_macro(app: &mut SqyreApp, name: &str, tags: &[&str]) {
    let meta = MacroMeta {
        tags: tags.iter().map(|t| TagName::new(*t)).collect(),
        ..MacroMeta::default()
    };
    let created = Op::create::<MacroMeta>(EntityName::<kind::Macro>::new(name), meta);
    assert!(app.core.commit(vec![created], &Path::root()));
    app.refresh_derived();
}

/// Have Farm run, as a job that is over at once: a frame ends the run.
pub(crate) fn pretend_run(app: &mut SqyreApp) {
    let job = app.core.platform.jobs.spawn(|| ());
    app.run.started(EntityName::new("Farm"), None, job);
}

/// Have Farm run until what this returns is dropped.
pub(crate) fn pretend_long_run(app: &mut SqyreApp) -> std::sync::mpsc::Sender<()> {
    let (running, over) = std::sync::mpsc::channel::<()>();
    let job = app.core.platform.jobs.spawn(move || {
        let _ = over.recv();
    });
    app.run.started(EntityName::new("Farm"), None, job);
    running
}

/// Forget the run, as though it had ended.
pub(crate) fn forget_run(app: &mut SqyreApp) {
    app.run = RunState::default();
}

/// Owner-copy broken count for the 0d live gate: set
/// `SQYRE_OWNER_DATA_COPY` to a copied `~/.sqyre` data dir.
/// Create a program through the door and select its id.
pub(crate) fn commit_program(app: &mut SqyreApp, name: &str) -> EntityId<kind::Program> {
    let op = Op::create::<ProgramMeta>(
        EntityName::<kind::Program>::new(name),
        ProgramMeta::default(),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
    program_named(app, name)
}

/// Program Game with the search area Grid: 3 rows and 4 columns of
/// 20 px cells from (100, 100).
pub(crate) fn commit_grid(app: &mut SqyreApp) {
    let program = commit_program(app, "Game");
    let target = app.core.library.handle.library().target(program);
    let size = |n: u32| std::num::NonZeroU32::new(n).expect("nonzero");
    let area = SearchArea {
        left_x: ScalarValue::Int(100),
        top_y: ScalarValue::Int(100),
        right_x: ScalarValue::Int(180),
        bottom_y: ScalarValue::Int(160),
        rows: GridSize::new(size(3)),
        cols: GridSize::new(size(4)),
        ..SearchArea::default()
    };
    let place = InProgram {
        program: target.expect("program target"),
        at: Resolution::new(size(800), size(600)),
        name: EntityName::<kind::SearchArea>::new("Grid"),
    };
    assert!(app
        .core
        .commit(vec![Op::create(place, area)], &Path::root()));
    app.refresh_derived();
}

pub(crate) fn find_file(dir: &std::path::Path, name: &str) -> Option<std::path::PathBuf> {
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir).ok()? {
            let path = entry.ok()?.path();
            if path.is_dir() {
                if let Some(found) = find_file(&path, name) {
                    return Some(found);
                }
            } else if path.file_name().is_some_and(|f| f == name) {
                return Some(path);
            }
        }
    }
    None
}

/// Create a program bound to (`path`, `title`) through the
/// door and select it.
pub(crate) fn commit_bound_program(
    app: &mut SqyreApp,
    name: &str,
    path: &str,
    title: &str,
) -> EntityId<kind::Program> {
    let meta = ProgramMeta {
        process_path: path.to_string(),
        window_title: title.to_string(),
        tags: Vec::new(),
    };
    let op = Op::create::<ProgramMeta>(EntityName::<kind::Program>::new(name), meta);
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
    let id = program_named(app, name);
    select_program(app, id);
    id
}

/// Open the Data Editor over `app` (its selected program's
/// Programs-tab form showing).
pub(crate) fn open_data_editor(app: SqyreApp) -> sqyre_ui::test::Harness<SqyreApp> {
    let mut harness = sqyre_ui::test::Harness::with_size(app, [1200.0, 800.0]);
    harness.run_steps(2);
    harness.click_label("Data Editor");
    harness.run_steps(2);
    harness
}

/// Open or close the right panel, when it is not already so (`layout.md`).
fn set_right(harness: &mut sqyre_ui::test::Harness<SqyreApp>, open: bool) {
    if harness.state().core.settings.value.ui.right_panel_open == open {
        return;
    }
    if open {
        harness.click_label("Show right panel");
    } else {
        // An open panel has no button of its own to close it.
        let intents = vec![sqyre_ui::toggle_right_panel()];
        harness.state_mut().apply(intents);
    }
    harness.run_steps(2);
}

/// Have the right panel open from the start, for a test of its form.
pub(crate) fn open_form(app: &mut SqyreApp) {
    crate::settings::open_right_panel(&mut app.core);
}

/// Open the left bar's submenu that lists all the page has (`layout.md`).
pub(crate) fn show_list(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    set_submenu(harness, Some(Submenu::List));
}

/// Open the left bar's submenu of the group of the outermost tag `tag`, or
/// with none of the untagged macros.
pub(crate) fn show_group(harness: &mut sqyre_ui::test::Harness<SqyreApp>, tag: &str) {
    let key = group_key(TagName::new(tag).key().segments());
    set_submenu(harness, Some(Submenu::Group(key)));
}

/// Close the left bar's submenu so the middle can be used (`layout.md`).
pub(crate) fn hide_list(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    set_submenu(harness, None);
}

fn set_submenu(harness: &mut sqyre_ui::test::Harness<SqyreApp>, to: Option<Submenu>) {
    if harness.state().submenu != to {
        harness.state_mut().apply(vec![Intent::Submenu(to)]);
        harness.run_steps(3);
    }
}

/// Where the row called `label` stands in the open submenu: the left bar may
/// have an icon of the same name.
pub(crate) fn listed(harness: &sqyre_ui::test::Harness<SqyreApp>, label: &str) -> [f32; 4] {
    let rects = harness.label_rects(label).into_iter();
    let row = rects.max_by(|a, b| a[0].total_cmp(&b[0]));
    row.unwrap_or_else(|| panic!("no row called {label}"))
}

/// Click the row called `label` in the open submenu.
pub(crate) fn click_listed(harness: &mut sqyre_ui::test::Harness<SqyreApp>, label: &str) {
    let [left, top, right, bottom] = listed(harness, label);
    harness.click_at([(left + right) / 2.0, (top + bottom) / 2.0]);
}

/// Show the right panel so a form can be used (`layout.md`).
pub(crate) fn show_right(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    set_right(harness, true);
}

/// Hide the right panel so the middle can be used (`layout.md`).
pub(crate) fn hide_right(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    set_right(harness, false);
}

/// Close what stands over the middle so it can be used (`layout.md`).
pub(crate) fn use_middle(harness: &mut sqyre_ui::test::Harness<SqyreApp>) {
    hide_list(harness);
    hide_right(harness);
}

/// Select `id` as the Data Editor's program (its draft
/// rebuilds on the next frame).
pub(crate) fn select_program(app: &mut SqyreApp, id: EntityId<kind::Program>) {
    app.data.select(&app.core, &program_path(id));
}

/// A 1x1 red RGBA PNG, the picked file's bytes.
pub(crate) const ONE_PIXEL_PNG: [u8; 70] = [
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 0,
    5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

/// Declare variable `name` in the macro `farm`.
pub(crate) fn commit_variable(app: &mut SqyreApp, farm: EntityId<kind::Macro>, name: &str) {
    let library = app.core.library.handle.library();
    let macro_ = library.target::<kind::Macro>(farm).expect("Farm");
    let at = InMacro {
        macro_,
        name: EntityName::<kind::Variable>::new(name),
    };
    let op = Op::create::<VariableDecl>(at, VariableDecl::default());
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
}

/// Create item `name` in `program` through the door and select its id.
pub(crate) fn commit_item(
    app: &mut SqyreApp,
    program_id: EntityId<kind::Program>,
    name: &str,
) -> EntityId<kind::Item> {
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let op = Op::create::<Item>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Item>::new(name),
        },
        Item::default(),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("program");
    let id = program
        .items
        .entries()
        .find(|(_, n, _)| n.as_str() == name)
        .map(|(id, _, _)| id)
        .expect("item created");
    id
}

/// Give `item` a variant `name` holding `bytes`, through the door.
pub(crate) fn commit_variant(
    app: &mut SqyreApp,
    item_id: EntityId<kind::Item>,
    name: &str,
    bytes: &[u8],
) {
    use sqyre_persist::PngImage;
    let item_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Item>(item_id)
        .expect("item target");
    let op = Op::create::<PngImage>(
        InItem {
            item: item_target,
            name: EntityName::<kind::Variant>::new(name),
            overwrite: false,
        },
        PngImage::png(bytes.to_vec()),
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
}

/// Create mask `name` with `mask` in `program` through the door.
pub(crate) fn commit_mask(
    app: &mut SqyreApp,
    program_id: EntityId<kind::Program>,
    name: &str,
    mask: Mask,
) -> EntityId<kind::Mask> {
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let op = Op::create::<Mask>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Mask>::new(name),
        },
        mask,
    );
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("program");
    let id = program
        .masks
        .entries()
        .find(|(_, n, _)| n.as_str() == name)
        .map(|(id, _, _)| id)
        .expect("mask created");
    id
}

/// Game with point Close and a 1x1 search area Tiny in one
/// bucket, and atlas Grid already holding Close.
pub(crate) fn commit_atlas_game(
    app: &mut SqyreApp,
) -> (
    EntityId<kind::Program>,
    Resolution,
    EntityId<kind::Point>,
    EntityId<kind::SearchArea>,
) {
    let program_id = commit_program(app, "Game");
    let resolution = Resolution::new(
        std::num::NonZeroU32::new(800).expect("800"),
        std::num::NonZeroU32::new(600).expect("600"),
    );
    let program_target = app
        .core
        .library
        .handle
        .library()
        .target::<kind::Program>(program_id)
        .expect("program target");
    let point_op = Op::create::<Point>(
        InProgram {
            program: program_target,
            at: resolution,
            name: EntityName::<kind::Point>::new("Close"),
        },
        Point::default(),
    );
    assert!(app.core.commit(vec![point_op], &Path::root()));
    let tiny = SearchArea {
        left_x: sqyre_domain::ScalarValue::Int(0),
        top_y: sqyre_domain::ScalarValue::Int(0),
        right_x: sqyre_domain::ScalarValue::Int(1),
        bottom_y: sqyre_domain::ScalarValue::Int(1),
        ..SearchArea::default()
    };
    let area_op = Op::create::<SearchArea>(
        InProgram {
            program: program_target,
            at: resolution,
            name: EntityName::<kind::SearchArea>::new("Tiny"),
        },
        tiny,
    );
    assert!(app.core.commit(vec![area_op], &Path::root()));
    let atlas_op = Op::create::<Atlas>(
        InProgram {
            program: program_target,
            at: (),
            name: EntityName::<kind::Atlas>::new("Grid"),
        },
        Atlas {
            members: vec![sqyre_domain::AtlasMember {
                target: sqyre_domain::AtlasTarget::Point(EntityName::<kind::Point>::new("Close")),
                enabled: true,
            }],
        },
    );
    assert!(app.core.commit(vec![atlas_op], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library().clone();
    let (_, program) = library.programs().by_id(program_id).expect("Game");
    let bucket = program
        .coordinates
        .get(&resolution)
        .expect("the recorded bucket");
    let point_id = bucket.points.id(&NameKey::of("Close")).expect("Close id");
    let tiny_id = bucket
        .search_areas
        .id(&NameKey::of("Tiny"))
        .expect("Tiny id");
    (program_id, resolution, point_id, tiny_id)
}

/// The problems reported exactly at `path`, as messages.
pub(crate) fn problems_at(app: &SqyreApp, path: &Path) -> Vec<String> {
    app.core
        .report
        .problems
        .lock()
        .at(path)
        .map(|problem| problem.message.clone())
        .collect()
}

/// Make every save fail until the guard drops, by standing a directory
/// where the library's file is written.
pub(crate) struct RefusedSaves {
    file: std::path::PathBuf,
    aside: std::path::PathBuf,
}

pub(crate) fn refuse_saves(app: &SqyreApp) -> RefusedSaves {
    let file = app.core.library.data_dir.db_file();
    let aside = file.with_extension("aside");
    std::fs::rename(&file, &aside).expect("set the library file aside");
    std::fs::create_dir(&file).expect("stand a directory in its place");
    RefusedSaves { file, aside }
}

impl Drop for RefusedSaves {
    fn drop(&mut self) {
        std::fs::remove_dir(&self.file).expect("take the directory away");
        std::fs::rename(&self.aside, &self.file).expect("put the library file back");
    }
}

/// Save the edited draft at `path` while saves fail, then again once
/// they work. `state` is whether the form is dirty and whether its draft
/// still holds the edit.
pub(crate) fn assert_refused_save_keeps_edits(
    app: &mut SqyreApp,
    path: &Path,
    state: impl Fn(&SqyreApp) -> (bool, bool),
) {
    let save = || vec![Intent::Run(path.clone(), Command::Save)];
    assert_eq!(state(app), (true, true), "edited before the save");
    let refused = refuse_saves(app);
    app.apply(save());
    app.poll();
    assert_eq!(state(app), (true, true), "a refused save keeps the edit");
    assert_eq!(problems_at(app, path).len(), 1, "and says why");
    drop(refused);
    app.apply(save());
    app.poll();
    assert_eq!(state(app), (false, true), "saving again lands it");
    assert!(problems_at(app, path).is_empty(), "and clears the problem");
}

/// The first macro's id.
pub(crate) fn first_macro(app: &SqyreApp) -> EntityId<kind::Macro> {
    let macros = app.core.library.handle.library().macros();
    let (id, _, _) = macros.entries().next().expect("a macro");
    id
}

/// The id of the macro named `name`.
pub(crate) fn macro_named(app: &SqyreApp, name: &str) -> EntityId<kind::Macro> {
    let macros = app.core.library.handle.library().macros();
    macros.id(&NameKey::of(name)).expect(name)
}

/// The id of the program named `name`.
pub(crate) fn program_named(app: &SqyreApp, name: &str) -> EntityId<kind::Program> {
    let programs = app.core.library.handle.library().programs();
    programs.id(&NameKey::of(name)).expect(name)
}

/// The names of the macros that load.
pub(crate) fn macro_names(app: &SqyreApp) -> Vec<String> {
    let macros = app.core.library.handle.library().macros().iter();
    macros.map(|(name, _)| name.as_str().to_string()).collect()
}

/// The macro list's rows.
pub(crate) fn macro_rows(app: &mut SqyreApp) -> &[MacroListRow] {
    macros_view(app).list.macros
}

/// The Data Editor's own parts as they show, to read and edit through.
pub(crate) fn data_view(app: &mut SqyreApp) -> data::Shown<'_> {
    let library = app.core.library.handle.library();
    app.data.view(library)
}

/// The Data Editor's open form.
pub(crate) fn data_draft(app: &mut SqyreApp) -> &mut DataDraft {
    data_view(app).form.draft.expect("the form")
}

/// Change what the Data Editor's open form edits.
pub(crate) fn edit_data(app: &mut SqyreApp, edit: impl FnOnce(&mut DataDraft)) {
    edit(data_draft(app));
    let gate = app.gate();
    app.data.control_edited(&mut app.core, &gate, &Path::root());
}

/// The Macros page's own parts as they show, to read and edit through.
pub(crate) fn macros_view(app: &mut SqyreApp) -> Shown<'_> {
    let gate = app.gate();
    app.macros.view(
        &app.core.platform,
        &app.core.settings.value.ui,
        &mut app.core.library.live_filters,
        &gate,
    )
}

/// Rename the macro `id` as its row's menu does: the row is a field then.
pub(crate) fn open_rename(app: &mut SqyreApp, id: EntityId<kind::Macro>) {
    app.apply(vec![Intent::Run(Path::macro_(id), Command::Rename)]);
    assert_eq!(
        app.macros.renamed(),
        Some(ListName::Macro(id)),
        "its row is a name field"
    );
}

/// The name typed in the list row of the macro being renamed.
pub(crate) fn typed_name(app: &mut SqyreApp) -> &mut String {
    &mut macros_view(app).list.renaming.text
}

/// Add an action of `action_type` as the toolbar's picker does.
pub(crate) fn insert_action(app: &mut SqyreApp, action_type: ActionType) {
    let action = new_action(&app.core, action_type);
    app.macros
        .insert_action(&mut app.core, &Path::root(), action);
}

/// The selected action as its open form has it.
pub(crate) fn form_action(app: &SqyreApp) -> &Action {
    app.macros.edited_action().expect("the action's form")
}

/// Change the selected action in its open form.
pub(crate) fn edit_action(app: &mut SqyreApp, edit: impl FnOnce(&mut Action)) {
    form_action(app);
    app.macros.edit_action(|action| {
        edit(action);
        true
    });
}

/// Change the selected macro's settings in their form.
pub(crate) fn edit_macro_settings(app: &mut SqyreApp, edit: impl FnOnce(&mut MacroMeta)) {
    edit(&mut macros_view(app).meta.expect("the settings").value);
    let field = macro_settings_path()
        .child(Segment::Named("Tags"))
        .child(Segment::Field("tags"));
    assert!(app.macros.edited(&mut app.core, &field));
}

/// Change the global delay in the YAML Builder's text.
pub(crate) fn edit_yaml(app: &mut SqyreApp) {
    let text = macros_view(app).yaml.text;
    *text = text.replace("globaldelay: 0", "globaldelay: 7");
    assert!(app.macros.is_unsaved(MacroEdits::Yaml));
}

/// Commit a global delay for macro `id`, as though from elsewhere.
pub(crate) fn set_global_delay(app: &mut SqyreApp, id: EntityId<kind::Macro>, delay: i32) {
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Macro>(id).expect("the macro");
    let mut draft = library.draft::<MacroMeta>(target).expect("its settings");
    draft.value.global_delay = delay;
    assert!(app.core.commit(vec![Op::update(draft)], &Path::root()));
    app.refresh_if_changed();
    app.sync_forms();
}

/// The Settings page as it shows, to read and edit through.
pub(crate) fn settings_view(app: &mut SqyreApp) -> SettingsPageView<'_> {
    let gate = app.gate();
    let data_tools = app.backup.view(&app.core, &gate);
    let update = app.update.view(&app.core, &gate);
    let parts = app.parts.view(&app.gate());
    let store = &mut app.core.settings;
    app.settings.view(store, data_tools, update, parts)
}

/// Open the palette and type `query` into its search. What it lists.
pub(crate) fn search_palette(app: &mut SqyreApp, query: &str) -> Vec<sqyre_ui::PaletteRowView> {
    use crate::view::overlays::palette_path;
    app.open_path(&palette_path());
    *app.palette.view().expect("open").query = query.to_string();
    let search = palette_path().child(sqyre_ui::Segment::Field("search"));
    app.apply(vec![Intent::Edited(search)]);
    app.palette.view().expect("open").rows.to_vec()
}

/// Answer the question about unsaved edits, as its buttons do.
pub(crate) fn answer(app: &mut SqyreApp, answer: crate::unsaved::Answer) {
    use crate::unsaved::Answer;
    use crate::view::overlays::unsaved_path;
    use sqyre_ui::Segment;
    let button = |field| Intent::Edited(unsaved_path().child(Segment::Field(field)));
    app.apply(vec![match answer {
        Answer::Save => button("unsaved-save"),
        Answer::Discard => button("unsaved-discard"),
        Answer::Cancel => Intent::Close(unsaved_path()),
    }]);
}

/// Make an overlay button of `program`, with the look a new one has, for
/// the macro `name`.
pub(crate) fn commit_overlay_button(
    app: &mut SqyreApp,
    program: EntityId<kind::Program>,
    name: &str,
) -> EntityId<kind::OverlayButton> {
    let library = app.core.library.handle.library();
    let into = InProgram {
        program: library
            .target::<kind::Program>(program)
            .expect("program target"),
        at: (),
        name: EntityName::new(name),
    };
    let button = Op::create::<OverlayButton>(into, OverlayButton::default());
    assert!(app.core.commit(vec![button], &Path::root()));
    app.refresh_derived();
    let library = app.core.library.handle.library();
    let (_, held) = library.programs().by_id(program).expect("program");
    let id = held.overlay_buttons.id(&NameKey::of(name));
    id.expect("button created")
}
