//! Which area each known edit reaches: by the page, the Macros page's middle
//! view, an open reference picker, and the path of what was edited.

use std::sync::Arc;

use sqyre_domain::{
    kind, Action, ActionKind, ActionType, EntityId, EntityName, Key, MacroMeta, Mask, NameKey,
    OverlayButton, TagName, VariableDecl,
};
use sqyre_persist::{InMacro, InProgram, InTree, Op};
use sqyre_ports::test_support::{window, ListedWindows, RecordingRevealer};
use sqyre_ports::{ActionLogger as _, BackendCause, DesktopRect, LogEntry, LogFind, Release};
use sqyre_ui::{Intent, Path, Segment, ZoomPress};

use crate::confirms::PendingRename;
use crate::data::draft::DataDraft;
use crate::data::tools::{match_check_path, screen_cap_path};
use crate::data::DataEdits;
use crate::forms::ACTION_FORM;
use crate::macros::key_record::{KeyField, KeyForm};
use crate::macros::MacroEdits;
use crate::test_support::{
    app_with_macro, commit_atlas_game, commit_item, commit_mask, commit_variant, data_draft,
    data_view, macro_named, macros_view, pretend_run, ref_picker_open, settings_view, tagged_macro,
    wait_for, ONE_PIXEL_PNG,
};
use crate::unsaved::{Edits, Then};
use crate::view::data::{running_program_path, window_picker_path, DataSelection};
use crate::view::macros::{macro_settings_path, MacroCenterKind, MacroListRow, TreePopup};
use crate::view::overlays::{
    chooser_path, key_recorder_path, palette_path, replace_path, restore_path, run_prompt_path,
    stale_yaml_path, unsaved_path, zoom_field,
};
use crate::view::settings::{DefaultFormView, SettingsSection};
use crate::view::PageKind;
use crate::SqyreApp;

/// What shows while an edit arrives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum On {
    Tree,
    /// The tree, with a field's picker in place of the action's form.
    TreePicker,
    Variables,
    Yaml,
    Ai,
    Data,
    Settings,
    /// An action default, with a field's picker in place of its form.
    SettingsPicker,
}

const EVERYWHERE: &[On] = &[
    On::Tree,
    On::TreePicker,
    On::Variables,
    On::Yaml,
    On::Ai,
    On::Data,
    On::Settings,
    On::SettingsPicker,
];
const MACROS: &[On] = &[On::Tree, On::TreePicker, On::Variables, On::Yaml, On::Ai];
const DATA: &[On] = &[On::Data];
const SETTINGS: &[On] = &[On::Settings, On::SettingsPicker];

/// What an edit can be seen to have reached.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Area {
    ActionDefaults,
    ActionForm,
    AiBuilder,
    Atlas,
    Backups,
    DataForm,
    DeletePrompt,
    EntityList,
    FirstStart,
    HotkeyTags,
    ImagePicker,
    KeyRecorder,
    Library,
    Logs,
    MacroList,
    MacroSettings,
    MatchCheck,
    Page,
    Palette,
    PanicKey,
    Permissions,
    ProgramList,
    Recording,
    ReplacePrompt,
    Revealer,
    Run,
    ScreenCap,
    ScreenPicker,
    SettingsSections,
    UnsavedQuestion,
    Updates,
    VariableForm,
    WindowLook,
    WindowPicker,
    YamlQuestion,
}

/// The entities the edits are of.
struct Ids {
    farm: EntityId<kind::Macro>,
    find: EntityId<kind::Action>,
    wait: EntityId<kind::Action>,
    call: EntityId<kind::Action>,
    count: EntityId<kind::Variable>,
    game: EntityId<kind::Program>,
    tiny: DataSelection,
    item: DataSelection,
    mask: DataSelection,
    atlas: DataSelection,
    button: DataSelection,
    revealer: Arc<RecordingRevealer>,
}

/// One known edit: what is there before it, its path, and what it reaches
/// where. Where nothing is named it changes nothing.
struct Edit {
    name: &'static str,
    before: fn(&mut SqyreApp, &Ids),
    path: fn(&Ids) -> Path,
    reaches: &'static [(&'static [On], &'static [Area])],
}

fn field(name: &'static str) -> Path {
    Path::root().child(Segment::Field(name))
}

fn under(path: Path, segments: &[Segment]) -> Path {
    segments.iter().fold(path, |at, segment| at.child(*segment))
}

/// A field of the action's or the action default's form.
fn form(segments: &[Segment]) -> Path {
    under(under(Path::root(), ACTION_FORM), segments)
}

/// A field of the macro's settings popup for its hotkey.
fn hotkey(segments: &[Segment]) -> Path {
    let field = [Segment::Named("Trigger"), Segment::Field("hotkey")];
    under(under(macro_settings_path(), &field), segments)
}

/// A field of the Data Editor's form.
fn data_form(segments: &[Segment]) -> Path {
    under(form(&[]), segments)
}

fn logs(ids: &Ids, segments: &[Segment]) -> Path {
    let window = Path::action(ids.find).child(Segment::Named("logs"));
    under(window, segments)
}

fn program(app: &SqyreApp, id: EntityId<kind::Program>) -> &sqyre_domain::Program {
    let library = app.core.library.handle.library();
    library.programs().by_id(id).expect("Game").1
}

fn commit(app: &mut SqyreApp, op: Op) {
    assert!(app.core.commit(vec![op], &Path::root()));
    app.refresh_derived();
}

