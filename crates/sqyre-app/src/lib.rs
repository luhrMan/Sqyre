// `deny`, not `forbid`: `android_main` (cfg android) is the FFI
// entry `NativeActivity` calls by name, and `forbid` cannot be
// scoped. The one `#[expect(unsafe_code)]` on it carries the
// reason; everything else here stays unsafe-free.
#![deny(unsafe_code)]

//! The next app (slice): root value, view state, intent dispatcher
//! and service wiring. It names no egui type; the renderer in
//! `sqyre-ui` draws and the shell drives frames.

mod android;
mod backups;
mod catalog;
mod confirms;
mod core;
mod data;
mod draft_slot;
mod env;
mod feedback;
mod field_path;
mod files;
mod gate;
mod hooks;
mod hotkey_tags;
mod logs;
mod macros;
mod overlay;
mod palette;
mod permissions;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod preview_outline;
mod recorder;
mod run;
mod seed;
mod services;
mod settings;
mod sound;
mod startup;
mod surfaces;
#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
mod tray;
mod updates;
mod view;

/// The id the desktop knows Sqyre by.
pub const APP_ID: &str = "com.sqyre.app";

/// The release this copy was built as (`build.rs`).
pub const VERSION: &str = env!("SQYRE_VERSION");

pub use android::{ActiveRun, AndroidKit, ShellEvents};
pub use updates::AfterQuit;

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use parking_lot::Mutex;
use sqyre_bridges::{Bridges, Chord};
use sqyre_domain::{
    kind, Action, CellSelection, EntityId, EntityName, MacroMeta, Resolution, TagName,
};
use sqyre_executor::Launch;
use sqyre_persist::{
    DataDir, Draft, LibraryHandle, ListSort, PersistError, Replace, Retained, Settings,
};
use sqyre_ports::{InputError, ProcessIcon, Tray, TrayCommand};
use sqyre_ui::{
    App, Command, Frame, FrameCx, ImageViewState, Intent, JobId, Jobs, MaskScrimState,
    PaletteRowView, Path, Problems, ProcessIconView, Segment, Severity, SortDir, WindowPickerView,
    ZoomPress,
};

use crate::core::{Core, LibraryData, Platform, Report, SettingsStore};
use catalog::{
    build_ref_options, load_item_icons, load_program_icons, ItemIcons, LibraryCatalog,
    LibraryLookup,
};
use confirms::{PendingDelete, PendingReplace};
use data::draft::{DataDesired, DataDraft};
use data::entities::{data_target_at, DataTarget};
use data::images::{DataDerivationKey, PendingImagePick};
use data::lists::{active_bucket, selection_exists};
use data::window_picker::{ProgramIcon, WindowPicker};
use draft_slot::{DraftSlot, Rebased};
use field_path::{ref_field_at, set_ref_field};
use macros::actions::RefPicker;
use macros::builders::YamlSource;
use macros::capture::{KeyRecord, PendingRecording, ScreenPick};
use macros::meta::macro_setting_segments;
use palette::PaletteEntry;
use permissions::mark_portal_revoked;
use services::{build_ui_services, AdapterSet, PromptService, SharedSinks};
use surfaces::Surface;
use view::data::{
    broken_program_path, program_path, window_picker_path, AtlasCandidateRow, AtlasFormView,
    DataCenterView, DataEntityRow, DataFormBody, DataFormView, DataPageView, DataSelection,
    DataTab, ItemFormView, MaskFormView, MatchCheckToolView, NameRowView, OverlayButtonFormView,
    PointFormView, ProgramFormView, ProgramListRow, ProgramListView, ScreenCapView,
    SearchAreaFormView, VariantRow,
};
use view::macros::{
    broken_path, variable_path, ActionFormView, AiBuilderView, MacroCenterKind, MacroCenterView,
    MacroListRow, MacroListView, MacroPageView, RightFormView, TreePopup, VariableFormView,
    VariableRow, VariablesCenterView, YamlBuilderView,
};
use view::overlays::{
    chooser_path, menu_path, palette_path, recorded_path, replace_path, restore_path,
    run_prompt_path, ChoicePromptView, ChooserRow, LogDisplayRow, LogsWindowView,
    PromptDisplayQuestion, RunPromptView, ShellOverlaysView,
};
use view::settings::{PermissionRowView, PermissionsView, SettingsPageView, SettingsSection};
use view::{PageKind, PageView, ShellRootView, SqyreRoot, StatusView, ToolbarView};

/// Whether hiding the window for an armed capture is possible
/// here: never on Android, whose one window is the pick's
/// surface (`recording-input.md`).
#[cfg(target_os = "android")]
const HIDE_FOR_RECORDING_SUPPORTED: bool = false;
#[cfg(not(target_os = "android"))]
const HIDE_FOR_RECORDING_SUPPORTED: bool = true;