/// Farm with an Image Search, a Wait and a Run Macro, Mine on its hotkey, and Game
/// with one of each kind of entity.
fn stocked_app() -> (SqyreApp, Ids, tempfile::TempDir) {
    let (mut app, dir, farm, find) = app_with_macro();
    tagged_macro(&mut app, "Mine", &["Dig"]);
    let library = app.core.library.handle.library();
    let hotkeys = [farm, macro_named(&app, "Mine")].map(|id| {
        let target = library.target::<kind::Macro>(id).expect("the macro");
        let mut draft = library.draft::<MacroMeta>(target).expect("its settings");
        draft.value.hotkey = vec![Key::F1];
        Op::update(draft)
    });
    assert!(app.core.commit(hotkeys.into(), &Path::root()));
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Macro>(farm).expect("Farm");
    let declared = InMacro {
        macro_: target,
        name: EntityName::<kind::Variable>::new("count"),
    };
    let after = library.macros().by_id(farm).expect("Farm").1.root.id;
    let place = InTree {
        parent: sqyre_domain::TreeNodeRef::Action(after),
        slot: sqyre_domain::InsertSlot::Last,
    };
    let call = ActionKind::RunMacro(sqyre_domain::RunMacro::default());
    let wait = ActionKind::Wait(sqyre_domain::Wait::default());
    let made = [wait, call].map(|kind| Op::create::<Action>(place, Action::new(kind)));
    assert!(app.core.commit(made.into(), &Path::root()));
    commit(
        &mut app,
        Op::create::<VariableDecl>(declared, VariableDecl::default()),
    );
    let farm_macro = |app: &SqyreApp| {
        let library = app.core.library.handle.library();
        library.macros().by_id(farm).expect("Farm").1.clone()
    };
    let count = farm_macro(&app)
        .variable_decls
        .id(&NameKey::of("count"))
        .expect("count");
    let [.., wait, call] = macros_view(&mut app).rows else {
        panic!("the actions added last");
    };
    let (wait, call) = (wait.node.owner(), call.node.owner());

    let (game, _, _, tiny) = commit_atlas_game(&mut app);
    let item = commit_item(&mut app, game, "Bag");
    commit_variant(&mut app, item, "Original", &ONE_PIXEL_PNG);
    let mask = commit_mask(&mut app, game, "Round", Mask::default());
    let at = InProgram {
        program: app
            .core
            .library
            .handle
            .library()
            .target(game)
            .expect("Game"),
        at: (),
        name: EntityName::new("Farm"),
    };
    commit(
        &mut app,
        Op::create::<OverlayButton>(at, OverlayButton::default()),
    );
    let held = program(&app, game);
    let atlas = held.atlases.id(&NameKey::of("Grid")).expect("Grid");
    let button = held.overlay_buttons.id(&NameKey::of("Farm")).expect("Farm");
    let revealer = Arc::new(RecordingRevealer::new());
    app.core.platform.adapters.revealer = revealer.clone();
    app.core.platform.adapters.windows = Arc::new(ListedWindows::new(vec![
        window("Alpha Fish", "alpha", "/games/alpha"),
        window("Zeta Farm", "zeta", "/games/zeta"),
    ]));
    let ids = Ids {
        farm,
        find,
        wait,
        call,
        count,
        game,
        tiny: DataSelection::SearchArea(tiny),
        item: DataSelection::Item(item),
        mask: DataSelection::Mask(mask),
        atlas: DataSelection::Atlas(atlas),
        button: DataSelection::OverlayButton(button),
        revealer,
    };
    (app, ids, dir)
}

/// The Run Macro form's field that is chosen in a picker.
const PICKED_IN: Segment = Segment::Field("macroname");

fn go(app: &mut SqyreApp, ids: &Ids, on: On) {
    let mut to = |path: Path| {
        app.select(&path);
        app.sync_forms();
    };
    let default = |of: ActionType| {
        let section = SettingsSection::ActionDefaults.path();
        section.child(Segment::Named(of.label()))
    };
    match on {
        On::Tree => to(MacroCenterKind::Tree.path()),
        On::TreePicker => {
            to(MacroCenterKind::Tree.path());
            to(Path::action(ids.call));
        }
        On::Variables => {
            to(MacroCenterKind::Variables.path());
            to(crate::view::macros::variable_path(ids.count));
        }
        On::Yaml => to(MacroCenterKind::YamlBuilder.path()),
        On::Ai => to(MacroCenterKind::AiBuilder.path()),
        On::Data => {
            to(PageKind::Data.path());
            to(crate::view::data::program_path(ids.game));
        }
        On::Settings | On::SettingsPicker => {
            to(PageKind::Settings.path());
            to(SettingsSection::ActionDefaults.path());
            to(default(if on == On::Settings {
                ActionType::ImageSearch
            } else {
                ActionType::RunMacro
            }));
        }
    }
    let picks = matches!(on, On::TreePicker | On::SettingsPicker);
    if picks {
        app.open_path(&form(&[PICKED_IN]));
    }
    assert_eq!(ref_picker_open(app), picks, "{on:?}");
}