/// Why the app could not start.
#[derive(Debug, thiserror::Error)]
pub enum StartupError {
    #[error(transparent)]
    Persist(#[from] PersistError),
    #[error(transparent)]
    Input(#[from] InputError),
    #[error(transparent)]
    Seed(Box<seed::SeedError>),
}

impl From<seed::SeedError> for StartupError {
    fn from(error: seed::SeedError) -> Self {
        Self::Seed(Box::new(error))
    }
}

/// The slice app: the library door, the run wiring, and the Macros
/// page's view state (selection, one action draft, derived caches).
pub struct SqyreApp {
    core: Core,
    /// The Android shell's slots (stop, continue, overlay runs,
    /// picks): a value on every platform, installed into the
    /// bridge only on Android, its kit refreshed on commits and
    /// settings changes.
    shell_events: android::ShellEvents,
    /// The overlay façade, built once at startup; its one detection
    /// counter serves both service builders.
    overlay: sqyre_overlay::MacroOverlay,
    /// The run-session mark slot the façade reads; written beside
    /// `running_macro` at every launch/finish (never from selection).
    overlay_running: Arc<Mutex<Option<EntityName<kind::Macro>>>>,
    /// The snapshot last synced to the façade (rebuilt on commit only).
    overlay_snapshot: Option<sqyre_overlay::OverlaySnapshot>,
    /// Snapshot generations built, for the rebuild-on-commit test.
    overlay_gen: u64,
    overlay_dirty: bool,
    /// (relocate active, selected overlay button) last synced.
    overlay_relocate_key: (bool, Option<sqyre_domain::EntityId<kind::OverlayButton>>),
    /// Last `buttons_in_detection` pushed onto the detection counter.
    detection_pushed: Option<bool>,
    hub_fan_expanded: bool,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    recording_overlay: sqyre_overlay::recording::RecordingOverlay,
    selected_macro: Option<EntityId<kind::Macro>>,
    /// The action whose form shows.
    selected_action: Option<EntityId<kind::Action>>,
    /// The actions last selected together ([`Self::tree_selection`]).
    selected_actions: Vec<EntityId<kind::Action>>,
    /// The selected action being edited.
    draft: DraftSlot<Action>,
    /// A delete awaiting its confirm prompt, with the message it shows.
    pending_delete: Option<PendingDelete>,
    /// A rename onto a taken name awaiting its answer.
    pending_replace: Option<PendingReplace>,
    backup: backups::BackupState,
    /// The first-start prompt, until it is answered.
    intro: Option<Vec<startup::IntroItem>>,
    /// What starting at login was last set to.
    login_item: bool,
    screen_cap: data::tools::ScreenCap,
    match_check: data::tools::MatchCheck,
    update: updates::UpdateState,
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    click_marker: feedback::ClickMarker,
    /// A finished recording awaiting its answer.
    pending_recording: Option<PendingRecording>,
    rename_text: String,
    running: Option<JobId>,
    running_macro: Option<EntityName<kind::Macro>>,
    running_macro_id: Option<EntityId<kind::Macro>>,
    /// Every loaded macro: id, name as spelled, runnable, and its tags
    /// (the list's groups are derived from the tags at refresh).
    macro_names: Vec<(EntityId<kind::Macro>, String, bool, Vec<TagName>)>,
    /// The macro list's filter query; its sort choice is persisted in
    /// `settings.ui.macro_sort` and mirrored here for the frame.
    macro_query: String,
    macro_sort: SortDir,
    /// Derived display rows: `macro_names` filtered, grouped by tag
    /// path and ordered by the sort, rebuilt on query/sort/commit/
    /// group toggle. A macro row's problem flag is its mark (I17),
    /// refreshed per problems generation.
    macro_rows: Vec<MacroListRow>,
    /// The selected macro's settings being edited.
    meta_draft: DraftSlot<MacroMeta>,
    /// A selected macro that does not load, by its typed name.
    selected_broken: Option<EntityName<kind::Macro>>,
    /// List groups collapsed for this session, by joined segment keys.
    collapsed_groups: HashSet<String>,
    /// The open popup of the action tree's toolbar, if any.
    tree_popup: Option<TreePopup>,
    /// Which centre view shows now.
    macro_view: MacroCenterKind,
    /// The declared variable selected in the Variables view.
    selected_variable: Option<EntityId<kind::Variable>>,
    var_draft: Option<Draft<sqyre_domain::VariableDecl>>,
    var_base: Option<sqyre_domain::VariableDecl>,
    var_dirty: bool,
    /// Declared-variable rows for the selected macro (derived at refresh).
    variable_rows: Vec<VariableRow>,
    /// Built-in catalog rows (`name — description`), monitor-count sized.
    builtin_rows: Vec<(String, &'static str)>,
    /// Live monitor count at load, for the built-ins catalog.
    monitor_count: usize,
    /// The runtime variables as last snapshotted for the Variables
    /// view (read live there; untouched in other views).
    runtime_snapshot: Vec<(String, String)>,
    /// The YAML Builder's text, and the text it was loaded with.
    yaml_text: String,
    yaml_loaded_text: String,
    yaml_source: Option<YamlSource>,
    /// The AI Builder's description, generated prompt and pasted reply.
    ai_draft: String,
    ai_prompt: String,
    ai_import: String,
    /// The OS hooks feeding the bridges, started with the app
    /// (`global-keys.md`; dropping stops them). `None` when they did
    /// not start, and in tests. Platforms without global hooks
    /// (Android) have no hooks to hold.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    hooks: Option<sqyre_hotkeys::OsHooks>,
    /// The system tray icon, when the platform installed one; its
    /// picks are drained in `frame` (`poll_tray`).
    tray: Option<std::rc::Rc<dyn Tray>>,
    /// Whether the main window hides in the tray. The one copy: the
    /// tray's check mark mirrors it through `set_hidden`, and every
    /// hide/show (tray picks today) writes it.
    tray_hidden: bool,
    /// The Settings section showing now, and the search over them.
    selected_section: SettingsSection,
    settings_query: String,
    settings_sections: Vec<SettingsSection>,
    /// Panic-key capture state (General section).
    panic_capturing: bool,
    panic_captured: Option<String>,
    /// Problems generation the row flags were last computed for.
    problem_gen: u64,
    /// Pop-once watermark for the status line (I17).
    status_seen: u64,
    /// The live primary monitor's resolution at load: geometry
    /// buckets recorded there win (the executor's placement rule).
    primary_resolution: Option<Resolution>,
    tree_rows: Vec<sqyre_ui::TreeRow>,
    recomputes: u64,
    /// The library generation the derived caches were built from.
    refreshed: u64,
    /// The panic key last pushed to the bridges.
    pushed_panic: Option<Option<sqyre_domain::Key>>,
    /// The page showing now; the only "is it showing" state (no back stack).
    page: PageKind,
    /// The Data Editor tab showing now.
    data_tab: DataTab,
    /// The selected program (loaded), by identity.
    selected_program: Option<EntityId<kind::Program>>,
    /// A selected program that does not load, by its typed name.
    selected_broken_program: Option<EntityName<kind::Program>>,
    /// Every loaded program: id and name as spelled (the list's rows
    /// derive from it at refresh).
    program_names: Vec<(EntityId<kind::Program>, String)>,
    /// The program list's filter query and sort choice (session).
    program_query: String,
    program_sort: SortDir,
    /// Derived program display rows (filtered, ordered, broken last).
    program_rows: Vec<ProgramListRow>,
    /// Per-entity-tab filter queries and sort choices (session),
    /// indexed by `DataTab::entity_index`.
    entity_queries: [String; 6],
    entity_sorts: [SortDir; 6],
    /// The items list's sort mirror: the search row toggles between
    /// the name orders, folded back into the persisted
    /// `data_editor_items_sort` when it is a name order.
    items_sort: SortDir,
    /// Derived entity rows for the active tab.
    data_rows: Vec<DataEntityRow>,
    /// The selected program entity, by kind and identity.
    selected_data: Option<DataSelection>,
    /// The Data Editor draft (program meta or the selected entity).
    data_draft: Option<DataDraft>,
    /// The name-row text for the selected program or entity.
    data_rename_text: String,
    /// The active resolution bucket of the selected program: the
    /// bucket recorded at the primary resolution when it holds one,
    /// else the first (map order). Points and search areas list and
    /// edit in this bucket; New adds at it.
    data_bucket: Option<Resolution>,
    /// The selected item's icon variants (derived rows).
    variant_rows: Vec<VariantRow>,
    /// The item's variant selected for its image, and the variant
    /// being renamed inline with its name text.
    selected_variant: Option<EntityId<kind::Variant>>,
    renaming_variant: Option<EntityId<kind::Variant>>,
    variant_rename_text: String,
    /// Derived image bytes (read at refresh, never per frame): the
    /// selected variant's, the selected mask's own image, and an
    /// item image the selected mask previews over.
    item_image_bytes: Option<Arc<[u8]>>,
    /// The selected search area's saved example image bytes,
    /// under its editor canvas's grid (`data-editor-forms.md`).
    area_image_bytes: Option<Arc<Vec<u8>>>,
    mask_image_bytes: Option<Arc<[u8]>>,
    mask_preview_bytes: Option<Arc<[u8]>>,
    mask_has_image: bool,
    /// The (program, selection, variant) the image/atlas derivations
    /// were last made for; `frame` re-derives when it moves.
    data_derived_for: Option<DataDerivationKey>,
    /// Atlas add-list candidates and member edit paths (derived).
    atlas_candidates: Vec<AtlasCandidateRow>,
    atlas_member_paths: Vec<Option<Path>>,
    /// The macro picked in an overlay button's form, to rename to.
    overlay_macro_pick: Option<String>,
    /// The selected button's macro, as spelled (its picker current).
    overlay_current_macro: String,
    /// Image/mask view state (zoom, scrim), keyed by the walk path
    /// in egui memory for the canvases; the plain zoom states live
    /// here like other view state.
    item_zoom: ImageViewState,
    mask_zoom: ImageViewState,
    mask_scrim: MaskScrimState,
    /// The run Prompt's service: a waiting run blocks on it, the
    /// frame paints it from `prompt_pending`'s snapshot edits.
    prompt_service: PromptService,
    /// The pending prompt the answer/cell drafts were made for.
    prompt_seen_id: Option<u64>,
    /// A new prompt replaced the drafts this frame: its first
    /// answer field takes the focus (surfaces.md).
    prompt_focus_pending: bool,
    prompt_questions: Vec<PromptDisplayQuestion>,
    prompt_answers: Vec<String>,
    prompt_cells: Vec<CellSelection>,
    /// Macro chords the hooks fired, queued by the hook thread
    /// and drained into `chooser_queue` each frame.
    fired_queue: Arc<Mutex<Vec<EntityName<kind::Macro>>>>,
    /// Fired macros not yet launched: singles launch at once,
    /// a chord's several wait in the chooser.
    chooser_queue: Vec<EntityName<kind::Macro>>,
    /// The macro to start again once the stopped run has ended: its
    /// hotkey was pressed while it ran.
    restart: Option<EntityName<kind::Macro>>,
    /// The chooser's display rows, derived with the queue.
    chooser_rows: Vec<ChooserRow>,
    /// The command palette: open state, its query and keyboard
    /// selection, and its derived entries/rows.
    palette_open: bool,
    /// The reference field whose picker shows in the right panel
    /// (`shell.md`); `None` shows the form.
    ref_picker: Option<RefPicker>,
    /// The option under the pointer in an open place picker.
    hovered_option: Option<(sqyre_domain::EntityKind, String)>,
    /// The Data Editor row under the pointer.
    hovered_row: Option<Path>,
    /// The program window the hotkey tags follow.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    followed_window: Option<sqyre_ports::WindowInfo>,
    /// An open key/hotkey record (`recording-input.md`); while
    /// open (and until a saved chord is released) macro hotkeys
    /// stay suspended.
    key_record: Option<KeyRecord>,
    /// A saved record's chord still held down, keeping hotkeys
    /// suspended until it is released.
    record_release: Option<Vec<sqyre_domain::Key>>,
    /// A screen pick armed from a form field, until it finishes.
    screen_pick: Option<ScreenPick>,
    palette_seen_open: bool,
    palette_query: String,
    palette_selected: usize,
    palette_entries: Vec<PaletteEntry>,
    palette_filtered: Vec<usize>,
    palette_row_views: Vec<PaletteRowView>,
    /// The Logs window: the action whose log it follows, its
    /// derived rows and per-image zoom states.
    logs_action: Option<EntityId<kind::Action>>,
    logs_open: bool,
    logs_title: String,
    logs_for: Option<EntityId<kind::Action>>,
    logs_seen_len: usize,
    logs_query: String,
    logs_rows: Vec<LogDisplayRow>,
    logs_collapsed: HashSet<usize>,
    logs_zoom_states: Vec<ImageViewState>,
    logs_expanded: Option<usize>,
    logs_pinned: Option<(usize, usize)>,
    /// The find row under the pointer in the Logs window, for
    /// its desktop outline (`action-logs.md`).
    logs_hovered: Option<(usize, usize)>,
    /// The Permissions probe's rows and refresh job.
    permission_rows: Vec<sqyre_probe::PermissionRow>,
    permissions_probing: bool,
    permissions_job: Option<JobId>,
    permissions_error: Option<String>,
    permissions_only_needed: bool,
    permissions_tried: bool,
    /// The window picker over the selected program's
    /// running-program row, while it stands open.
    window_picker: Option<WindowPicker>,
    /// An image pick running on a job for the item or mask form,
    /// while its dialog is unanswered.
    image_pick: Option<PendingImagePick>,
    /// Whether the picker already showed a frame (its search
    /// takes focus when it appears, `surfaces.md`).
    window_picker_seen_open: bool,
    /// The OS icon of the last listed or picked window for a
    /// binding, keyed by that binding's (path, title).
    program_window_icon: Option<(String, String, Option<ProcessIcon>)>,
    /// The row's effective leading icon for the draft binding.
    program_icon: Option<ProgramIcon>,
}

impl SqyreApp {
    /// Load the library at `data_dir`, seed General, and build the
    /// services. A library that did not load still opens (read-only,
    /// its error as a problem); only platform/input failure refuses.
    /// What to start once the app has ended: set when the user restarts
    /// into an update.
    pub fn after_quit(&self) -> AfterQuit {
        self.update.after_quit.clone()
    }

    pub fn load(data_dir: &DataDir) -> Result<Self, StartupError> {
        // The tray's wake closure is the jobs' wake: a menu pick on
        // the backend's thread repaints the frame that polls it.
        let jobs = Jobs::new();
        let wake_jobs = jobs.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_jobs.wake());
        let mut app = Self::build(data_dir, jobs, AdapterSet::new(wake)?)?;
        app.start();
        Ok(app)
    }

    /// The app this crate's tests run: the same build over the fake
    /// adapter set, so no test opens a window, reads a window list,
    /// or sends a keystroke to the developer's desktop.
    #[cfg(test)]
    fn load_headless(data_dir: &DataDir) -> Result<Self, StartupError> {
        Self::build(data_dir, Jobs::new(), AdapterSet::fake())
    }

    fn build(data_dir: &DataDir, jobs: Jobs, adapters: AdapterSet) -> Result<Self, StartupError> {
        // Startup housekeeping (page-shell): prune the trash
        // older than the keep window. A failure is a problem and
        // a log line, never a refused start.
        let prune_error = sqyre_persist::prune_trash(data_dir, std::time::SystemTime::now()).err();
        let mut handle = LibraryHandle::load(data_dir);
        let primary_resolution = adapters.monitors.primary_resolution();
        let bridges = Bridges::new(android::continue_source());
        let shared = SharedSinks::default();
        let (settings, settings_error) = match Settings::load(data_dir) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let mut live_filters = saved_hotkey_tags(&settings);
        let mut seed_error =
            seed::seed_general(&mut handle, &*adapters.monitors, &mut live_filters)
                .err()
                .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error = seed::ensure_temporary_program(&mut handle, &mut live_filters)
                .err()
                .map(|error| error.to_string());
        }
        let prompt_service = PromptService::new();
        let problems = Arc::new(Mutex::new(Problems::new()));
        let shell_events = android::ShellEvents::new(&bridges, jobs.clone(), Arc::clone(&problems));
        let snapshot = handle.library().clone();
        let catalog = Arc::new(LibraryCatalog::new(snapshot.clone(), data_dir.clone()));
        let lookup = Arc::new(LibraryLookup::new(snapshot));
        // The overlay, built once from the same values the services
        // are built from. Its one SpanCounter serves both builders.
        let overlay_running: Arc<Mutex<Option<EntityName<kind::Macro>>>> =
            Arc::new(Mutex::new(None));
        let overlay_wake = {
            let jobs = jobs.clone();
            move || jobs.wake()
        };
        #[cfg(target_os = "android")]
        let android_services = {
            let run_events = shell_events.clone();
            let move_events = shell_events.clone();
            let context_events = shell_events.clone();
            Some(sqyre_overlay::AndroidServices {
                windows: Arc::new(sqyre_overlay::overlay_windows::OverlayWindows::new()),
                on_tap_run: Arc::new(move |name: &str| run_events.request_overlay_run(name)),
                on_move: Arc::new(move |id: &str, x: i32, y: i32| {
                    move_events.request_overlay_move(id, x, y)
                }),
                on_context: Arc::new(move |id: &str, action: &str| {
                    context_events.request_overlay_context(id, action)
                }),
            })
        };
        let gate_catalog: Arc<dyn sqyre_ports::RunCatalog> = catalog.clone();
        let overlay = sqyre_overlay::MacroOverlay::new(sqyre_overlay::OverlayServices {
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            host: adapters.host.clone(),
            focuser: adapters.windows.clone(),
            running: Arc::clone(&overlay_running),
            stop_raiser: {
                let stop = bridges.stop.clone();
                Arc::new(move || stop.raise())
            },
            wake: Arc::new(overlay_wake),
            #[cfg(target_os = "android")]
            android: android_services,
            gate: Some(sqyre_overlay::GateServices {
                capturer: adapters.capturer.clone(),
                search: adapters.templates.clone(),
                catalog: gate_catalog,
            }),
        });
        let detection = overlay.detection();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        let recording_overlay = {
            let wake = Arc::new({
                let jobs = jobs.clone();
                move || jobs.wake()
            });
            // No host values, no native surfaces (the fake set tests run on).
            if adapters.host.is_some() {
                sqyre_overlay::recording::RecordingOverlay::new(
                    adapters.session.clone(),
                    adapters.monitors.clone(),
                    wake,
                )
            } else {
                sqyre_overlay::recording::RecordingOverlay::unhosted(
                    adapters.session.clone(),
                    adapters.monitors.clone(),
                    wake,
                )
            }
        };
        let services = Arc::new(build_ui_services(
            &adapters,
            &bridges,
            &shared,
            &prompt_service,
            detection,
        ));
        let (macro_sort, items_sort) = saved_sorts(&settings);
        let saved_icons = load_program_icons(handle.library(), data_dir);
        let options = Arc::new(build_ref_options(
            handle.library(),
            &saved_icons,
            &load_item_icons(handle.library(), data_dir),
        ));
        let cx = FrameCx::new(services.clone(), problems.clone(), options.clone());
        cx.set_panels(settings.ui.left_panel_open, settings.ui.right_panel_open);
        let monitor_count = adapters.monitors.monitors().len();
        let tray = adapters.tray.clone();
        let mut app = Self {
            core: Core {
                library: LibraryData {
                    handle,
                    generation: 0,
                    data_dir: data_dir.clone(),
                    live_filters,
                    followed_tags: None,
                    lookup,
                    catalog,
                    program_icons: HashMap::new(),
                    item_icons: ItemIcons::new(),
                },
                platform: Platform {
                    adapters,
                    shared,
                    services,
                    bridges,
                    jobs,
                },
                report: Report {
                    problems,
                    settings: Vec::new(),
                    variables: Vec::new(),
                },
                settings: SettingsStore::new(settings, settings_error.is_some()),
                cx,
            },
            shell_events,
            tray,
            tray_hidden: false,
            overlay,
            overlay_running,
            overlay_snapshot: None,
            overlay_gen: 0,
            overlay_dirty: true,
            overlay_relocate_key: (false, None),
            detection_pushed: None,
            hub_fan_expanded: false,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            recording_overlay,
            selected_macro: None,
            selected_action: None,
            selected_actions: Vec::new(),
            draft: DraftSlot::default(),
            pending_delete: None,
            pending_replace: None,
            backup: backups::BackupState::default(),
            intro: None,
            login_item: false,
            screen_cap: data::tools::ScreenCap::default(),
            match_check: data::tools::MatchCheck::default(),
            update: updates::UpdateState::default(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            click_marker: feedback::ClickMarker::default(),
            pending_recording: None,
            rename_text: String::new(),
            running: None,
            running_macro: None,
            running_macro_id: None,
            macro_names: Vec::new(),
            macro_query: String::new(),
            macro_sort,
            macro_rows: Vec::new(),
            problem_gen: u64::MAX,
            status_seen: 0,
            primary_resolution,
            tree_rows: Vec::new(),
            recomputes: 0,
            refreshed: 0,
            pushed_panic: None,
            page: PageKind::Macros,
            data_tab: DataTab::Programs,
            selected_program: None,
            selected_broken_program: None,
            program_names: Vec::new(),
            program_query: String::new(),
            program_sort: SortDir::Ascending,
            program_rows: Vec::new(),
            entity_queries: Default::default(),
            entity_sorts: [SortDir::Ascending; 6],
            items_sort,
            data_rows: Vec::new(),
            selected_data: None,
            data_draft: None,
            data_rename_text: String::new(),
            data_bucket: None,
            variant_rows: Vec::new(),
            selected_variant: None,
            renaming_variant: None,
            variant_rename_text: String::new(),
            item_image_bytes: None,
            area_image_bytes: None,
            mask_image_bytes: None,
            mask_preview_bytes: None,
            mask_has_image: false,
            data_derived_for: None,
            atlas_candidates: Vec::new(),
            atlas_member_paths: Vec::new(),
            overlay_macro_pick: None,
            overlay_current_macro: String::new(),
            item_zoom: ImageViewState::default(),
            mask_zoom: ImageViewState::default(),
            mask_scrim: MaskScrimState::default(),
            meta_draft: DraftSlot::default(),
            selected_broken: None,
            collapsed_groups: HashSet::new(),
            tree_popup: None,
            macro_view: MacroCenterKind::Tree,
            selected_variable: None,
            var_draft: None,
            var_base: None,
            var_dirty: false,
            variable_rows: Vec::new(),
            builtin_rows: Vec::new(),
            monitor_count,
            runtime_snapshot: Vec::new(),
            yaml_text: String::new(),
            yaml_loaded_text: String::new(),
            yaml_source: None,
            ai_draft: String::new(),
            ai_prompt: String::new(),
            ai_import: String::new(),
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            hooks: None,
            selected_section: SettingsSection::General,
            settings_query: String::new(),
            settings_sections: SettingsSection::ALL.to_vec(),
            panic_capturing: false,
            panic_captured: None,
            prompt_service,
            prompt_seen_id: None,
            prompt_focus_pending: false,
            prompt_questions: Vec::new(),
            prompt_answers: Vec::new(),
            prompt_cells: Vec::new(),
            fired_queue: Arc::new(Mutex::new(Vec::new())),
            chooser_queue: Vec::new(),
            restart: None,
            chooser_rows: Vec::new(),
            palette_open: false,
            ref_picker: None,
            hovered_option: None,
            hovered_row: None,
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            followed_window: None,
            key_record: None,
            record_release: None,
            screen_pick: None,
            palette_seen_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            palette_entries: Vec::new(),
            palette_filtered: Vec::new(),
            palette_row_views: Vec::new(),
            logs_action: None,
            logs_open: false,
            logs_title: String::new(),
            logs_for: None,
            logs_seen_len: 0,
            logs_query: String::new(),
            logs_rows: Vec::new(),
            logs_collapsed: HashSet::new(),
            logs_zoom_states: Vec::new(),
            logs_expanded: None,
            logs_pinned: None,
            logs_hovered: None,
            permission_rows: Vec::new(),
            permissions_probing: false,
            permissions_job: None,
            permissions_error: None,
            permissions_only_needed: false,
            permissions_tried: false,
            window_picker: None,
            image_pick: None,
            window_picker_seen_open: false,
            program_window_icon: None,
            program_icon: None,
        };
        if let Some(error) = app.core.library.handle.load_error() {
            let message = error.to_string();
            app.core.report.problems.lock().error(Path::root(), message);
        }
        if let Some(message) = seed_error {
            app.core
                .report
                .problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
        if let Some(error) = settings_error {
            app.core
                .report
                .problems
                .lock()
                .error(Path::root(), format!("Settings did not load: {error}"));
        }
        if let Some(error) = prune_error {
            sqyre_ports::diag::note(&format!("could not prune old trash: {error}"));
            app.core
                .report
                .problems
                .lock()
                .error(Path::root(), format!("Could not prune old trash: {error}"));
        }
        #[cfg(target_os = "android")]
        app.shell_events.install();
        app.sync_panic_key();
        app.sync_disk_logging();
        app.sync_run_feedback();
        app.restore_last_macro();
        app.push_detection_setting();
        app.sync_settings_problems();
        app.refresh_derived();
        Ok(app)
    }

    /// Use `settings` from now on, as if Sqyre had started with them.
    /// What each pushes elsewhere follows at the end of the batch.
    pub(crate) fn adopt_settings(&mut self, settings: core::SettingsStore) {
        self.core.library.live_filters = saved_hotkey_tags(&settings.value);
        (self.macro_sort, self.items_sort) = saved_sorts(&settings.value);
        self.core.settings = settings;
        self.push_detection_setting();
        self.overlay_dirty = true;
    }

    /// Reload the library from disk (Settings → Data): a fresh handle,
    /// re-seeded, with selection, drafts and caches reset against it.
    /// A file that still does not load keeps the current library.
    fn reload_library(&mut self) {
        let mut handle = LibraryHandle::load(&self.core.library.data_dir);
        if let Some(error) = handle.load_error() {
            let message = error.to_string();
            self.core.report.error(
                Path::named("page")
                    .child(Segment::Named("basic"))
                    .child(Segment::Field("reload")),
                format!("Library did not load: {message}"),
            );
            return;
        }
        let mut seed_error = seed::seed_general(
            &mut handle,
            &*self.core.platform.adapters.monitors,
            &mut self.core.library.live_filters,
        )
        .err()
        .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error =
                seed::ensure_temporary_program(&mut handle, &mut self.core.library.live_filters)
                    .err()
                    .map(|error| error.to_string());
        }
        self.core.library.replace(handle);
        self.selected_macro = None;
        self.selected_action = None;
        self.selected_broken = None;
        self.selected_variable = None;
        self.draft.clear();
        self.meta_draft.clear();
        self.var_draft = None;
        self.var_base = None;
        self.var_dirty = false;
        self.selected_program = None;
        self.selected_broken_program = None;
        self.selected_data = None;
        self.data_draft = None;
        self.selected_variant = None;
        self.renaming_variant = None;
        self.close_page_surfaces();
        self.program_window_icon = None;
        self.program_icon = None;
        self.yaml_source = None;
        if let Some(message) = seed_error {
            self.core
                .report
                .problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
    }

    /// Apply the tray menu's picks queued since the last frame
    /// (runs while the window is hidden in the tray, so Focus and
    /// Quit land there too): Focus shows and focuses, the Hide
    /// toggle flips, Quit asks the shell to close — never by
    /// showing the window first.
    fn poll_tray(&mut self) {
        let Some(tray) = self.tray.clone() else {
            return;
        };
        if self.core.cx.take_closed() {
            self.set_tray_visible(false);
        }
        for command in tray.poll() {
            match command {
                TrayCommand::Focus => self.set_tray_visible(true),
                TrayCommand::ToggleHidden => self.set_tray_visible(self.tray_hidden),
                TrayCommand::Quit => {
                    sqyre_ports::diag::set_process_exiting();
                    sqyre_ports::diag::event_log("SQYRE_TRAY", &[("quit", "yes")]);
                    self.core.cx.request_quit();
                }
            }
        }
    }

    /// Show or hide the main window in the tray and record it, so
    /// the tray's check mark agrees however the window was hidden.
    /// Showing asks the shell to focus the window it remaps.
    fn set_tray_visible(&mut self, visible: bool) {
        self.tray_hidden = !visible;
        self.core.cx.set_tray_hidden(self.tray_hidden);
        if let Some(tray) = &self.tray {
            tray.set_hidden(self.tray_hidden);
        }
        if visible {
            self.core.cx.request_focus();
        }
        sqyre_ports::diag::event_log(
            "SQYRE_TRAY",
            &[("visible", if visible { "yes" } else { "no" })],
        );
    }

    /// Refresh when the library changed since the last time: after each
    /// intent, and after each poll or overlay event that can commit.
    /// Handlers only commit, so until one returns the library is what
    /// it reads, never a derived row.
    fn refresh_if_changed(&mut self) {
        if self.refreshed != self.core.library.generation {
            self.refresh_derived();
        }
    }

    /// Rebuild every derived cache from the library. Called when it
    /// changed (and once at load), never per frame.
    fn refresh_derived(&mut self) {
        self.refreshed = self.core.library.generation;
        self.overlay_dirty = true;
        self.recomputes += 1;
        // An image saved over an old one keeps its path, so a kept
        // template would still show the old picture.
        self.core.platform.adapters.templates.forget();
        let library = self.core.library.handle.library().clone();
        self.macro_names = library
            .macros()
            .entries()
            .map(|(id, name, macro_)| {
                (
                    id,
                    name.as_str().to_string(),
                    matches!(library.runnable(id), Some(Ok(_))),
                    macro_.meta.tags.clone(),
                )
            })
            .collect();
        if self
            .selected_broken
            .as_ref()
            .is_some_and(|name| !library.broken_macros().iter().any(|b| b.name() == name))
        {
            self.selected_broken = None;
        }
        if self.selected_broken.is_none()
            && !self
                .macro_names
                .iter()
                .any(|(id, _, _, _)| Some(*id) == self.selected_macro)
        {
            self.selected_macro = self.macro_names.first().map(|(id, _, _, _)| *id);
            self.selected_action = None;
            self.draft.clear();
        }
        if let Some(id) = self.selected_macro {
            if let Some((name, _)) = library.macros().by_id(id) {
                self.rename_text = name.as_str().to_string();
            }
        }
        // The saved program icons freshen first: the macro rows'
        // group icons and the tree rows' program icons below read
        // this refresh's map, not the last one's.
        self.core.library.program_icons = load_program_icons(&library, &self.core.library.data_dir);
        self.core.library.item_icons = load_item_icons(&library, &self.core.library.data_dir);
        self.drop_dead_hotkey_tags();
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.derive_followed_tags();
        self.recompute_macro_rows();
        self.tree_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| view::summary::build_tree_rows(&macro_.root))
            .unwrap_or_default();
        self.fill_target_tips();
        self.fill_program_icons();
        if self.selected_action.is_some_and(|action_id| {
            !self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .is_some_and(|(_, macro_)| macro_.root.find_by_id(action_id).is_some())
        }) {
            self.selected_action = None;
            self.draft.clear();
        }
        // The action changed under an open draft (another commit, undo, a
        // reload): the draft rebases onto the new value, keeping the
        // user's edits, and says so once.
        if self.draft.rebase(&library) {
            if let Some(draft) = self.draft.get() {
                self.core.report.problems.lock().warning(
                    Path::action(draft.target().id()),
                    "This action changed elsewhere; your edits still apply on top of the new version",
                );
            }
        }
        // The meta draft rebases like the action draft when its base moved.
        if self.meta_draft.rebase(&library) {
            if let Some(draft) = self.meta_draft.get() {
                self.core.report.problems.lock().warning(
                    Path::macro_(draft.target().id()),
                    "This macro's settings changed elsewhere; your edits still apply on top of the new version",
                );
            }
        }
        self.recompute_variable_rows();
        self.builtin_rows = sqyre_domain::builtin_variable_catalog(self.monitor_count)
            .into_iter()
            .map(|info| (info.name.as_str().to_string(), info.description))
            .collect();
        // The variable draft rebases like the others when its base moved.
        if self.var_draft.is_some() {
            let current = self.selected_variable.and_then(|id| {
                self.selected_macro
                    .and_then(|mid| library.macros().by_id(mid))
                    .and_then(|(_, macro_)| macro_.variable_decls.by_id(id))
                    .map(|(_, decl)| decl.clone())
            });
            match current {
                Some(current) if self.var_base.as_ref().is_some_and(|base| base != &current) => {
                    let scope = variable_path(self.selected_variable.expect("draft checked above"));
                    self.var_base = Some(current);
                    self.recompute_var_dirty();
                    self.core.report.problems.lock().warning(
                        scope,
                        "This variable changed elsewhere; your edits still apply on top of the new version",
                    );
                }
                None => {
                    self.var_draft = None;
                    self.var_base = None;
                    self.var_dirty = false;
                }
                _ => {}
            }
        }
        // The Data Editor's caches: program names, the selected
        // program and entity, the active bucket, and the rows. The
        // data draft rebases like the others when its base moved.
        self.program_names = library
            .programs()
            .entries()
            .map(|(id, name, _)| (id, name.as_str().to_string()))
            .collect();
        if self
            .selected_broken_program
            .as_ref()
            .is_some_and(|name| !library.broken_programs().iter().any(|b| b.name() == name))
        {
            self.selected_broken_program = None;
        }
        if self.selected_broken_program.is_none()
            && !self
                .program_names
                .iter()
                .any(|(id, _)| Some(*id) == self.selected_program)
        {
            self.selected_program = self.program_names.first().map(|(id, _)| *id);
            self.selected_data = None;
            self.data_draft = None;
        }
        self.data_bucket = self
            .selected_program
            .and_then(|id| library.programs().by_id(id))
            .map(|(_, program)| program)
            .and_then(|program| active_bucket(program, self.primary_resolution));
        if let (Some(program_id), Some(selection)) = (self.selected_program, self.selected_data) {
            let (_, program) = library
                .programs()
                .by_id(program_id)
                .expect("selected program held above");
            if !selection_exists(program, selection) {
                self.selected_data = None;
                self.data_draft = None;
            }
        }
        if let Some(mut draft) = self.data_draft.take() {
            let rebased = draft.rebase(&library);
            if rebased == Rebased::Moved {
                self.core.report.problems.lock().warning(
                    self.data_scope(),
                    format!(
                        "This {} changed elsewhere; your edits still apply on top of the new version",
                        draft.noun()
                    ),
                );
            }
            if rebased != Rebased::Gone {
                self.data_draft = Some(draft);
            }
        }
        // The rename text follows the selected program/entity's
        // name (synced here so a rename commit lands it spelled as
        // saved; typing alone never refreshes).
        if let Some(desired) = self.desired_data() {
            if let Some(name) = desired.name(&library) {
                self.data_rename_text = name.clone();
                if matches!(
                    desired,
                    DataDesired::Entity(DataSelection::OverlayButton(_))
                ) {
                    self.overlay_current_macro = name;
                }
            }
        }
        self.recompute_program_rows();
        self.recompute_data_rows();

        self.core.library.lookup = Arc::new(LibraryLookup::new(library.clone()));
        self.core.library.catalog = Arc::new(LibraryCatalog::new(
            library.clone(),
            self.core.library.data_dir.clone(),
        ));
        let program_icons = self.core.library.program_icons.clone();
        let options = Arc::new(build_ref_options(
            &library,
            &program_icons,
            &self.core.library.item_icons,
        ));
        let geometries = Arc::new(build_coord_geometries(
            &library,
            &self.core.library.data_dir,
            self.primary_resolution,
        ));
        self.core.cx = FrameCx::with_geometries_and_program_icons(
            self.core.platform.services.clone(),
            self.core.report.problems.clone(),
            options,
            geometries,
            program_icons,
        );
        self.core.cx.set_panels(
            self.core.settings.value.ui.left_panel_open,
            self.core.settings.value.ui.right_panel_open,
        );
        self.sync_variable_names();
        self.sync_target_looks();
        // The hotkey chords follow the macros' hotkeys and tags.
        self.bind_hotkeys();
        self.rebuild_palette();
        if self.logs_action.is_some_and(|action_id| {
            !library
                .macros()
                .iter()
                .any(|(_, macro_)| macro_.root.find_by_id(action_id).is_some())
        }) {
            self.logs_action = None;
            self.logs_open = false;
            self.logs_for = None;
        }
        self.sync_unknown_variable_warnings();
        self.refresh_problem_flags();
        self.derive_data_images();
        // The Android kit snapshot follows the same rebuild: a
        // commit (or reload) replaces it wholesale, a frame never
        // touches it.
        let kit = self.build_kit();
        let lookup = Arc::clone(&self.core.library.lookup);
        let settings = self.core.settings.value.clone();
        self.shell_events.refresh(kit, lookup, settings);
    }

    /// Recompute the tree and list problem flags when the problems
    /// generation moved (I17: a problem marks its path, every tree
    /// ancestor and its entity's list row). Gated on the generation,
    /// so a frame without a problems change computes nothing.
    fn refresh_problem_flags(&mut self) {
        let (gen, scopes) = {
            let problems = self.core.report.problems.lock();
            (
                problems.generation(),
                problems
                    .iter()
                    .map(|p| p.scope.clone())
                    .collect::<HashSet<Path>>(),
            )
        };
        if gen == self.problem_gen {
            return;
        }
        self.problem_gen = gen;
        for row in &mut self.macro_rows {
            if let MacroListRow::Macro { id, problem, .. } = row {
                *problem = scopes.contains(&Path::macro_(*id));
            }
        }
        for row in &mut self.program_rows {
            if let ProgramListRow::Loaded { id, problem, .. } = row {
                // At the program or below it (its running-program
                // row included): the list row carries the mark (I17).
                let base = program_path(*id);
                *problem = scopes
                    .iter()
                    .any(|scope| scope.segments().starts_with(base.segments()));
            }
        }
        for row in &mut self.data_rows {
            row.problem = scopes.contains(&row.path);
        }
        fn rollup(
            rows: &mut [sqyre_ui::TreeRow],
            scopes: &HashSet<Path>,
            pos: &mut usize,
            depth: usize,
        ) -> bool {
            let mut any = false;
            while *pos < rows.len() && rows[*pos].depth == depth {
                let index = *pos;
                *pos += 1;
                let own = scopes.contains(&Path::action(rows[index].node.owner()));
                let below = if *pos < rows.len() && rows[*pos].depth > depth {
                    rollup(rows, scopes, pos, rows[*pos].depth)
                } else {
                    false
                };
                rows[index].problem = own || below;
                any |= own || below;
            }
            any
        }
        if !self.tree_rows.is_empty() {
            let mut pos = 0;
            let depth = self.tree_rows[0].depth;
            rollup(&mut self.tree_rows, &scopes, &mut pos, depth);
        }
    }

    /// Open a shell surface by its path (the palette, the Add
    /// Action picker, an action's Logs window).
    fn open_path(&mut self, path: &Path) {
        if *path == palette_path() {
            self.opening(Surface::Palette, None);
            self.palette_open = true;
            self.palette_query.clear();
            self.palette_selected = 0;
            self.recompute_palette_rows();
            return;
        }
        if *path == menu_path() {
            self.opening(Surface::Menu, None);
            return;
        }
        if let Some(popup) = TreePopup::from_path(path) {
            if self.page == PageKind::Macros
                && self.macro_view == MacroCenterKind::Tree
                && self.selected_macro.is_some()
            {
                self.opening(Surface::TreePopup, None);
                self.tree_popup = Some(popup);
            }
            return;
        }
        // The running program row's window picker: a Popup over
        // the program form (`data-editor-forms.md`).
        if path.segments().last() == Some(&Segment::Field("window-picker")) {
            if let Some(program) = path.segments().iter().find_map(|segment| match segment {
                Segment::Program(id) => Some(*id),
                _ => None,
            }) {
                self.open_window_picker(program);
            }
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Named("logs")))
        {
            if let Some(action_id) = path.segments().iter().find_map(|segment| match segment {
                Segment::Action(id) => Some(*id),
                _ => None,
            }) {
                self.opening(Surface::Logs, None);
                self.logs_action = Some(action_id);
                self.logs_open = true;
                self.logs_for = None;
                self.logs_query.clear();
                self.logs_expanded = None;
                self.logs_pinned = None;
                self.logs_hovered = None;
            }
            return;
        }
        // A reference field's picker button (`shell.md`): its
        // walk path sits under the action form (`page/form/…`);
        // the picker shows in the right panel while `ref_picker`
        // names its field, resolved against the selected draft.
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if path.segments().starts_with(form_prefix) {
            if let Some(action) = self.selected_action {
                self.ref_picker = Some(RefPicker {
                    action,
                    segments: path.segments()[form_prefix.len()..].to_vec(),
                    path: path.clone(),
                });
            }
        }
    }

    /// Show `page`, closing the surfaces of the page it leaves
    /// first when the page actually changes.
    fn show_page(&mut self, page: PageKind) {
        if page != self.page {
            self.close_page_surfaces();
            self.page = page;
        }
    }

    fn select(&mut self, path: &Path) {
        if self.page == PageKind::Data && self.select_data_path(path) {
            return;
        }
        match path.segments().last() {
            Some(Segment::Macro(id)) => self.select_macro(*id),
            Some(Segment::Action(id)) => {
                self.select_actions(vec![*id]);
            }
            Some(Segment::Index(index)) => {
                // A broken program's list row (Data page), likewise
                // by display-row index: it has no identity, only its
                // name; selecting it shows its Programs-tab centre.
                if self.page == PageKind::Data {
                    if let Some(ProgramListRow::Broken { name }) = self.program_rows.get(*index) {
                        self.selected_broken_program =
                            Some(EntityName::<kind::Program>::new(name.clone()));
                        self.selected_program = None;
                        self.selected_data = None;
                        self.data_draft = None;
                        self.selected_variant = None;
                        self.renaming_variant = None;
                        self.data_tab = DataTab::Programs;
                        self.data_rows.clear();
                    }
                    return;
                }
                // A broken macro's list row, by its display-row index:
                // it has no identity to target, only its name.
                if let Some(MacroListRow::Broken { name, .. }) = self.macro_rows.get(*index) {
                    let name = EntityName::<kind::Macro>::new(name.clone());
                    self.selected_broken = Some(name);
                    // Selecting it opens its YAML in the YAML Builder.
                    self.macro_view = MacroCenterKind::YamlBuilder;
                    self.selected_macro = None;
                    self.selected_action = None;
                    self.draft.clear();
                    self.tree_rows.clear();
                    self.rename_text.clear();
                }
            }
            Some(Segment::Variable(id)) => {
                self.selected_variable = Some(*id);
                self.var_draft = None;
                self.var_base = None;
                self.var_dirty = false;
            }
            Some(Segment::Named(name)) => {
                // A page tab: only landed pages can be selected (the tabs
                // offered are exactly those). Leaving a page closes its
                // surfaces first (shell.md, surfaces.md).
                if let Some(page) = PageKind::from_path_name(name) {
                    if PageKind::LANDED.contains(&page) {
                        self.show_page(page);
                    }
                }
                // A centre-view tab, likewise only for landed views.
                if let Some(kind) = MacroCenterKind::from_path_name(name) {
                    if MacroCenterKind::LANDED.contains(&kind) {
                        self.macro_view = kind;
                    }
                }
                // A settings section row.
                if let Some(section) = SettingsSection::from_path_name(name) {
                    self.selected_section = section;
                    if section == SettingsSection::Permissions {
                        // The first visit probes on its own, as
                        // the old panel did on paint.
                        self.maybe_start_permissions_probe();
                    }
                }
                // A Data Editor tab.
                if let Some(tab) = DataTab::from_path_name(name) {
                    self.data_tab = tab;
                    self.reset_tools();
                    if self
                        .selected_data
                        .is_some_and(|selection| !tab.lists(selection))
                    {
                        self.selected_data = None;
                        self.data_draft = None;
                        self.selected_variant = None;
                        self.renaming_variant = None;
                    }
                    self.recompute_program_rows();
                    self.recompute_data_rows();
                }
            }
            _ => {}
        }
    }

    fn edited(&mut self, path: &Path) {
        // The shell overlays (page-shell) own their Edited paths
        // on every page: the palette's search and picks, the
        // chooser's picks, the Logs window's controls.
        let named = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Named(n) if *n == name))
        };
        let field = |name: &'static str| {
            path.segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
        };
        let last_index = path
            .segments()
            .iter()
            .rev()
            .find_map(|segment| match segment {
                Segment::Index(index) => Some(*index),
                _ => None,
            });
        if self.tool_edited(path) {
            return;
        }
        if field("default-save") {
            return self.save_action_default();
        }
        if field("default-clear") {
            return self.clear_action_default();
        }
        if macro_setting_segments(path.segments()).is_some() {
            if field("record") {
                self.open_key_record(path);
            } else {
                self.meta_draft.measure();
            }
            return;
        }
        if named("palette") {
            if field("search") {
                self.palette_selected = 0;
                self.recompute_palette_rows();
            } else if let Some(index) = last_index {
                self.apply_palette_pick(index);
            }
            return;
        }
        if named("chooser") {
            if let Some(index) = last_index {
                if let Some(ChooserRow::Macro(name)) = self.chooser_rows.get(index).cloned() {
                    let name = EntityName::<kind::Macro>::new(name);
                    // The pick answers the whole chooser: a macro left
                    // queued would start by itself when this run ends.
                    self.close_surface(Surface::Chooser);
                    self.launch_named(&name, Launch::Hotkey);
                }
            }
            return;
        }
        if named("logs") {
            if field("log-clear") {
                if let Some(action_id) = self.logs_action {
                    self.core.platform.shared.log.clear_for(action_id);
                    self.logs_seen_len = 0;
                }
            } else if field("log-section") {
                if let Some(index) = last_index {
                    if !self.logs_collapsed.remove(&index) {
                        self.logs_collapsed.insert(index);
                    }
                }
            } else if field("log-image") {
                if let Some(index) = last_index {
                    self.logs_expanded = if self.logs_expanded == Some(index) {
                        None
                    } else {
                        Some(index)
                    };
                }
            } else if field("log-find") {
                let indices: Vec<usize> = path
                    .segments()
                    .iter()
                    .filter_map(|segment| match segment {
                        Segment::Index(index) => Some(*index),
                        _ => None,
                    })
                    .collect();
                if let [entry, find] = indices.as_slice() {
                    let pin = (*entry, *find);
                    self.logs_pinned = if self.logs_pinned == Some(pin) {
                        None
                    } else {
                        Some(pin)
                    };
                }
            }
            return;
        }
        if named("replace") {
            if field("replace-overwrite") {
                self.confirm_replace(Replace::Overwrite);
            } else if field("replace-clear") {
                self.confirm_replace(Replace::Clear);
            }
            return;
        }
        // The Data Editor's image picks (`data-editor-forms.md`):
        // the item and mask forms' Pick buttons start a pick on a
        // job; removing a mask's image asks first, like every
        // delete of saved data (`surfaces.md`).
        if field("variant-pick") {
            self.start_variant_pick();
            return;
        }
        if field("mask-pick") {
            self.start_mask_pick();
            return;
        }
        if field("mask-image-remove") {
            self.request_delete(path);
            return;
        }
        // The running program row and its window picker
        // (`data-editor-forms.md`): the filter refilters the
        // picker's rows, a pick writes the draft binding, Clear
        // empties it, and the folder reveals the draft path.
        if field("window-search") {
            self.recompute_window_rows();
            return;
        }
        if field("window-pick") {
            if let Some(index) = last_index {
                self.apply_window_pick(index);
            }
            return;
        }
        if field("running-clear") {
            self.clear_running_program();
            return;
        }
        if field("running-reveal") {
            self.reveal_program_folder();
            return;
        }
        // From the status line and from Settings.
        if field("intro-done") {
            return self.finish_intro();
        }
        if field("update-check") {
            return self.check_for_updates();
        }
        if field("update-install") {
            return self.install_update();
        }
        if field("update-restart") {
            return self.restart_for_update();
        }
        if field("update-dismiss") {
            return self.dismiss_update();
        }
        // The toolbar's panel toggles (`shell.md`): flip the saved
        // open state and tell the walk; the settled save at the end
        // of apply() persists it.
        for press in [ZoomPress::In, ZoomPress::Out, ZoomPress::Reset] {
            if field(view::overlays::zoom_field(press)) {
                return self.zoom(press);
            }
        }
        if field("left-panel-toggle") {
            self.core.settings.value.ui.left_panel_open =
                !self.core.settings.value.ui.left_panel_open;
            self.core.cx.set_panels(
                self.core.settings.value.ui.left_panel_open,
                self.core.settings.value.ui.right_panel_open,
            );
            return;
        }
        if field("right-panel-toggle") {
            self.core.settings.value.ui.right_panel_open =
                !self.core.settings.value.ui.right_panel_open;
            self.core.cx.set_panels(
                self.core.settings.value.ui.left_panel_open,
                self.core.settings.value.ui.right_panel_open,
            );
            return;
        }
        // The tree row menu's mutations (`action-tree.md`): Add
        // else, Hide else and Disable/Enable act on the named
        // action — its draft when it has one, else one commit.
        if field("add-else") || field("hide-else") || field("toggle-disabled") {
            if let Some(id) = path.segments().iter().find_map(|segment| match segment {
                Segment::Action(id) => Some(*id),
                _ => None,
            }) {
                if field("add-else") {
                    self.set_else_visible(id, true);
                } else if field("hide-else") {
                    self.set_else_visible(id, false);
                } else {
                    self.toggle_action_disabled(id);
                }
            }
            return;
        }
        // The key recorder (`recording-input.md`): a field's
        // Record button opens it; its prompt's Save/Cancel act on
        // the recording it opened.
        if field("key-record-save") {
            self.save_key_record();
            return;
        }
        if field("key-record-cancel") {
            self.cancel_key_record();
            return;
        }
        if field("record") {
            self.open_key_record(path);
            return;
        }
        if field("pick-screen") {
            self.open_screen_pick(path);
            return;
        }
        // A picker pick (`shell.md`): the index under the open
        // field's path names the option; write its wire text into
        // the draft field it resolved in.
        if let Some(open) = self.ref_picker.clone() {
            if path.segments().starts_with(open.path.segments()) {
                if let Some(Segment::Index(index)) = path.segments().last() {
                    let index = *index;
                    let segments = open.segments.clone();
                    let wire = {
                        use sqyre_ui::ViewCx as _;
                        let draft = self.draft.get();
                        draft
                            .and_then(|draft| ref_field_at(&draft.value.kind, &segments))
                            .and_then(|(kind, _, _)| {
                                self.core
                                    .cx
                                    .ref_options(kind)
                                    .into_iter()
                                    .nth(index)
                                    .map(|option| option.wire)
                            })
                    };
                    if let (Some(wire), Some(draft)) = (wire, self.draft.get_mut()) {
                        if set_ref_field(&mut draft.value.kind, &segments, &wire) {
                            self.draft.measure();
                        }
                    }
                }
                return;
            }
        }
        // The Settings page: its search, panic-key row and reload are
        // its own; live field edits need nothing here (the settled
        // save and problem sync run at the end of apply()).
        if self.page == PageKind::Settings {
            let has = |name: &'static str| {
                path.segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
            };
            if has("search") {
                self.recompute_settings_sections();
            } else if has("perm-refresh") {
                self.maybe_start_permissions_probe();
            } else if has("perm-share") || has("perm-revoke") || has("perm-shortcuts") {
                if has("perm-share") {
                    sqyre_probe::request_share_screen();
                } else if has("perm-revoke") {
                    if sqyre_probe::revoke_portal_grants() {
                        mark_portal_revoked(&mut self.permission_rows);
                        self.maybe_start_permissions_probe();
                    }
                } else {
                    sqyre_probe::open_system_shortcuts();
                }
            } else if has("panic-save") {
                if let Some(wire) = self.panic_captured.take() {
                    if let Some(key) = sqyre_domain::Key::try_parse(&wire) {
                        self.core.settings.value.runtime.panic_key =
                            Some(sqyre_persist::PanicKey::Key(key));
                    }
                }
                self.panic_capturing = false;
            } else if has("panic-off") {
                self.core.settings.value.runtime.panic_key = None;
            } else if has("settings-reload") {
                self.reload_library();
            } else if has("backup-now") {
                self.back_up(std::time::SystemTime::now());
            } else if has("backup-restore") {
                self.pick_backup();
            } else if has("backup-folder") {
                self.choose_backups_folder();
            } else if has("backup-folder-default") {
                self.set_backups_folder("");
            } else if has("data-folder-open") {
                self.reveal_data_folder();
            } else if has("restore-overwrite") {
                self.restore_backup(sqyre_persist::RestoreMode::Overwrite);
            } else if has("restore-merge") {
                self.restore_backup(sqyre_persist::RestoreMode::Merge);
            }
            return;
        }
        // The Data Editor: its search rows recompute their lists
        // (the items sort folds back into its persisted choice);
        // the name rows' text is bound in the view state; the macro
        // picker renames the button; every other edit (form fields,
        // canvases, atlas member edits) re-measures the data draft.
        if self.page == PageKind::Data {
            let has = |name: &'static str| {
                path.segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field(f) if *f == name))
            };
            if has("search") {
                if path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Named("list")))
                {
                    self.recompute_program_rows();
                } else {
                    if self.data_tab.entity_index() == DataTab::Items.entity_index() {
                        match self
                            .core
                            .settings
                            .value
                            .ui
                            .data_editor_items_sort
                            .effective()
                        {
                            sqyre_domain::CatalogItemSort::NameAsc
                            | sqyre_domain::CatalogItemSort::NameDesc => {
                                self.core.settings.value.ui.data_editor_items_sort =
                                    Retained::Known(match self.items_sort {
                                        SortDir::Ascending => {
                                            sqyre_domain::CatalogItemSort::NameAsc
                                        }
                                        SortDir::Descending => {
                                            sqyre_domain::CatalogItemSort::NameDesc
                                        }
                                    });
                            }
                            _ => {}
                        }
                    }
                    self.recompute_data_rows();
                }
                return;
            }
            if has("entity-name") || has("variant-name") {
                return;
            }
            if has("overlay-macro") {
                if let Some(pick) = self.overlay_macro_pick.take() {
                    self.rename_overlay_button(&pick);
                }
                return;
            }
            if let (Some(Segment::Field("show_when_found")), Some(DataDraft::OverlayButton(open))) =
                (path.segments().last(), &mut self.data_draft)
            {
                if let Some(gate) = &mut open.draft.value.show_when_found {
                    gate.interval = self.core.settings.value.overlay.gate_interval();
                }
            }
            self.measure_data();
            if matches!(self.data_draft, Some(DataDraft::Atlas(_))) {
                self.derive_data_images();
            }
            return;
        }
        // The macro list's search row: query or sort changed.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("search")))
        {
            self.recompute_macro_rows();
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("record-start")))
        {
            if self.running.is_some() {
                let scope = self
                    .selected_macro
                    .map(Path::macro_)
                    .unwrap_or_else(Path::root);
                self.core.report.error(scope, "Stop the run to record");
            } else if seed::ensure_temporary_program(
                &mut self.core.library.handle,
                &mut self.core.library.live_filters,
            )
            .is_ok()
                && self.has_hooks()
            {
                self.opening(Surface::Recording, None);
                self.core.platform.bridges.recording.arm();
            }
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("record-stop")))
        {
            self.core.platform.bridges.recording.on_escape();
            return;
        }
        // AI Builder buttons arrive as Edited at their fields.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("ai-generate")))
        {
            self.ai_prompt = self.build_ai_prompt();
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("ai-import")))
        {
            self.import_ai();
            return;
        }
        // A list group header toggled, or expand/collapse-all
        // flipped every group (the view already flipped the
        // collapsed set; the rows rebuild here).
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("hotkey-tags")))
        {
            self.recompute_macro_rows();
            self.bind_hotkeys();
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("group" | "groups")))
        {
            self.recompute_macro_rows();
            return;
        }
        // The variable form's fields (Variables view, no action
        // segment): dirty measure and the Number-start gate.
        if self.macro_view == MacroCenterKind::Variables
            && !path
                .segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Action(_)))
            && self.var_draft.is_some()
        {
            self.recompute_var_dirty();
            if let (Some(variable_id), Some(draft)) = (self.selected_variable, &self.var_draft) {
                let scope = variable_path(variable_id);
                self.core.report.problems.lock().retain_not_at(&scope);
                if !sqyre_validate::number_variable_start_ok(&draft.value) {
                    let name = self
                        .variable_rows
                        .iter()
                        .find(|row| row.id == variable_id)
                        .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                        .unwrap_or_else(|| EntityName::new(""));
                    self.core.report.problems.lock().error(
                        scope,
                        sqyre_validate::ValidateError::NumberVariableStart { name }.to_string(),
                    );
                }
            }
            return;
        }
        // The right panel's form fields: the selected action's.
        let form_prefix: &[Segment] = &[Segment::Named("page"), Segment::Named("form")];
        if !path.segments().starts_with(form_prefix) {
            return;
        }
        let Some(draft) = self.draft.get() else {
            return;
        };
        let scope = Path::action(draft.target().id());
        self.core.report.problems.lock().retain_not_at(&scope);
        if let Err(error) = self.validate_draft_value(&draft.value) {
            self.core
                .report
                .problems
                .lock()
                .error(scope, error.to_string());
        }
        self.draft.measure();
    }

    fn command_enabled(&self, path: &Path, command: Command) -> bool {
        let gate = self.gate();
        match command {
            Command::New => gate.may_change(),
            Command::Duplicate | Command::Rename => {
                // A Data Editor target by its path, else a macro.
                if let Some(target) = data_target_at(path) {
                    return self.data_command_may(target, command) && gate.may_change();
                }
                self.macro_at(path).is_some_and(|id| {
                    self.core
                        .library
                        .handle
                        .library()
                        .macros()
                        .by_id(id)
                        .is_some()
                }) && gate.may_change()
            }
            Command::Delete => {
                // A broken program's only command, a Data Editor
                // target's delete, a broken macro's only command,
                // and a loaded macro's delete with everything else.
                let broken_program = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field("broken-program")))
                    && self.selected_broken_program.is_some();
                if broken_program {
                    return gate.may_change();
                }
                if let Some(target) = data_target_at(path) {
                    return self.data_command_may(target, command) && gate.may_change();
                }
                // An action's delete: every one but the root loop, which
                // is the macro's own shape.
                if path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)))
                {
                    return !self.actions_at(path).is_empty() && gate.may_change();
                }
                // A declared variable's delete (the Variables view).
                let variable_id = path.segments().iter().find_map(|segment| match segment {
                    Segment::Variable(id) => Some(*id),
                    _ => None,
                });
                if let Some(variable_id) = variable_id {
                    let exists = self.selected_macro.is_some_and(|id| {
                        self.core
                            .library
                            .handle
                            .library()
                            .macros()
                            .by_id(id)
                            .is_some_and(|(_, macro_)| {
                                macro_.variable_decls.by_id(variable_id).is_some()
                            })
                    });
                    return exists && gate.may_change();
                }
                let loaded = self.macro_at(path).is_some_and(|id| {
                    self.core
                        .library
                        .handle
                        .library()
                        .macros()
                        .by_id(id)
                        .is_some()
                });
                let broken = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field("broken")))
                    && self.selected_broken.is_some();
                (loaded || broken) && gate.may_change()
            }
            Command::Move => self.keyboard_move(path).is_some() && gate.may_change(),
            Command::Copy => !self.actions_at(path).is_empty(),
            Command::Cut => !self.actions_at(path).is_empty() && gate.may_change(),
            Command::Save => {
                if self.page == PageKind::Macros && self.macro_view == MacroCenterKind::YamlBuilder
                {
                    return gate.may_change() && self.yaml_text != self.yaml_loaded_text;
                }
                // By path: an action's strip saves its draft, a macro's
                // strip the meta draft, a variable's strip the variable,
                // a Data Editor entity's or program's strip the data draft.
                if let Some(target) = data_target_at(path) {
                    let _ = target;
                    return self.data_dirty() && gate.may_change();
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.is_dirty() && gate.may_change()
                } else if has_variable {
                    self.var_draft.is_some() && self.var_dirty && gate.may_change()
                } else {
                    self.meta_draft.is_dirty() && gate.may_change()
                }
            }
            Command::Revert => {
                if data_target_at(path).is_some() {
                    return self.data_draft.is_some();
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.get().is_some()
                } else if has_variable {
                    self.var_draft.is_some()
                } else {
                    self.meta_draft.get().is_some()
                }
            }
            Command::Undo => gate.may_change() && gate.undo.can_undo,
            Command::Redo => gate.may_change() && gate.undo.can_redo,
            Command::RunMacro => {
                !gate.running
                    && self.macro_at(path).is_some_and(|id| {
                        self.macro_names
                            .iter()
                            .any(|(mid, _, runnable, _)| *mid == id && *runnable)
                    })
            }
            Command::StopRun => gate.running,
            Command::DismissWarnings => self
                .core
                .report
                .problems
                .lock()
                .iter()
                .any(|p| p.severity == Severity::Warning),
        }
    }

    fn run_command(&mut self, path: &Path, command: Command) {
        // Dispatch re-checks enablement: a command offered while disabled
        // (a shortcut, a palette entry, a stale menu) does nothing.
        if !self.command_enabled(path, command) {
            return;
        }
        match command {
            Command::RunMacro => self.launch_selected(),
            Command::StopRun => {
                self.restart = None;
                self.core.platform.bridges.stop.raise();
            }
            Command::Save => {
                if self.page == PageKind::Macros && self.macro_view == MacroCenterKind::YamlBuilder
                {
                    self.apply_yaml();
                    return;
                }
                if data_target_at(path).is_some() {
                    self.save_data();
                    return;
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.save_draft();
                } else if has_variable {
                    self.save_var();
                } else {
                    self.save_meta();
                }
            }
            Command::Revert => {
                if data_target_at(path).is_some() {
                    self.data_draft = None;
                    let scope = self.data_scope();
                    self.core.report.problems.lock().retain_not_at(&scope);
                    return;
                }
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.clear();
                    if let Some(id) = self.selected_action {
                        self.core
                            .report
                            .problems
                            .lock()
                            .retain_not_at(&Path::action(id));
                    }
                } else if has_variable {
                    self.var_draft = None;
                    self.var_base = None;
                    self.var_dirty = false;
                    if let Some(id) = self.selected_variable {
                        self.core
                            .report
                            .problems
                            .lock()
                            .retain_not_at(&variable_path(id));
                    }
                } else {
                    self.meta_draft.clear();
                    if let Some(id) = self.selected_macro {
                        self.core
                            .report
                            .problems
                            .lock()
                            .retain_not_at(&Path::macro_(id));
                    }
                }
            }
            Command::Undo => self.core.undo(),
            Command::Redo => self.core.redo(),
            Command::Rename => {
                if let Some(target) = data_target_at(path) {
                    self.rename_data(target);
                } else {
                    self.rename_selected(path);
                }
            }
            Command::Delete => self.request_delete(path),
            Command::Copy => {
                self.copy_actions(path);
            }
            Command::Cut => self.cut_actions(path),
            Command::New => {
                if self.page == PageKind::Data {
                    // The centre list's search row New makes an entity
                    // of the active tab; the program list's, a program.
                    if path
                        .segments()
                        .iter()
                        .any(|segment| matches!(segment, Segment::Named("center")))
                    {
                        self.new_data_entity(path);
                    } else {
                        self.new_program();
                    }
                    return;
                }
                // A picker pick names the type in its path; anything
                // else at the root is a new macro.
                let picked = path.segments().iter().find_map(|segment| match segment {
                    Segment::Named(name) => sqyre_domain::action_type_table()
                        .iter()
                        .find(|meta| meta.label == *name)
                        .map(|meta| meta.action_type),
                    _ => None,
                });
                match picked {
                    Some(action_type) => self.insert_action(action_type),
                    None => self.new_macro(),
                }
            }
            Command::Duplicate => {
                if let Some(target) = data_target_at(path) {
                    self.duplicate_data(target);
                } else {
                    self.duplicate_selected(path);
                }
            }
            Command::DismissWarnings => self.core.report.problems.lock().dismiss_warnings(),
            Command::Move => {
                if let Some(moved) = self.keyboard_move(path) {
                    self.move_actions(moved);
                }
            }
        }
    }
}