/// What can be seen of every area.
fn seen(app: &mut SqyreApp, ids: &Ids) -> Vec<(Area, String)> {
    let library = app.core.library.generation;
    app.logs.sync(&app.core);
    let settings = &app.core.settings.value;
    let runtime = format!("{:?}", settings.runtime.action_defaults);
    let panic_key = format!("{:?}", settings.runtime.panic_key);
    let hotkey_tags = format!("{:?}", settings.runtime.hotkey_tag_filters);
    let ui = &settings.ui;
    let look = format!(
        "{} {} {}",
        ui.ui_scale, ui.left_panel_open, ui.right_panel_open
    );
    let log = app.core.platform.shared.log.entries_for(ids.find).len();
    let problems: Vec<String> = {
        let problems = app.core.report.problems.lock();
        problems.iter().map(|p| p.message.clone()).collect()
    };
    let said = |text: &str| problems.iter().filter(|said| said.contains(text)).count();
    let (stale, refused) = (said(STALE), said("Stop the run to record"));
    let recording = app.core.platform.bridges.recording.is_armed();
    let form = app.macros.edited_action();
    let edited = app.data.edited().map(|draft| match draft {
        DataDraft::Program(open) => open.draft.value.process_path.clone(),
        other => other.noun().to_string(),
    });
    let mut seen = vec![
        (Area::Library, library.to_string()),
        (Area::PanicKey, panic_key),
        (Area::HotkeyTags, hotkey_tags),
        (Area::WindowLook, look),
        (Area::ActionDefaults, runtime),
        (Area::ActionForm, format!("{form:?} {stale}")),
        (Area::Recording, format!("{recording} {refused}")),
        (Area::Page, format!("{:?}", app.page.path())),
        (
            Area::Revealer,
            format!("{:?}", ids.revealer.revealed().len()),
        ),
        (Area::KeyRecorder, format!("{}", app.macros.records_key())),
        (
            Area::ScreenPicker,
            format!("{}", app.macros.picks_on_screen()),
        ),
        (
            Area::YamlQuestion,
            format!("{}", app.macros.asks_which_yaml()),
        ),
        (
            Area::ReplacePrompt,
            format!("{}", app.pending_replace.is_some()),
        ),
        (
            Area::DeletePrompt,
            format!("{}", app.pending_delete.is_some()),
        ),
        (Area::UnsavedQuestion, format!("{}", app.leaving.is_some())),
        (
            Area::FirstStart,
            format!("{}", app.startup.intro().is_some()),
        ),
        (
            Area::MacroSettings,
            format!("{}", app.macros.is_unsaved(MacroEdits::Settings)),
        ),
        (
            Area::VariableForm,
            format!("{}", app.macros.is_unsaved(MacroEdits::Variable)),
        ),
        (
            Area::DataForm,
            format!("{} {edited:?}", app.data.is_unsaved(DataEdits::Form)),
        ),
    ];
    let palette = app.palette.view().map(|palette| palette.rows.len());
    seen.push((Area::Palette, format!("{palette:?}")));
    let (running, prompts) = (app.run.is_running(), &app.core.platform.prompts);
    let chooser = app.run.view(prompts).chooser_rows.map(<[_]>::len);
    seen.push((Area::Run, format!("{running} {chooser:?}")));
    let shown = app
        .logs
        .view()
        .map(|(_, view)| format!("{:?} {:?}", view.rows, view.expanded_image));
    seen.push((Area::Logs, format!("{log} {shown:?}")));
    let page = macros_view(app);
    let listed = page.list.macros;
    let closed = |row: &&MacroListRow| {
        matches!(
            row,
            MacroListRow::Group {
                collapsed: true,
                ..
            }
        )
    };
    let closed = listed.iter().filter(closed).count();
    seen.push((Area::MacroList, format!("{} {closed}", listed.len())));
    seen.push((Area::AiBuilder, page.ai.prompt.len().to_string()));
    let page = settings_view(app);
    let probing = page.permissions.as_ref().map(|shown| shown.probing);
    let (tools, update) = (&page.data_tools, &page.update);
    let backups = (tools.busy, tools.folder_chosen);
    let sections = (page.sections.len(), page.selected as usize);
    let status = update.status.clone();
    seen.push((Area::SettingsSections, format!("{sections:?}")));
    seen.push((Area::Permissions, format!("{probing:?}")));
    let archive = app.backup.opened().is_some();
    seen.push((Area::Backups, format!("{backups:?} {archive}")));
    let notice = app.update.notice().is_some();
    let restarts = app.update.after_quit().lock().is_some();
    seen.push((Area::Updates, format!("{status} {notice} {restarts}")));
    let page = data_view(app);
    let windows = page.running.picker.map(|picker| picker.rows.len());
    seen.push((
        Area::ProgramList,
        page.lists.programs.programs.len().to_string(),
    ));
    seen.push((Area::EntityList, page.lists.entities.len().to_string()));
    seen.push((Area::ImagePicker, page.picking_image.to_string()));
    seen.push((Area::WindowPicker, format!("{windows:?}")));
    seen.push((Area::Atlas, format!("{:?}", page.atlas.members.len())));
    let cap = &page.tools.cap;
    seen.push((Area::ScreenCap, format!("{} {}", cap.name, cap.said)));
    let check = &page.tools.check;
    seen.push((Area::MatchCheck, check.paused.to_string()));
    seen
}

fn nothing(_: &mut SqyreApp, _: &Ids) {}

/// Type `text` into the palette's search.
fn open_palette(app: &mut SqyreApp, text: &str) {
    app.open_path(&palette_path());
    *app.palette.view().expect("open").query = text.to_string();
}

/// Search the palette for the one entry that shows Settings.
fn open_settings_in_palette(app: &mut SqyreApp, _: &Ids) {
    open_palette(app, "open settings");
    app.edited(&palette_path().child(Segment::Field("search")));
}

fn open_chooser(app: &mut SqyreApp, _: &Ids) {
    app.run.fired_sink()(vec![EntityName::new("Farm"), EntityName::new("Mine")]);
    app.drain_fired();
}

/// Follow a log of two sections, a picture and a find.
fn open_logs(app: &mut SqyreApp, ids: &Ids) {
    let log = &app.core.platform.shared.log;
    let find = LogFind {
        label: "Find #1".into(),
        detail: None,
        screen: DesktopRect::new(10, 20, 30, 40),
        context: None,
    };
    log.log(ids.find, LogEntry::Section("Attempt 1".into()));
    log.log(
        ids.find,
        LogEntry::Finds {
            text: "found:".into(),
            finds: vec![find],
        },
    );
    app.open_path(&logs(ids, &[]));
}

/// Ask about edits nobody made, with nothing to do after.
fn ask_unsaved(app: &mut SqyreApp, _: &Ids) {
    let lost = vec![Edits::Data(DataEdits::VariantName)];
    assert!(app.ask_first(lost, Then::Do(Intent::SelectActions(Vec::new()))));
}

fn ask_yaml(app: &mut SqyreApp, _: &Ids) {
    app.macros.ask_which_yaml();
}

fn ask_replace(app: &mut SqyreApp, ids: &Ids) {
    let rename = PendingRename::Macro {
        id: ids.farm,
        to: EntityName::new("Mine"),
    };
    app.request_replace(rename, Path::macro_(ids.farm));
}

fn ask_restore(app: &mut SqyreApp, _: &Ids) {
    let backups = sqyre_persist::Backups::new(&app.core.library.data_dir, "");
    let made = backups.create(std::time::SystemTime::now());
    let archive = made.expect("a backup");
    let backup = backups.open(&archive).expect("it opens");
    app.backup
        .ask_restore(crate::backups::OpenedArchive { archive, backup });
}

struct Newer;

impl Release for Newer {
    fn version(&self) -> &str {
        "99.0.0"
    }

    fn changelog(&self) -> &str {
        ""
    }

    fn install(&self) -> Result<std::path::PathBuf, BackendCause> {
        Ok("/opt/sqyre".into())
    }
}

struct Feed;

impl sqyre_ports::Updates for Feed {
    fn unavailable(&self) -> Option<String> {
        None
    }

    fn check(&self, _: bool) -> Result<Option<Arc<dyn Release>>, BackendCause> {
        Ok(Some(Arc::new(Newer)))
    }
}

fn updates(app: &mut SqyreApp, _: &Ids) {
    app.core.platform.adapters.updates = Some(Arc::new(Feed));
}

fn find_update(app: &mut SqyreApp, ids: &Ids) {
    updates(app, ids);
    app.edited(&field("update-check"));
    wait_for(app, "the check", |app| {
        app.update
            .poll(&mut app.core, std::time::SystemTime::UNIX_EPOCH);
        app.update.notice().is_some()
    });
}

fn install_update(app: &mut SqyreApp, ids: &Ids) {
    find_update(app, ids);
    app.edited(&field("update-install"));
    wait_for(app, "the install", |app| {
        app.update
            .poll(&mut app.core, std::time::SystemTime::UNIX_EPOCH);
        settings_view(app).update.can_restart
    });
}

fn show_wait(app: &mut SqyreApp, ids: &Ids) {
    app.macros.select_actions(vec![ids.wait]);
    app.sync_forms();
}

fn open_hotkey_popup(app: &mut SqyreApp, _: &Ids) {
    app.macros.open_popup(TreePopup::Hotkey);
    app.sync_forms();
}

fn record_hotkey(app: &mut SqyreApp, _: &Ids) {
    app.begin_key_record(KeyField {
        form: KeyForm::Settings,
        segments: vec![Segment::Field("hotkey")],
        single: false,
    });
}

fn edit_hotkey_popup(app: &mut SqyreApp, ids: &Ids) {
    open_hotkey_popup(app, ids);
    if let Some(settings) = macros_view(app).meta {
        settings.value.hotkey = vec![Key::F2];
    }
}

/// Change the open form as its fields do, unmeasured.
fn change_form(app: &mut SqyreApp, ids: &Ids) {
    stale_form(app, ids);
    if let Some(DefaultFormView::Fields { action, .. }) = settings_view(app).default_form {
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.tolerance = 0.5;
        }
    }
}

/// Have a default that is not blank, in its open form too.
fn keep_default(app: &mut SqyreApp, ids: &Ids) {
    change_form(app, ids);
    app.edited(&form(&[Segment::Field("tolerance")]));
}

fn change_variable(app: &mut SqyreApp, _: &Ids) {
    if let Some(draft) = macros_view(app).variable_form.draft {
        draft.value.initial_value = "7".into();
    }
}

fn collapse_groups(app: &mut SqyreApp, _: &Ids) {
    let list = macros_view(app).list;
    list.collapsed
        .extend(list.macros.iter().filter_map(|row| match row {
            MacroListRow::Group { key, .. } => Some(key.clone()),
            MacroListRow::Macro { .. } | MacroListRow::Broken { .. } => None,
        }));
}

fn paste_reply(app: &mut SqyreApp, _: &Ids) {
    let reply = sqyre_serialize::encode_macro_document(
        &EntityName::<kind::Macro>::new("Reply"),
        &sqyre_domain::Macro::with_meta(MacroMeta::default()),
    );
    *macros_view(app).ai.import = reply.expect("encode");
}

/// Probe what Sqyre may do here, to the end.
fn probe_permissions(app: &mut SqyreApp, _: &Ids) {
    let section = SettingsSection::Permissions.path();
    app.settings.select(&app.core.platform, &section);
    wait_for(app, "the probe", |app| {
        app.settings.poll(&app.core.platform);
        let shown = settings_view(app).permissions;
        shown.is_some_and(|shown| !shown.probing)
    });
}

fn empty_atlas(app: &mut SqyreApp, ids: &Ids) {
    select_in_data(app, ids, ids.atlas);
    if app.page == PageKind::Data {
        if let DataDraft::Atlas(open) = data_draft(app) {
            open.draft.value.members.clear();
        }
    }
}

/// Something said about a form that its next edit takes back.
const STALE: &str = "stale form";

fn stale_form(app: &mut SqyreApp, ids: &Ids) {
    for form in [ids.find, ids.call] {
        app.core.report.error(Path::action(form), STALE);
    }
}

fn select_in_data(app: &mut SqyreApp, ids: &Ids, entity: DataSelection) {
    app.data.select(&app.core, &entity.path(ids.game));
    app.sync_forms();
}

/// Search for `none` in every list there is.
fn search_everywhere(app: &mut SqyreApp, _: &Ids) {
    *macros_view(app).list.query = "none".into();
    *settings_view(app).query = "sound volume".into();
    let page = data_view(app);
    *page.lists.programs.query = "none".into();
    *page.lists.query = "none".into();
}

fn list_windows(app: &mut SqyreApp, ids: &Ids) {
    app.open_path(&window_picker_path(ids.game));
    if app.data.picks_window_for().is_some() {
        wait_for(app, "the windows", |app| {
            let showing = app.showing(PageKind::Data);
            app.data.poll(&mut app.core, showing);
            let picker = data_view(app).running.picker;
            picker.is_some_and(|picker| picker.rows.len() == 2)
        });
        *data_view(app).running.picker.expect("open").query = "zeta".into();
    }
}