fn build_coord_geometries(
    library: &sqyre_persist::Library,
    data: &sqyre_persist::DataDir,
    primary: Option<Resolution>,
) -> sqyre_ui::CoordGeometries {
    use sqyre_domain::{Coordinates, NameKey};
    use sqyre_ui::{AreaGeometry, PointGeometry};

    fn pick<'a, T>(
        buckets: &'a std::collections::BTreeMap<Resolution, Coordinates>,
        primary: Option<Resolution>,
        mut at: impl FnMut(&'a Coordinates) -> Option<T>,
    ) -> Option<(Resolution, T)>
    where
        T: 'a,
    {
        let mut first = None;
        for (resolution, coordinates) in buckets {
            if let Some(found) = at(coordinates) {
                if Some(*resolution) == primary {
                    return Some((*resolution, found));
                }
                if first.is_none() {
                    first = Some((*resolution, found));
                }
            }
        }
        first
    }

    let mut geometries = sqyre_ui::CoordGeometries::new();
    for (_program_id, program_name, program) in library.programs().entries() {
        let mut area_names: Vec<(NameKey, &EntityName<kind::SearchArea>)> = Vec::new();
        let mut point_names: Vec<(NameKey, &EntityName<kind::Point>)> = Vec::new();
        for coordinates in program.coordinates.values() {
            for (_id, name, _area) in coordinates.search_areas.entries() {
                if !area_names.iter().any(|(key, _)| *key == *name.key()) {
                    area_names.push((name.key().clone(), name));
                }
            }
            for (_id, name, _point) in coordinates.points.entries() {
                if !point_names.iter().any(|(key, _)| *key == *name.key()) {
                    point_names.push((name.key().clone(), name));
                }
            }
        }
        for (_key, area_name) in &area_names {
            let Some((resolution, area)) = pick(&program.coordinates, primary, |coordinates| {
                coordinates
                    .search_areas
                    .entries()
                    .find(|(_id, name, _area)| name.key() == area_name.key())
                    .map(|(_id, _name, area)| area)
            }) else {
                continue;
            };
            let rect = (
                area.left_x.as_literal_i32(),
                area.top_y.as_literal_i32(),
                area.right_x.as_literal_i32(),
                area.bottom_y.as_literal_i32(),
            );
            let (Some(l), Some(t), Some(r), Some(b)) = rect else {
                continue;
            };
            let image = library
                .search_area_file(data, program_name.key(), area_name.key())
                .and_then(|path| std::fs::read(path).ok())
                .map(std::sync::Arc::from);
            geometries.insert_area(
                program_name,
                area_name,
                AreaGeometry {
                    monitor_size: (resolution.width.get(), resolution.height.get()),
                    rect: (l, t, r, b),
                    grid: (area.rows.get(), area.cols.get()),
                    image,
                },
            );
        }
        for (_key, point_name) in &point_names {
            let Some((resolution, point)) = pick(&program.coordinates, primary, |coordinates| {
                coordinates
                    .points
                    .entries()
                    .find(|(_id, name, _point)| name.key() == point_name.key())
                    .map(|(_id, _name, point)| point)
            }) else {
                continue;
            };
            let (Some(x), Some(y)) = (point.x.as_literal_i32(), point.y.as_literal_i32()) else {
                continue;
            };
            geometries.insert_point(
                program_name,
                point_name,
                PointGeometry {
                    monitor_size: (resolution.width.get(), resolution.height.get()),
                    point: (x, y),
                },
            );
        }
    }
    geometries
}