fn bind_game(app: &mut SqyreApp, _: &Ids) {
    if app.page == PageKind::Data {
        if let DataDraft::Program(open) = data_draft(app) {
            open.draft.value.process_path = "/games/zeta".into();
        }
    }
}

fn take_shot(app: &mut SqyreApp, ids: &Ids) {
    select_in_data(app, ids, ids.tiny);
    app.edited(&screen_cap_path().child(Segment::Field("take")));
    wait_for(app, "the picture", |app| {
        let showing = app.showing(PageKind::Data);
        app.data.poll(&mut app.core, showing);
        data_view(app).tools.cap.shot.is_some()
    });
}

/// Every known edit but two kinds: a Permissions button that would act on the
/// desktop, and Screen Cap's Save, of which only its job tells.
const EDITS: &[Edit] = &[
    Edit {
        name: "the palette's search",
        before: |app, _| open_palette(app, "none"),
        path: |_| palette_path().child(Segment::Field("search")),
        reaches: &[(EVERYWHERE, &[Area::Palette])],
    },
    Edit {
        name: "a pick in the palette",
        before: open_settings_in_palette,
        path: |_| palette_path().child(Segment::Index(0)),
        reaches: &[
            (
                &[
                    On::Tree,
                    On::TreePicker,
                    On::Variables,
                    On::Yaml,
                    On::Ai,
                    On::Data,
                ],
                &[Area::Page, Area::Palette],
            ),
            (SETTINGS, &[Area::Palette]),
        ],
    },
    Edit {
        name: "a pick in the chooser",
        before: open_chooser,
        path: |_| chooser_path().child(Segment::Index(1)),
        reaches: &[(EVERYWHERE, &[Area::Run])],
    },
    Edit {
        name: "a log's Clear",
        before: open_logs,
        path: |ids| logs(ids, &[Segment::Field("log-clear")]),
        reaches: &[(EVERYWHERE, &[Area::Logs])],
    },
    Edit {
        name: "a log's section",
        before: open_logs,
        path: |ids| logs(ids, &[Segment::Field("log-section"), Segment::Index(0)]),
        reaches: &[(EVERYWHERE, &[Area::Logs])],
    },
    Edit {
        name: "a log's picture",
        before: open_logs,
        path: |ids| logs(ids, &[Segment::Field("log-image"), Segment::Index(0)]),
        reaches: &[(EVERYWHERE, &[Area::Logs])],
    },
    Edit {
        name: "a log's find",
        before: open_logs,
        path: |ids| {
            let find = [Segment::Index(1), Segment::Index(0)];
            logs(ids, &[Segment::Field("log-find"), find[0], find[1]])
        },
        reaches: &[(EVERYWHERE, &[Area::Logs])],
    },
    Edit {
        name: "unsaved edits: Save",
        before: ask_unsaved,
        path: |_| unsaved_path().child(Segment::Field("unsaved-save")),
        reaches: &[(EVERYWHERE, &[Area::UnsavedQuestion])],
    },
    Edit {
        name: "unsaved edits: Discard",
        before: ask_unsaved,
        path: |_| unsaved_path().child(Segment::Field("unsaved-discard")),
        reaches: &[(EVERYWHERE, &[Area::UnsavedQuestion])],
    },
    Edit {
        name: "stale YAML: Overwrite",
        before: ask_yaml,
        path: |_| stale_yaml_path().child(Segment::Field("yaml-overwrite")),
        reaches: &[(EVERYWHERE, &[Area::YamlQuestion])],
    },
    Edit {
        name: "stale YAML: Reload",
        before: ask_yaml,
        path: |_| stale_yaml_path().child(Segment::Field("yaml-reload")),
        reaches: &[(EVERYWHERE, &[Area::YamlQuestion])],
    },
    Edit {
        name: "a taken name: Overwrite",
        before: ask_replace,
        path: |_| replace_path().child(Segment::Field("replace-overwrite")),
        reaches: &[(EVERYWHERE, &[Area::Library, Area::ReplacePrompt])],
    },
    Edit {
        name: "a taken name: Clear",
        before: ask_replace,
        path: |_| replace_path().child(Segment::Field("replace-clear")),
        reaches: &[(EVERYWHERE, &[Area::Library, Area::ReplacePrompt])],
    },
    Edit {
        name: "a backup: Replace all",
        before: ask_restore,
        path: |_| restore_path().child(Segment::Field("restore-overwrite")),
        reaches: &[(
            SETTINGS,
            &[
                Area::Library,
                Area::MacroList,
                Area::Backups,
                Area::ProgramList,
            ],
        )],
    },
    Edit {
        name: "a backup: Merge",
        before: ask_restore,
        path: |_| restore_path().child(Segment::Field("restore-merge")),
        reaches: &[(
            SETTINGS,
            &[
                Area::Library,
                Area::MacroList,
                Area::Backups,
                Area::ProgramList,
            ],
        )],
    },
    Edit {
        name: "a key record: Save",
        before: record_hotkey,
        path: |_| key_recorder_path().child(Segment::Field("key-record-save")),
        reaches: &[(EVERYWHERE, &[Area::KeyRecorder])],
    },
    Edit {
        name: "a key record: Cancel",
        before: record_hotkey,
        path: |_| key_recorder_path().child(Segment::Field("key-record-cancel")),
        reaches: &[(EVERYWHERE, &[Area::KeyRecorder])],
    },
    Edit {
        name: "the first start's Continue",
        before: |app, _| {
            app.startup.ask_intro(&app.core.settings.value);
        },
        path: |_| field("intro-done"),
        reaches: &[(EVERYWHERE, &[Area::FirstStart])],
    },
    Edit {
        name: "Look for updates",
        before: updates,
        path: |_| field("update-check"),
        reaches: &[(EVERYWHERE, &[Area::Updates])],
    },
    Edit {
        name: "an update: Install",
        before: find_update,
        path: |_| field("update-install"),
        reaches: &[(EVERYWHERE, &[Area::Updates])],
    },
    Edit {
        name: "an update: Restart",
        before: install_update,
        path: |_| field("update-restart"),
        reaches: &[(EVERYWHERE, &[Area::Updates])],
    },
    Edit {
        name: "an update: What's new",
        before: find_update,
        path: |_| field("update-notes"),
        reaches: &[
            (
                &[
                    On::Tree,
                    On::TreePicker,
                    On::Variables,
                    On::Yaml,
                    On::Ai,
                    On::Data,
                ],
                &[Area::Page, Area::SettingsSections],
            ),
            (SETTINGS, &[Area::SettingsSections]),
        ],
    },
    Edit {
        name: "an update: Close",
        before: find_update,
        path: |_| field("update-dismiss"),
        reaches: &[(EVERYWHERE, &[Area::Updates])],
    },
    Edit {
        name: "zoom in",
        before: |app, _| app.core.settings.value.ui.ui_scale = 1.5,
        path: |_| field(zoom_field(ZoomPress::In)),
        reaches: &[(EVERYWHERE, &[Area::WindowLook])],
    },
    Edit {
        name: "zoom out",
        before: |app, _| app.core.settings.value.ui.ui_scale = 1.5,
        path: |_| field(zoom_field(ZoomPress::Out)),
        reaches: &[(EVERYWHERE, &[Area::WindowLook])],
    },
    Edit {
        name: "zoom reset",
        before: |app, _| app.core.settings.value.ui.ui_scale = 1.5,
        path: |_| field(zoom_field(ZoomPress::Reset)),
        reaches: &[(EVERYWHERE, &[Area::WindowLook])],
    },
    Edit {
        name: "the left panel's toggle",
        before: nothing,
        path: |_| field("left-panel-toggle"),
        reaches: &[(EVERYWHERE, &[Area::WindowLook])],
    },
    Edit {
        name: "the right panel's toggle",
        before: nothing,
        path: |_| field("right-panel-toggle"),
        reaches: &[(EVERYWHERE, &[Area::WindowLook])],
    },
    Edit {
        name: "an action's Disable",
        before: nothing,
        path: |ids| Path::action(ids.find).child(Segment::Field("toggle-disabled")),
        reaches: &[
            (&[On::Tree, On::Yaml, On::Ai], &[Area::ActionForm]),
            (
                &[
                    On::TreePicker,
                    On::Variables,
                    On::Data,
                    On::Settings,
                    On::SettingsPicker,
                ],
                &[Area::Library],
            ),
        ],
    },
    Edit {
        name: "an action's Add else",
        before: nothing,
        path: |ids| Path::action(ids.find).child(Segment::Field("add-else")),
        reaches: &[
            (&[On::Tree, On::Yaml, On::Ai], &[Area::ActionForm]),
            (
                &[
                    On::TreePicker,
                    On::Variables,
                    On::Data,
                    On::Settings,
                    On::SettingsPicker,
                ],
                &[Area::Library],
            ),
        ],
    },
    Edit {
        name: "an action's Hide else",
        before: |app, ids| app.edited(&Path::action(ids.find).child(Segment::Field("add-else"))),
        path: |ids| Path::action(ids.find).child(Segment::Field("hide-else")),
        reaches: &[
            (&[On::Tree, On::Yaml, On::Ai], &[Area::ActionForm]),
            (
                &[
                    On::TreePicker,
                    On::Variables,
                    On::Data,
                    On::Settings,
                    On::SettingsPicker,
                ],
                &[Area::Library],
            ),
        ],
    },
    Edit {
        name: "Record in the macro's settings",
        before: open_hotkey_popup,
        path: |_| hotkey(&[Segment::Field("record")]),
        reaches: &[(EVERYWHERE, &[Area::KeyRecorder])],
    },
    Edit {
        name: "Record in a form",
        before: show_wait,
        path: |_| form(&[Segment::Field("continuekey"), Segment::Field("record")]),
        reaches: &[(
            &[On::Tree, On::TreePicker, On::Yaml, On::Ai],
            &[Area::KeyRecorder],
        )],
    },
    Edit {
        name: "Pick on screen in a form",
        before: nothing,
        path: |_| form(&[Segment::Field("searcharea"), Segment::Field("pick-screen")]),
        reaches: &[(
            &[On::Tree, On::Yaml, On::Ai, On::Settings],
            &[Area::ScreenPicker],
        )],
    },
    Edit {
        name: "Pick cells in a form",
        before: nothing,
        path: |_| form(&[Segment::Field("searcharea"), Segment::Field("pick-cells")]),
        reaches: &[(
            &[On::Tree, On::Yaml, On::Ai, On::Settings],
            &[Area::ScreenPicker],
        )],
    },
    Edit {
        name: "Pick cells in a run's Prompt",
        before: nothing,
        path: |_| {
            under(
                run_prompt_path(),
                &[Segment::Index(0), Segment::Field("pick-cells")],
            )
        },
        reaches: &[(EVERYWHERE, &[Area::ScreenPicker])],
    },
    Edit {
        name: "a pick in a field's picker",
        before: stale_form,
        path: |_| form(&[PICKED_IN, Segment::Index(1)]),
        reaches: &[
            (
                &[On::Tree, On::TreePicker, On::Yaml, On::Ai],
                &[Area::ActionForm],
            ),
            (&[On::SettingsPicker], &[Area::ActionDefaults]),
        ],
    },
    Edit {
        name: "a field of a form",
        before: change_form,
        path: |_| form(&[Segment::Field("tolerance")]),
        reaches: &[
            (
                &[On::Tree, On::TreePicker, On::Yaml, On::Ai],
                &[Area::ActionForm],
            ),
            (&[On::Settings], &[Area::ActionDefaults]),
        ],
    },
    Edit {
        name: "a default's Reset",
        before: keep_default,
        path: |_| form(&[Segment::Field("default-reset")]),
        reaches: &[(&[On::Settings], &[Area::ActionDefaults])],
    },
    Edit {
        name: "a field of the macro's settings",
        before: edit_hotkey_popup,
        path: |_| hotkey(&[]),
        reaches: &[(MACROS, &[Area::MacroSettings])],
    },
    Edit {
        name: "a field of a variable",
        before: change_variable,
        path: |_| form(&[Segment::Field("initialvalue")]),
        reaches: &[(&[On::Variables], &[Area::VariableForm])],
    },
    Edit {
        name: "the search in the left list",
        before: search_everywhere,
        path: |_| {
            under(
                Path::named("page"),
                &[Segment::Named("list"), Segment::Field("search")],
            )
        },
        reaches: &[
            (MACROS, &[Area::MacroList]),
            (DATA, &[Area::ProgramList]),
            (SETTINGS, &[Area::SettingsSections]),
        ],
    },
    Edit {
        name: "the search in the middle",
        before: search_everywhere,
        path: |_| {
            under(
                Path::named("page"),
                &[Segment::Named("center"), Segment::Field("search")],
            )
        },
        reaches: &[
            (MACROS, &[Area::MacroList]),
            (SETTINGS, &[Area::SettingsSections]),
        ],
    },
    Edit {
        name: "a group of the macro list",
        before: collapse_groups,
        path: |_| {
            under(
                Path::named("page"),
                &[Segment::Named("list"), Segment::Field("group")],
            )
        },
        reaches: &[(MACROS, &[Area::MacroList])],
    },
    Edit {
        name: "all groups of the macro list",
        before: collapse_groups,
        path: |_| {
            under(
                Path::named("page"),
                &[Segment::Named("list"), Segment::Field("groups")],
            )
        },
        reaches: &[(MACROS, &[Area::MacroList])],
    },
    Edit {
        name: "a group's hotkey switch",
        before: |app, _| app.core.library.live_filters = vec![TagName::new("Dig")],
        path: |_| {
            under(
                Path::named("page"),
                &[Segment::Named("list"), Segment::Field("hotkey-tags")],
            )
        },
        reaches: &[(MACROS, &[Area::HotkeyTags])],
    },
    Edit {
        name: "Generate prompt",
        before: |app, _| *macros_view(app).ai.draft = "Dig".into(),
        path: |_| field("ai-generate"),
        reaches: &[(MACROS, &[Area::AiBuilder])],
    },
    Edit {
        name: "Import",
        before: paste_reply,
        path: |_| field("ai-import"),
        reaches: &[(MACROS, &[Area::Library])],
    },
    Edit {
        name: "the AI Builder's request",
        before: stale_form,
        path: |_| field("ai-draft"),
        reaches: &[],
    },
    Edit {
        name: "the AI Builder's reply",
        before: stale_form,
        path: |_| field("ai-import-text"),
        reaches: &[],
    },
    Edit {
        name: "the YAML's text",
        before: stale_form,
        path: |_| field("yaml"),
        reaches: &[],
    },
    Edit {
        name: "Record a macro",
        before: |app, _| pretend_run(app),
        path: |_| field("record-start"),
        reaches: &[(MACROS, &[Area::Recording])],
    },
    Edit {
        name: "Stop recording",
        before: |app, _| app.core.platform.bridges.recording.arm(),
        path: |_| field("record-stop"),
        reaches: &[(MACROS, &[Area::Recording])],
    },
    Edit {
        name: "the panic key's Save",
        before: |app, _| *settings_view(app).panic_captured = Some("f7".into()),
        path: |_| field("panic-save"),
        reaches: &[(SETTINGS, &[Area::PanicKey])],
    },
    Edit {
        name: "the panic key's Turn off",
        before: nothing,
        path: |_| field("panic-off"),
        reaches: &[(SETTINGS, &[Area::PanicKey])],
    },
    Edit {
        name: "Refresh permissions",
        before: probe_permissions,
        path: |_| field("perm-refresh"),
        reaches: &[(SETTINGS, &[Area::Permissions])],
    },
    Edit {
        name: "Reload library",
        before: nothing,
        path: |_| field("settings-reload"),
        reaches: &[(
            SETTINGS,
            &[Area::Library, Area::MacroList, Area::ProgramList],
        )],
    },
    Edit {
        name: "Back up now",
        before: nothing,
        path: |_| field("backup-now"),
        reaches: &[(SETTINGS, &[Area::Backups])],
    },
    Edit {
        name: "Restore from backup",
        before: nothing,
        path: |_| field("backup-restore"),
        reaches: &[(SETTINGS, &[Area::Backups])],
    },
    Edit {
        name: "Choose backups folder",
        before: nothing,
        path: |_| field("backup-folder"),
        reaches: &[(SETTINGS, &[Area::Backups])],
    },
    Edit {
        name: "the default backups folder",
        before: |app, _| app.core.settings.value.data.backup_dir = "/backups".into(),
        path: |_| field("backup-folder-default"),
        reaches: &[(SETTINGS, &[Area::Backups])],
    },
    Edit {
        name: "Open data folder",
        before: nothing,
        path: |_| field("data-folder-open"),
        reaches: &[(SETTINGS, &[Area::Revealer])],
    },
    Edit {
        name: "Screen Cap's Take",
        before: |app, ids| select_in_data(app, ids, ids.tiny),
        path: |_| screen_cap_path().child(Segment::Field("take")),
        reaches: &[(EVERYWHERE, &[Area::ScreenCap])],
    },
    Edit {
        name: "Screen Cap's Pick",
        before: nothing,
        path: |_| screen_cap_path().child(Segment::Field("pick")),
        reaches: &[(EVERYWHERE, &[Area::ScreenPicker])],
    },
    Edit {
        name: "Screen Cap's folder",
        before: nothing,
        path: |_| screen_cap_path().child(Segment::Field("folder")),
        reaches: &[(EVERYWHERE, &[Area::Revealer])],
    },
    Edit {
        name: "Screen Cap's New item",
        before: take_shot,
        path: |_| screen_cap_path().child(Segment::Field("new-item")),
        reaches: &[(EVERYWHERE, &[Area::Library, Area::ScreenCap])],
    },
    Edit {
        name: "Match Check's Pause",
        before: nothing,
        path: |_| match_check_path().child(Segment::Field("pause")),
        reaches: &[(EVERYWHERE, &[Area::MatchCheck])],
    },
    Edit {
        name: "Match Check's Resume",
        before: |app, _| data_view(app).tools.check.paused = true,
        path: |_| match_check_path().child(Segment::Field("resume")),
        reaches: &[(EVERYWHERE, &[Area::MatchCheck])],
    },
    Edit {
        name: "a program's Clear window",
        before: bind_game,
        path: |ids| running_program_path(ids.game).child(Segment::Field("running-clear")),
        reaches: &[(DATA, &[Area::DataForm])],
    },
    Edit {
        name: "a program's folder",
        before: bind_game,
        path: |ids| running_program_path(ids.game).child(Segment::Field("running-reveal")),
        reaches: &[(DATA, &[Area::Revealer])],
    },
    Edit {
        name: "the search in the window picker",
        before: list_windows,
        path: |ids| window_picker_path(ids.game).child(Segment::Field("window-search")),
        reaches: &[(DATA, &[Area::WindowPicker])],
    },
    Edit {
        name: "a pick in the window picker",
        before: list_windows,
        path: |ids| {
            let picks = window_picker_path(ids.game).child(Segment::Field("window-pick"));
            picks.child(Segment::Index(0))
        },
        reaches: &[(DATA, &[Area::DataForm, Area::WindowPicker])],
    },
    Edit {
        name: "an entity's name",
        before: bind_game,
        path: |_| data_form(&[Segment::Field("entity-name")]),
        reaches: &[],
    },
    Edit {
        name: "an icon variant's name",
        before: bind_game,
        path: |_| data_form(&[Segment::Field("variant-name")]),
        reaches: &[],
    },
    Edit {
        name: "a field of a program",
        before: bind_game,
        path: |_| data_form(&[Segment::Field("tags")]),
        reaches: &[(DATA, &[Area::DataForm])],
    },
    Edit {
        name: "Add an icon variant",
        before: |app, ids| select_in_data(app, ids, ids.item),
        path: |_| data_form(&[Segment::Field("variant-pick")]),
        reaches: &[(DATA, &[Area::ImagePicker])],
    },
    Edit {
        name: "a mask's Choose image",
        before: |app, ids| select_in_data(app, ids, ids.mask),
        path: |_| data_form(&[Segment::Field("mask-pick")]),
        reaches: &[(DATA, &[Area::ImagePicker])],
    },
    Edit {
        name: "a mask's Remove image",
        before: |app, ids| select_in_data(app, ids, ids.mask),
        path: |_| data_form(&[Segment::Field("mask-image-remove")]),
        reaches: &[(EVERYWHERE, &[Area::DeletePrompt])],
    },
    Edit {
        name: "a cell taken as an atlas member",
        before: empty_atlas,
        path: |_| data_form(&[Segment::Field("atlas-toggle")]),
        reaches: &[(DATA, &[Area::DataForm])],
    },
    Edit {
        name: "a member added to an atlas",
        before: empty_atlas,
        path: |_| data_form(&[Segment::Field("atlas-add")]),
        reaches: &[(DATA, &[Area::DataForm])],
    },
    Edit {
        name: "a member taken from an atlas",
        before: empty_atlas,
        path: |_| data_form(&[Segment::Field("atlas-remove")]),
        reaches: &[(DATA, &[Area::DataForm])],
    },
    Edit {
        name: "an overlay button's macro",
        before: |app, ids| {
            select_in_data(app, ids, ids.button);
            *data_view(app).button_macro.picked = Some("Mine".into());
        },
        path: |_| data_form(&[Segment::Field("overlay-macro")]),
        reaches: &[(DATA, &[Area::Library])],
    },
];

/// The areas `edit` reached while `on` shows.
fn reached(on: On, edit: &Edit) -> Vec<Area> {
    let (mut app, ids, _dir) = stocked_app();
    go(&mut app, &ids, on);
    (edit.before)(&mut app, &ids);
    let before = seen(&mut app, &ids);
    app.edited(&(edit.path)(&ids));
    let after = seen(&mut app, &ids);
    let changed = before.iter().zip(&after).filter(|(was, is)| was != is);
    changed.map(|(was, _)| was.0).collect()
}

fn assert_reaches(on: On) {
    let mut wrong = Vec::new();
    for edit in EDITS {
        let here = edit.reaches.iter().filter(|(shown, _)| shown.contains(&on));
        let expected: Vec<Area> = here.flat_map(|(_, areas)| areas.iter().copied()).collect();
        let reached = reached(on, edit);
        if reached != expected {
            wrong.push(format!("{}: {reached:?}, expected {expected:?}", edit.name));
        }
    }
    assert!(wrong.is_empty(), "{on:?}:\n{}", wrong.join("\n"));
}

#[test]
fn edits_on_the_tree_reach_their_areas() {
    assert_reaches(On::Tree);
}

#[test]
fn edits_beside_a_picker_reach_their_areas() {
    assert_reaches(On::TreePicker);
}

#[test]
fn edits_on_the_variables_reach_their_areas() {
    assert_reaches(On::Variables);
}

#[test]
fn edits_on_the_yaml_builder_reach_their_areas() {
    assert_reaches(On::Yaml);
}

#[test]
fn edits_on_the_ai_builder_reach_their_areas() {
    assert_reaches(On::Ai);
}

#[test]
fn edits_on_the_data_editor_reach_their_areas() {
    assert_reaches(On::Data);
}

#[test]
fn edits_on_settings_reach_their_areas() {
    assert_reaches(On::Settings);
}

#[test]
fn edits_beside_a_defaults_picker_reach_their_areas() {
    assert_reaches(On::SettingsPicker);
}