/// The tags whose macros' hotkeys the settings arm.
fn saved_hotkey_tags(settings: &Settings) -> Vec<TagName> {
    let saved = &settings.runtime.hotkey_tag_filters;
    saved.iter().map(TagName::new).collect()
}

/// The macro list's and the item list's saved order.
fn saved_sorts(settings: &Settings) -> (SortDir, SortDir) {
    let macros = match settings.ui.macro_sort.effective() {
        ListSort::Ascending => SortDir::Ascending,
        ListSort::Descending => SortDir::Descending,
    };
    let items = match settings.ui.data_editor_items_sort.effective() {
        sqyre_domain::CatalogItemSort::NameDesc => SortDir::Descending,
        _ => SortDir::Ascending,
    };
    (macros, items)
}

impl App for SqyreApp {
    type Root<'a> = ShellRootView<'a>;

    fn poll(&mut self) {
        self.adopt_overlay_run();
        self.poll_jobs();
        self.poll_tray();
        // Here, not in `apply`: keys and picks arrive from the hook
        // and the grab, in frames that raise no intent.
        self.poll_key_record();
        self.poll_screen_pick();
        self.refresh_if_changed();
        if let Some((started, events)) = self.core.platform.bridges.recording.take_finished() {
            self.ask_recorded(started, events);
        }
        let _ = self.core.platform.bridges.recording.take_cancelled();
        self.sync_overlay_frame();
        // Page-shell syncs: the probe job, the chooser queue, the
        // run Prompt's drafts, and the Logs window's follow.
        self.poll_permissions();
        self.drain_fired();
        self.sync_prompt();
        self.sync_logs();
        self.sync_window_picker();
        self.poll_window_picker();
        self.sync_image_pick();
        self.poll_image_pick();
        self.poll_tools();
        self.poll_backups(std::time::SystemTime::now());
        self.poll_updates(std::time::SystemTime::now());
        self.refresh_if_changed();
    }

    fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
        // The view says it again while the pointer stays.
        self.hovered_option = None;
        let palette_open_now = self.palette_open && !self.palette_seen_open;
        self.palette_seen_open = self.palette_open;
        let window_open_now = self.window_picker.is_some() && !self.window_picker_seen_open;
        self.window_picker_seen_open = self.window_picker.is_some();
        self.refresh_problem_flags();
        self.ensure_draft();
        self.ensure_meta_draft();
        self.ensure_var_draft();
        self.ensure_data_draft();
        if self.data_derived_for
            != Some(DataDerivationKey {
                program: self.selected_program,
                selection: self.selected_data,
                variant: self.selected_variant,
            })
        {
            self.derive_data_images();
            self.reset_tools();
        }
        self.run_tools();
        self.ensure_yaml_loaded();
        // The popups go with the toolbar they hang from.
        if self.page != PageKind::Macros
            || self.macro_view != MacroCenterKind::Tree
            || self.selected_macro.is_none()
            || self.core.platform.bridges.recording.status().is_some()
        {
            self.tree_popup = None;
        }
        let undo = if self.running.is_some() {
            sqyre_persist::UndoState::default()
        } else {
            self.gate().undo
        };
        let selected = self.selected_macro;
        let macro_path = selected.map(Path::macro_);
        let rename_enabled = macro_path
            .as_ref()
            .is_some_and(|path| self.command_enabled(path, Command::Rename));
        let confirm_delete = self
            .pending_delete
            .as_ref()
            .map(|pending| (pending.path.clone(), pending.message.clone()));
        let broken = self.selected_broken.as_ref().and_then(|name| {
            self.core
                .library
                .handle
                .library()
                .broken_macros()
                .iter()
                .find(|b| b.name() == name)
                .map(|b| (name.as_str().to_string(), b.error().to_string()))
        });
        let broken_delete_enabled = broken.is_some()
            && macro_path.is_none()
            && self.command_enabled(&broken_path(), Command::Delete);
        let can_run = selected.is_some_and(|id| {
            self.macro_names
                .iter()
                .any(|(mid, _, runnable, _)| *mid == id && *runnable)
        });
        let dirty = self.draft.is_dirty();
        let has_default = self.has_action_default();
        let (errors, warnings, first, newest_since) = {
            let problems = self.core.report.problems.lock();
            let errors = problems
                .iter()
                .filter(|p| p.severity == Severity::Error)
                .count();
            let warnings = problems
                .iter()
                .filter(|p| p.severity == Severity::Warning)
                .count();
            let newest = problems.iter().max_by_key(|p| p.since);
            (
                errors,
                warnings,
                newest.map(|p| p.message.clone()).unwrap_or_default(),
                newest.map_or(0, |p| p.since),
            )
        };
        let theme = self.current_theme();
        let data_tools = self.data_tools();
        let update = self.update_view();
        let update_notice = self.update_notice();
        let tree_selection = self.tree_selection();
        let run_highlight = self.run_highlight();
        if self.macro_view == MacroCenterKind::Variables {
            self.runtime_snapshot = self
                .core
                .platform
                .shared
                .live_vars
                .snapshot()
                .into_iter()
                .map(|(name, value)| (name.as_str().to_string(), value))
                .collect();
        }
        let yaml_can_apply = self.yaml_text != self.yaml_loaded_text && self.gate().writable;
        let yaml_apply_path = match &self.yaml_source {
            Some(YamlSource::Loaded(id)) => Path::macro_(*id),
            Some(YamlSource::Broken(_)) => broken_path(),
            None => Path::root(),
        };
        let yaml_apply_label = if self.yaml_source.is_some() {
            "Apply"
        } else {
            "Import"
        };
        // The Delete shortcut's target, taken before the Data
        // page's draft borrow below (data_scope reads the whole
        // app, which that borrow forbids).
        let selected_path = match self.page {
            PageKind::Macros if self.macro_view == MacroCenterKind::Variables => self
                .selected_variable
                .map(variable_path)
                .or_else(|| self.selected_macro.map(Path::macro_)),
            PageKind::Macros => self
                .selected_action
                .map(Path::action)
                .or_else(|| self.selected_macro.map(Path::macro_)),
            PageKind::Data => Some(self.data_scope()),
            PageKind::Settings => None,
        };
        // The reference picker, resolved before the Data page's
        // draft borrow below (it reads the whole app, which that
        // borrow forbids). Owned data only, so it can wait in a
        // local until the form below asks for it.
        let ref_picker = if self.macro_view == MacroCenterKind::Variables {
            None
        } else {
            self.ref_picker_view()
        };
        let data_page = if self.page == PageKind::Data {
            Some({
                let program_rename_enabled = self
                    .selected_program
                    .is_some_and(|id| self.command_enabled(&program_path(id), Command::Rename));
                let entity_path = self.data_scope();
                let entity_rename_enabled = self.data_draft.as_ref().is_some_and(|draft| {
                    !matches!(draft, DataDraft::Program(_) | DataDraft::OverlayButton(_))
                }) && self
                    .command_enabled(&entity_path, Command::Rename);
                let image_actions_enabled = self.gate().may_change() && self.image_pick.is_none();
                let variant_rename_enabled = match (
                    self.selected_program,
                    self.selected_data,
                    self.selected_variant,
                ) {
                    (Some(program), Some(DataSelection::Item(item)), Some(variant)) => self
                        .command_enabled(
                            &DataTarget::Variant(program, item, variant).path(),
                            Command::Rename,
                        ),
                    _ => false,
                };
                let broken_program = self.selected_broken_program.as_ref().and_then(|name| {
                    self.core
                        .library
                        .handle
                        .library()
                        .broken_programs()
                        .iter()
                        .find(|b| b.name() == name)
                        .map(|b| (name.as_str().to_string(), b.error().to_string()))
                });
                let broken_delete_enabled = broken_program.is_some()
                    && self.command_enabled(&broken_program_path(), Command::Delete);
                let monitor_size = self
                    .data_bucket
                    .map_or((1, 1), |bucket| (bucket.width.get(), bucket.height.get()));
                let variant_confirm = self
                    .pending_delete
                    .as_ref()
                    .filter(|pending| {
                        matches!(pending.path.segments().last(), Some(Segment::Variant(_)))
                    })
                    .map(|pending| (pending.path.clone(), pending.message.clone()));
                let mask_remove_confirm =
                    self.pending_delete
                        .as_ref()
                        .filter(|pending| {
                            pending.path.segments().iter().any(|segment| {
                                matches!(segment, Segment::Field("mask-image-remove"))
                            })
                        })
                        .map(|pending| (pending.path.clone(), pending.message.clone()));
                let data_confirm = self
                    .pending_delete
                    .as_ref()
                    .filter(|pending| {
                        pending.path == broken_program_path()
                            || pending
                                .path
                                .segments()
                                .iter()
                                .any(|segment| matches!(segment, Segment::Program(_)))
                    })
                    .map(|pending| (pending.path.clone(), pending.message.clone()));
                let dirty = self.data_dirty();
                // The running-program row's icon and picker,
                // resolved before the draft borrow below like the
                // reference picker (disjoint fields of `self`).
                let program_icon_view = match &self.program_icon {
                    Some(ProgramIcon::Window(icon)) => Some(ProcessIconView::Rgba(icon)),
                    Some(ProgramIcon::Saved(bytes)) => Some(ProcessIconView::Bytes(bytes)),
                    None => None,
                };
                let window_picker_view =
                    self.window_picker.as_mut().map(|picker| WindowPickerView {
                        query: &mut picker.query,
                        rows: &picker.rows,
                        loading: picker.loading,
                        error: picker.error.as_deref(),
                        fresh: window_open_now,
                    });
                let (body, program_form) = match &mut self.data_draft {
                    Some(DataDraft::Item(open)) => (
                        DataFormBody::Item(Box::new(ItemFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            draft: Some(&mut open.draft),
                            dirty,
                            variants: &self.variant_rows,
                            selected_variant: self.selected_variant,
                            renaming: &mut self.renaming_variant,
                            rename_text: &mut self.variant_rename_text,
                            variant_rename_enabled,
                            pick_enabled: image_actions_enabled,
                            image_bytes: self.item_image_bytes.clone(),
                            item_path: entity_path.clone(),
                            zoom: &mut self.item_zoom,
                            confirm_delete: variant_confirm,
                        })),
                        None,
                    ),
                    Some(DataDraft::Point(open)) => (
                        DataFormBody::Point(Box::new(PointFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::PointEditor {
                                point: &mut open.draft.value,
                                monitor_size,
                            }),
                            path: entity_path.clone(),
                            dirty,
                        })),
                        None,
                    ),
                    Some(DataDraft::SearchArea(open)) => (
                        DataFormBody::SearchArea(Box::new(SearchAreaFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::SearchAreaEditor {
                                area: &mut open.draft.value,
                                monitor_size,
                                image: self.area_image_bytes.clone(),
                            }),
                            path: entity_path.clone(),
                            dirty,
                        })),
                        None,
                    ),
                    Some(DataDraft::Mask(open)) => (
                        DataFormBody::Mask(Box::new(MaskFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            editor: Some(sqyre_ui::MaskEditor {
                                mask: &mut open.draft.value,
                                has_image: self.mask_has_image,
                                image_bytes: self.mask_image_bytes.as_deref(),
                                preview_bytes: self.mask_preview_bytes.as_deref(),
                                zoom: &mut self.mask_zoom,
                                scrim_state: &mut self.mask_scrim,
                            }),
                            path: entity_path.clone(),
                            dirty,
                            has_image: self.mask_has_image,
                            image_actions_enabled,
                            confirm_remove: mask_remove_confirm,
                        })),
                        None,
                    ),
                    Some(DataDraft::Atlas(open)) => (
                        DataFormBody::Atlas(Box::new(AtlasFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                entity_rename_enabled,
                            ),
                            draft: Some(&mut open.draft),
                            dirty,
                            member_paths: &self.atlas_member_paths,
                            candidates: &self.atlas_candidates,
                            path: entity_path.clone(),
                        })),
                        None,
                    ),
                    Some(DataDraft::OverlayButton(open)) => (
                        DataFormBody::OverlayButton(Box::new(OverlayButtonFormView {
                            draft: Some(&mut open.draft),
                            dirty,
                            path: entity_path.clone(),
                            current_macro: &self.overlay_current_macro,
                            macro_pick: &mut self.overlay_macro_pick,
                        })),
                        None,
                    ),
                    Some(DataDraft::Program(open)) => (
                        DataFormBody::None(""),
                        Some(ProgramFormView {
                            name: NameRowView::new(
                                &mut self.data_rename_text,
                                entity_path.clone(),
                                program_rename_enabled,
                            ),
                            draft: Some(&mut open.draft),
                            dirty,
                            icon: program_icon_view,
                            picker: window_picker_view,
                        }),
                    ),
                    None if self.data_tab == DataTab::ScreenCap => (
                        DataFormBody::ScreenCap(ScreenCapView {
                            cap: &mut self.screen_cap,
                            area: self.selected_data.is_some(),
                            may_change: image_actions_enabled,
                        }),
                        None,
                    ),
                    None if self.data_tab == DataTab::MatchCheck => (
                        DataFormBody::MatchCheck(MatchCheckToolView {
                            check: &mut self.match_check,
                            variants: &self.variant_rows,
                            selected_variant: self.selected_variant,
                        }),
                        None,
                    ),
                    None => (
                        DataFormBody::None(match self.data_tab {
                            DataTab::Programs | DataTab::ScreenCap | DataTab::MatchCheck => "",
                            DataTab::Items => "Select an item",
                            DataTab::Points => "Select a point",
                            DataTab::SearchAreas => "Select a search area",
                            DataTab::Masks => "Select a mask",
                            DataTab::Atlases => "Select an atlas",
                            DataTab::OverlayButtons => "Select an overlay button",
                        }),
                        None,
                    ),
                };
                let tab_index = self.data_tab.entity_index().unwrap_or(0);
                let sort: Option<&mut SortDir> = match self.data_tab {
                    DataTab::Programs => None,
                    DataTab::Items | DataTab::MatchCheck => match self
                        .core
                        .settings
                        .value
                        .ui
                        .data_editor_items_sort
                        .effective()
                    {
                        sqyre_domain::CatalogItemSort::NameAsc
                        | sqyre_domain::CatalogItemSort::NameDesc => Some(&mut self.items_sort),
                        _ => None,
                    },
                    _ => Some(&mut self.entity_sorts[tab_index]),
                };
                Box::new(DataPageView {
                    list: ProgramListView {
                        programs: &self.program_rows,
                        selected: self.selected_program,
                        selected_broken: self
                            .selected_broken_program
                            .as_ref()
                            .map(|name| name.as_str()),
                        query: &mut self.program_query,
                        sort: &mut self.program_sort,
                        tab: self.data_tab,
                    },
                    center: DataCenterView {
                        tab: self.data_tab,
                        rows: &self.data_rows,
                        item_icons: &self.core.library.item_icons,
                        selected_path: self
                            .selected_data
                            .zip(self.selected_program)
                            .map(|(selection, program)| selection.path(program)),
                        hovered: &mut self.hovered_row,
                        query: &mut self.entity_queries[tab_index],
                        sort,
                        program_selected: self.selected_program.is_some(),
                        program_form,
                        broken: broken_program,
                        broken_delete_enabled,
                        confirm_delete: data_confirm,
                    },
                    form: DataFormView { body },
                })
            })
        } else {
            None
        };
        // The Permissions rows' offered actions, derived only
        // when the section shows (portal session, shortcut state).
        let permission_views: Vec<PermissionRowView<'_>> = if self.page == PageKind::Settings
            && self.selected_section == SettingsSection::Permissions
        {
            let portal = sqyre_probe::portal_session();
            let shortcuts = sqyre_probe::system_shortcuts_button();
            self.permission_rows
                .iter()
                .map(|row| PermissionRowView {
                    row,
                    share_label: (portal && row.id == "screen_recording").then_some(
                        if row.status == sqyre_probe::PermStatus::Granted {
                            "Change shared screen"
                        } else {
                            "Share screen"
                        },
                    ),
                    show_revoke: portal && row.portal_revocable(),
                    shortcuts_label: (row.id == "global_shortcuts")
                        .then_some(shortcuts)
                        .flatten(),
                })
                .collect()
        } else {
            Vec::new()
        };
        let prompt_pending = self.prompt_service.pending();
        let recorded = self.pending_recording.is_some();
        let overlays = ShellOverlaysView {
            palette_open: self.palette_open,
            palette_open_now,
            palette_query: &mut self.palette_query,
            palette_rows: &self.palette_row_views,
            palette_selected: &mut self.palette_selected,
            chooser_rows: (!self.chooser_rows.is_empty()).then_some(self.chooser_rows.as_slice()),
            key_record: self
                .key_record
                .as_ref()
                .map(|record| view::overlays::KeyRecordView {
                    chord_text: if record.chord.is_empty() {
                        String::new()
                    } else {
                        Chord::new(&record.chord).to_string()
                    },
                    can_save: !record.chord.is_empty(),
                }),
            recorded: self
                .pending_recording
                .as_mut()
                .map(|recording| (recording.message.as_str(), &mut recording.review)),
            logs_open: &mut self.logs_open,
            logs: self.logs_action.map(|action_id| LogsWindowView {
                path: Path::action(action_id).child(Segment::Named("logs")),
                title: self.logs_title.clone(),
                rows: &self.logs_rows,
                query: &mut self.logs_query,
                expanded_image: self.logs_expanded,
                zoom_states: &mut self.logs_zoom_states,
                hovered: &mut self.logs_hovered,
            }),
            intro: self.intro.as_deref(),
            choice: self
                .pending_replace
                .as_ref()
                .map(|pending| ChoicePromptView::replace(&pending.message, &pending.lines))
                .or_else(|| {
                    let opened = self.backup.opened.as_ref()?;
                    Some(ChoicePromptView::restore(&opened.archive))
                }),
            prompt: prompt_pending.as_ref().map(|pending| RunPromptView {
                message: pending.message.clone(),
                questions: &self.prompt_questions,
                answers: &mut self.prompt_answers,
                cells: &mut self.prompt_cells,
                fresh: self.prompt_focus_pending,
            }),
            recording_keys: self.key_record.is_some()
                || self.core.platform.bridges.recording.status().is_some(),
            suspended: self.core.platform.bridges.recording.status().is_some()
                || self.intro.is_some()
                || self.pending_delete.is_some()
                || recorded
                || self.pending_replace.is_some()
                || self.backup.opened.is_some()
                || self.key_record.is_some(),
            popup_open: self.tree_popup.is_some(),
            running: self.running.is_some(),
            selected_path,
            tree_shown: self.page == PageKind::Macros && self.macro_view == MacroCenterKind::Tree,
            page: self.page,
        };
        // This frame's paint takes the fresh prompt's focus.
        self.prompt_focus_pending = false;
        Frame {
            root: ShellRootView {
                root: SqyreRoot {
                    toolbar: ToolbarView {
                        pages: PageKind::LANDED,
                        current: self.page,
                        selected_macro: macro_path.clone(),
                        running_macro: self
                            .running_macro
                            .as_ref()
                            .map(|name| name.as_str().to_string()),
                        can_run,
                        run_glow: self.core.settings.value.ui.run_button_glow,
                        undo,
                        left_open: self.core.settings.value.ui.left_panel_open,
                        right_open: self.core.settings.value.ui.right_panel_open,
                    },
                    status: StatusView {
                        errors,
                        warnings,
                        first,
                        newest_since,
                        seen_since: &mut self.status_seen,
                        update: update_notice,
                    },
                    page: match self.page {
                        PageKind::Macros => PageView::Macros(Box::new(MacroPageView {
                            list: MacroListView {
                                macros: &self.macro_rows,
                                selected,
                                selected_broken: self
                                    .selected_broken
                                    .as_ref()
                                    .map(|name| name.as_str()),
                                query: &mut self.macro_query,
                                sort: &mut self.macro_sort,
                                collapsed: &mut self.collapsed_groups,
                                hotkey_tags: &mut self.core.library.live_filters,
                                compact_headers: self
                                    .core
                                    .settings
                                    .value
                                    .ui
                                    .compact_program_headers,
                                macro_view: self.macro_view,
                            },
                            center: MacroCenterView {
                                rows: &self.tree_rows,
                                selected_actions: tree_selection,
                                run: run_highlight,
                                macro_path: macro_path.clone().unwrap_or_default(),
                                rename_text: &mut self.rename_text,
                                rename_enabled,
                                confirm_delete,
                                broken,
                                broken_delete_enabled,
                                popup: &mut self.tree_popup,
                                meta_dirty: self.meta_draft.is_dirty(),
                                meta: self.meta_draft.get_mut(),
                                view: self.macro_view,
                                yaml: YamlBuilderView {
                                    text: &mut self.yaml_text,
                                    apply_path: yaml_apply_path,
                                    apply_label: yaml_apply_label,
                                    can_apply: yaml_can_apply,
                                },
                                ai: AiBuilderView {
                                    draft: &mut self.ai_draft,
                                    prompt: &self.ai_prompt,
                                    import: &mut self.ai_import,
                                },
                                recording_events: self
                                    .core
                                    .platform
                                    .bridges
                                    .recording
                                    .status()
                                    .map(|status| status.events),
                                variables: VariablesCenterView {
                                    declared: &self.variable_rows,
                                    selected: self.selected_variable,
                                    runtime: &self.runtime_snapshot,
                                    builtins: &self.builtin_rows,
                                },
                            },
                            form: if self.macro_view == MacroCenterKind::Variables {
                                RightFormView::Variable(VariableFormView {
                                    draft: self.var_draft.as_mut(),
                                    variable_id: self.selected_variable,
                                    dirty: self.var_dirty,
                                })
                            } else if let Some(picker) = ref_picker {
                                RightFormView::RefPicker(picker)
                            } else {
                                RightFormView::Action(ActionFormView {
                                    draft: self.draft.get_mut(),
                                    action_id: self.selected_action,
                                    dirty,
                                    has_default,
                                })
                            },
                        })),
                        PageKind::Data => PageView::Data(data_page.expect("data page built above")),
                        PageKind::Settings => PageView::Settings(Box::new(SettingsPageView {
                            sections: &self.settings_sections,
                            selected: self.selected_section,
                            query: &mut self.settings_query,
                            settings: &mut self.core.settings.value,
                            panic_capturing: &mut self.panic_capturing,
                            panic_captured: &mut self.panic_captured,
                            data_tools,
                            update,
                            permissions: (self.selected_section == SettingsSection::Permissions)
                                .then_some(PermissionsView {
                                    rows: permission_views,
                                    only_needed: &mut self.permissions_only_needed,
                                    probing: self.permissions_probing,
                                    error: self.permissions_error.as_deref(),
                                }),
                            permissions_missing: self
                                .permission_rows
                                .iter()
                                .any(|row| row.status == sqyre_probe::PermStatus::Needed),
                        })),
                    },
                },
                overlays,
            },
            cx: &self.core.cx,
            theme,
        }
    }

    fn apply(&mut self, intents: Vec<Intent>) {
        for intent in intents {
            match intent {
                Intent::Select(path) => self.select(&path),
                Intent::Open(path) => self.open_path(&path),
                Intent::Close(path) => {
                    if self
                        .pending_delete
                        .as_ref()
                        .is_some_and(|pending| pending.path == path)
                    {
                        self.close_surface(Surface::DeletePrompt);
                    }
                    if path == palette_path() {
                        self.close_surface(Surface::Palette);
                    }
                    if self
                        .ref_picker
                        .as_ref()
                        .is_some_and(|picker| picker.path == path)
                    {
                        self.ref_picker = None;
                    }
                    if path == chooser_path() {
                        self.close_surface(Surface::Chooser);
                    }
                    if self
                        .window_picker
                        .as_ref()
                        .is_some_and(|picker| window_picker_path(picker.program) == path)
                    {
                        self.close_surface(Surface::WindowPicker);
                    }
                    if path == recorded_path() {
                        self.close_surface(Surface::Recorded);
                    }
                    if path == replace_path() {
                        self.close_surface(Surface::ReplacePrompt);
                    }
                    if path == restore_path() {
                        self.close_surface(Surface::RestorePrompt);
                    }
                    if path == run_prompt_path() {
                        self.close_surface(Surface::RunPrompt);
                    }
                    if path
                        .segments()
                        .iter()
                        .any(|segment| matches!(segment, Segment::Named("logs")))
                    {
                        self.close_surface(Surface::Logs);
                    }
                }
                Intent::Confirm(path) => {
                    if path == run_prompt_path() {
                        self.confirm_prompt();
                    } else if path == recorded_path() {
                        self.add_recorded();
                    } else {
                        self.confirm_delete(&path);
                    }
                }
                Intent::Run(path, command) => self.run_command(&path, command),
                Intent::Edited(path) => self.edited(&path),
                Intent::Preview(kind, wire) => self.hovered_option = Some((kind, wire)),
                Intent::SelectActions(ids) => self.select_actions(ids),
                Intent::Paste(text) => self.paste_actions(&text),
                Intent::MoveActions(moved) => self.move_actions(moved),
            }
            self.refresh_if_changed();
        }
        // The search row's sort toggle edits `macro_sort` in place during
        // the frame; fold it back into the persisted choice here.
        self.core.settings.value.ui.macro_sort = Retained::Known(match self.macro_sort {
            SortDir::Ascending => ListSort::Ascending,
            SortDir::Descending => ListSort::Descending,
        });
        self.sync_unknown_variable_warnings();
        self.sync_variable_names();
        self.sync_target_looks();
        // Hide the window while a capture is armed
        // (`recording-input.md`): off on Android, whose one
        // window is the pick's surface.
        let hide_for_recording = HIDE_FOR_RECORDING_SUPPORTED
            && self.core.settings.value.ui.hide_app_during_recording
            && (self.core.platform.bridges.screen_click.is_armed()
                || self.core.platform.bridges.recording.is_armed());
        self.core.cx.set_hidden_for_recording(hide_for_recording);
        self.sync_panic_key();
        self.sync_disk_logging();
        self.sync_run_feedback();
        self.sync_startup();
        self.sync_last_macro();
        if self
            .core
            .settings
            .save(&self.core.library.data_dir, &self.core.report)
        {
            self.push_detection_setting();
            self.overlay_dirty = true;
            self.recompute_program_rows();
        }
        // A settled settings change rebuilds the Android kit (its
        // run options changed); an unchanged batch rebuilds
        // nothing.
        if !self.shell_events.kit_is_current(&self.core.settings.value) {
            let kit = self.build_kit();
            let lookup = Arc::clone(&self.core.library.lookup);
            let settings = self.core.settings.value.clone();
            self.shell_events.refresh(kit, lookup, settings);
        }
        self.sync_settings_problems();
    }

    fn jobs(&self) -> &Jobs {
        &self.core.platform.jobs
    }
}

/// Android entry point, called by `android-activity` on its main
/// thread: the app-private folder is the home (there is no OS
/// home), so the app's data lives under it like the desktop
/// `~/.sqyre` does under a real home.
#[cfg(target_os = "android")]
#[expect(
    unsafe_code,
    reason = "android_main is the FFI entry NativeActivity calls by name; its no_mangle export is this crate's whole unsafe surface"
)]
#[unsafe(no_mangle)]
fn android_main(android_app: winit::platform::android::activity::AndroidApp) {
    let home = android_app
        .internal_data_path()
        .map(sqyre_persist::Home::at)
        .or_else(|| sqyre_persist::Home::from_env().ok());
    let Some(home) = home else {
        sqyre_ports::diag::note("android: could not find the home directory");
        return;
    };
    let data_dir = match home.data_dir() {
        Ok(data_dir) => data_dir,
        Err(error) => {
            sqyre_ports::diag::note(&format!(
                "android: could not resolve the data directory: {error}"
            ));
            return;
        }
    };
    sqyre_ports::diag::start(data_dir.logs());
    let app = match SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            sqyre_ports::diag::note(&format!("android: could not start: {error}"));
            return;
        }
    };
    let options = sqyre_ui::ShellOptions {
        app_id: "com.sqyre.app",
        ..sqyre_ui::ShellOptions::default()
    };
    if let Err(error) = sqyre_ui::run_android(options, app, android_app) {
        sqyre_ports::diag::note(&format!("android: {error}"));
    }
}
