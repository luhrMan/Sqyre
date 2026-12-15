#![forbid(unsafe_code)]

//! The next app (slice): root value, view state, intent dispatcher
//! and service wiring. It names no egui type; the renderer in
//! `sqyre-next-ui` draws and the shell drives frames.

mod catalog;
#[cfg(test)]
mod env;
mod recorder;
mod seed;
mod services;
mod view;

use std::collections::HashSet;
use std::sync::Arc;

use parking_lot::Mutex;
use sqyre_next_bridges::{Bridges, ContinueSource};
use sqyre_next_domain::{kind, Action, EntityId, EntityName, MacroMeta, Resolution, TagName};
use sqyre_next_executor::{Launch, RunError, RunKit};
use sqyre_next_persist::{
    DataDir, Draft, LibraryHandle, ListSort, LiveHolders, Op, PersistError, Retained, Settings,
};
use sqyre_next_ports::{InputError, MonitorLayout};
use sqyre_next_theme::{Palette, Theme};
use sqyre_next_ui::{
    name_matches, App, Command, Frame, FrameCx, Intent, JobId, Jobs, Path, Problems, Segment,
    Severity, SortDir,
};
use sqyre_next_validate::ValidateError;

use catalog::{build_ref_options, collect_live_filters, LibraryCatalog, LibraryLookup};
use services::{build_run_services, build_ui_services, AdapterSet, SharedSinks};
use view::{
    broken_path, variable_path, ActionFormView, AiBuilderView, MacroCenterKind, MacroCenterView,
    MacroListRow, MacroListView, MacroPageView, MetaFormView, PageKind, PageView, RightFormView,
    SettingsPageView, SettingsSection, SqyreRoot, StatusView, ToolbarView, VariableFormView,
    VariableRow, VariablesCenterView, YamlBuilderView,
};

/// What the YAML Builder's text was loaded from.
#[derive(Clone, PartialEq)]
enum YamlSource {
    Loaded(EntityId<kind::Macro>),
    Broken(EntityName<kind::Macro>),
}

/// A delete the user asked for, waiting on its confirm prompt. The ops
/// are rebuilt from the path on confirm and previewed again there.
struct PendingDelete {
    path: Path,
    message: String,
}

/// One action's wire bytes, for the draft-dirty measure.
fn wire_bytes(action: &Action) -> Vec<u8> {
    serde_yaml::to_string(action)
        .map(String::into_bytes)
        .unwrap_or_default()
}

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
    handle: LibraryHandle,
    data_dir: DataDir,
    live_filters: Vec<TagName>,
    bridges: Bridges,
    jobs: Jobs,
    adapters: AdapterSet,
    shared: SharedSinks,
    services: Arc<sqyre_next_ui::Services>,
    problems: Arc<Mutex<Problems>>,
    cx: FrameCx,
    lookup: Arc<LibraryLookup>,
    catalog: Arc<LibraryCatalog>,
    selected_macro: Option<EntityId<kind::Macro>>,
    selected_action: Option<EntityId<kind::Action>>,
    draft: Option<Draft<Action>>,
    draft_base: Option<Action>,
    /// Cached dirty measure over wire bytes (see `recompute_draft_dirty`).
    draft_dirty: bool,
    /// A delete awaiting its confirm prompt, with the message it shows.
    pending_delete: Option<PendingDelete>,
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
    /// The selected macro's meta draft and the base it edits.
    meta_draft: Option<Draft<MacroMeta>>,
    meta_base: Option<MacroMeta>,
    meta_dirty: bool,
    /// A selected macro that does not load, by its typed name.
    selected_broken: Option<EntityName<kind::Macro>>,
    /// List groups collapsed for this session, by joined segment keys.
    collapsed_groups: HashSet<String>,
    /// Whether the Add Action picker is open.
    add_action_open: bool,
    /// Which centre view shows now.
    macro_view: MacroCenterKind,
    /// The declared variable selected in the Variables view.
    selected_variable: Option<EntityId<kind::Variable>>,
    var_draft: Option<Draft<sqyre_next_domain::VariableDecl>>,
    var_base: Option<sqyre_next_domain::VariableDecl>,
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
    /// The OS hooks feeding the bridges, started lazily (recording
    /// is their first caller; dropping stops them).
    hooks: Option<sqyre_next_adapters::OsHooks>,
    hooks_tried: bool,
    /// The Settings section showing now, and the search over them.
    selected_section: SettingsSection,
    settings_query: String,
    settings_sections: Vec<SettingsSection>,
    /// Panic-key capture state (General section).
    panic_capturing: bool,
    panic_captured: Option<String>,
    /// Settings problems currently reported, by their walk path.
    reported_settings: Vec<(Path, String)>,
    /// Problems generation the row flags were last computed for.
    problem_gen: u64,
    /// Pop-once watermark for the status line (I17).
    status_seen: u64,
    /// The live primary monitor's resolution at load: geometry
    /// buckets recorded there win (the executor's placement rule).
    primary_resolution: Option<Resolution>,
    tree_rows: Vec<sqyre_next_ui::TreeRow>,
    recomputes: u64,
    /// The user's preferences, loaded at startup and saved when they
    /// settle (after each intent batch, when changed).
    settings: Settings,
    /// The settings as last saved to disk; a save happens only when
    /// `settings` differs from this.
    settings_saved: Settings,
    /// The settings as last attempted to save; a failed save is not
    /// retried until the settings change again.
    settings_attempted: Settings,
    /// Whether settings saving is blocked (the file did not load).
    settings_blocked: bool,
    /// The panic key last pushed to the bridges.
    pushed_panic: Option<Option<sqyre_next_domain::Key>>,
    /// The page showing now; the only "is it showing" state (no back stack).
    page: PageKind,
}

impl SqyreApp {
    /// Load the library at `data_dir`, seed General, and build the
    /// services. A library that did not load still opens (read-only,
    /// its error as a problem); only platform/input failure refuses.
    pub fn load(data_dir: &DataDir) -> Result<Self, StartupError> {
        let mut handle = LibraryHandle::load(data_dir);
        let adapters = AdapterSet::new()?;
        let primary_resolution = adapters.capture.primary_resolution();
        let bridges = Bridges::new(ContinueSource::Keys);
        let jobs = Jobs::new();
        let shared = SharedSinks::default();
        let mut live_filters = collect_live_filters(handle.library());
        let mut seed_error = seed::seed_general(&mut handle, &adapters.capture, &mut live_filters)
            .err()
            .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error = seed::ensure_temporary_program(&mut handle, &mut live_filters)
                .err()
                .map(|error| error.to_string());
        }
        let services = Arc::new(build_ui_services(&adapters, &bridges, &shared));
        let (settings, settings_error) = match Settings::load(data_dir) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let settings_blocked = settings_error.is_some();
        let macro_sort = match settings.ui.macro_sort.effective() {
            ListSort::Ascending => SortDir::Ascending,
            ListSort::Descending => SortDir::Descending,
        };
        let problems = Arc::new(Mutex::new(Problems::new()));
        let options = Arc::new(build_ref_options(handle.library()));
        let snapshot = handle.library().clone();
        let cx = FrameCx::new(services.clone(), problems.clone(), options.clone());
        let monitor_count = adapters.capture.monitors().len();
        let mut app = Self {
            handle,
            data_dir: data_dir.clone(),
            live_filters,
            bridges,
            jobs,
            adapters,
            shared,
            services,
            problems,
            cx,
            lookup: Arc::new(LibraryLookup::new(snapshot.clone())),
            catalog: Arc::new(LibraryCatalog::new(snapshot, data_dir.clone())),
            selected_macro: None,
            selected_action: None,
            draft: None,
            draft_base: None,
            draft_dirty: false,
            pending_delete: None,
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
            settings_saved: settings.clone(),
            settings_attempted: settings.clone(),
            settings,
            settings_blocked,
            pushed_panic: None,
            page: PageKind::Macros,
            meta_draft: None,
            meta_base: None,
            meta_dirty: false,
            selected_broken: None,
            collapsed_groups: HashSet::new(),
            add_action_open: false,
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
            hooks: None,
            hooks_tried: false,
            selected_section: SettingsSection::General,
            settings_query: String::new(),
            settings_sections: SettingsSection::ALL.to_vec(),
            panic_capturing: false,
            panic_captured: None,
            reported_settings: Vec::new(),
        };
        if let Some(error) = app.handle.load_error() {
            let message = error.to_string();
            app.problems.lock().error(Path::root(), message);
        }
        if let Some(message) = seed_error {
            app.problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
        if let Some(error) = settings_error {
            app.problems
                .lock()
                .error(Path::root(), format!("Settings did not load: {error}"));
        }
        app.sync_panic_key();
        app.sync_settings_problems();
        app.refresh_derived();
        Ok(app)
    }

    fn report(&self, scope: Path, message: impl Into<String>) {
        self.problems.lock().error(scope, message);
    }

    /// Push the settings' panic key to the bridges, but only when it
    /// changed: settings reach runtime objects on change, never per frame.
    fn sync_panic_key(&mut self) {
        let effective = self.settings.runtime.panic_key_effective();
        if self.pushed_panic != Some(effective) {
            self.bridges.panic_key.set(effective);
            self.pushed_panic = Some(effective);
        }
    }

    /// The app's look, built from the persisted appearance preferences:
    /// font sizes clamped at this point of use, the accent colour when
    /// it parses, else the brand palette.
    fn current_theme(&self) -> Theme {
        use sqyre_next_persist::settings::bounds;
        let ui = &self.settings.ui;
        let palette = match sqyre_next_domain::parse_hex_color(ui.accent_color.trim()) {
            Some([r, g, b, _]) => Palette::new(sqyre_next_theme::Color::rgb(r, g, b)),
            None => Palette::brand(),
        };
        let base = bounds::UI_FONT_SIZE.clamp(ui.ui_font_size) as f32;
        let mono = bounds::MONO_FONT_SIZE.clamp(ui.mono_font_size) as f32;
        Theme::new(palette, base, mono)
    }

    /// Recompute the visible settings sections from the search query
    /// (section label/keywords, or any field's label/help in it).
    fn recompute_settings_sections(&mut self) {
        fn specs(section: SettingsSection) -> &'static [sqyre_next_domain::FieldSpec] {
            match section {
                SettingsSection::General => {
                    <sqyre_next_persist::RuntimeSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Appearance => {
                    <sqyre_next_persist::UiSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Overlay => {
                    <sqyre_next_persist::OverlaySettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Sound => {
                    <sqyre_next_persist::SoundSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Data => {
                    <sqyre_next_persist::DataSettings as sqyre_next_domain::Fields>::FIELDS
                }
            }
        }
        let query = self.settings_query.clone();
        self.settings_sections = SettingsSection::ALL
            .iter()
            .copied()
            .filter(|section| {
                query.trim().is_empty()
                    || name_matches(&query, section.label())
                    || section.keywords().iter().any(|k| name_matches(&query, k))
                    || specs(*section).iter().any(|spec| {
                        name_matches(&query, spec.label) || name_matches(&query, spec.help)
                    })
            })
            .collect();
        if !self.settings_sections.contains(&self.selected_section) {
            if let Some(first) = self.settings_sections.first() {
                self.selected_section = *first;
            }
        }
    }

    /// Keep the settings problems in sync with the stored values:
    /// one problem per unusable row, at its field's walk path,
    /// removed when the value is fixed.
    fn sync_settings_problems(&mut self) {
        fn spec_for(
            section: SettingsSection,
            key: &str,
        ) -> Option<&'static sqyre_next_domain::FieldSpec> {
            let specs: &'static [sqyre_next_domain::FieldSpec] = match section {
                SettingsSection::General => {
                    <sqyre_next_persist::RuntimeSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Appearance => {
                    <sqyre_next_persist::UiSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Overlay => {
                    <sqyre_next_persist::OverlaySettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Sound => {
                    <sqyre_next_persist::SoundSettings as sqyre_next_domain::Fields>::FIELDS
                }
                SettingsSection::Data => {
                    <sqyre_next_persist::DataSettings as sqyre_next_domain::Fields>::FIELDS
                }
            };
            let _ = key;
            specs.iter().find(|spec| spec.key == key)
        }
        let desired: Vec<(Path, String)> = self
            .settings
            .unusable_rows()
            .iter()
            .filter_map(|row| {
                let (group, key) = row.field.split_once('.')?;
                let section = match group {
                    "runtime" => SettingsSection::General,
                    "ui" => SettingsSection::Appearance,
                    "overlay" => SettingsSection::Overlay,
                    "sound" => SettingsSection::Sound,
                    "data" => SettingsSection::Data,
                    _ => return None,
                };
                let advanced = spec_for(section, key).is_some_and(|spec| spec.advanced);
                let panel = if advanced { "advanced" } else { "basic" };
                // The walk path's field segment is the spec key; for
                // skipped fields (the panic key) it is the field name.
                let field_key: &'static str = spec_for(section, key)
                    .map(|spec| spec.key)
                    .unwrap_or_else(|| match key {
                        "panic_key" => "panic_key",
                        _ => "",
                    });
                if field_key.is_empty() {
                    return None;
                }
                Some((
                    Path::named("page")
                        .child(Segment::Named(panel))
                        .child(Segment::Field(field_key)),
                    row.message.clone(),
                ))
            })
            .collect();
        let mut problems = self.problems.lock();
        for (path, message) in &self.reported_settings {
            if !desired.contains(&(path.clone(), message.clone())) {
                problems.retain_not_at(path);
            }
        }
        for (path, message) in &desired {
            if !self
                .reported_settings
                .iter()
                .any(|(p, m)| p == path && m == message)
            {
                problems.retain_not_at(path);
                problems.error(path.clone(), message.clone());
            }
        }
        self.reported_settings = desired;
    }

    /// Reload the library from disk (Settings → Data): a fresh handle,
    /// re-seeded, with selection, drafts and caches reset against it.
    /// A file that still does not load keeps the current library.
    fn reload_library(&mut self) {
        let mut handle = LibraryHandle::load(&self.data_dir);
        if let Some(error) = handle.load_error() {
            let message = error.to_string();
            self.report(
                Path::named("page")
                    .child(Segment::Named("basic"))
                    .child(Segment::Field("reload")),
                format!("Library did not load: {message}"),
            );
            return;
        }
        let mut seed_error =
            seed::seed_general(&mut handle, &self.adapters.capture, &mut self.live_filters)
                .err()
                .map(|error| error.to_string());
        if seed_error.is_none() {
            seed_error = seed::ensure_temporary_program(&mut handle, &mut self.live_filters)
                .err()
                .map(|error| error.to_string());
        }
        self.handle = handle;
        self.selected_macro = None;
        self.selected_action = None;
        self.selected_broken = None;
        self.selected_variable = None;
        self.draft = None;
        self.draft_base = None;
        self.draft_dirty = false;
        self.meta_draft = None;
        self.meta_base = None;
        self.meta_dirty = false;
        self.var_draft = None;
        self.var_base = None;
        self.var_dirty = false;
        self.pending_delete = None;
        self.yaml_source = None;
        if let Some(message) = seed_error {
            self.problems
                .lock()
                .error(Path::root(), format!("Could not seed General: {message}"));
        }
        self.refresh_derived();
    }

    /// Save the settings when they settled: after an applied intent
    /// batch, only when they differ from the last save — and once per
    /// distinct value, so a failing save is reported once, not per frame.
    fn save_settings_if_changed(&mut self) {
        if self.settings_blocked
            || self.settings == self.settings_saved
            || self.settings == self.settings_attempted
        {
            return;
        }
        self.settings_attempted = self.settings.clone();
        match self.settings.save(&self.data_dir) {
            Ok(()) => self.settings_saved = self.settings.clone(),
            Err(error) => self.report(Path::root(), format!("Failed to save settings: {error}")),
        }
    }

    fn poll_jobs(&mut self) {
        let Some(id) = self.running else {
            return;
        };
        if !self.jobs.is_done(id) {
            return;
        }
        let result = self.jobs.drain::<Result<(), RunError>>(id);
        self.running = None;
        self.running_macro = None;
        let scope = self
            .running_macro_id
            .map(Path::macro_)
            .unwrap_or_else(Path::root);
        self.running_macro_id = None;
        match result {
            Some(Ok(())) => {}
            Some(Err(error)) => self.report(scope, error.to_string()),
            None => self.report(scope, "the run result was lost"),
        }
    }

    fn ensure_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            return;
        };
        if self
            .draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == action_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Action>(action_id) else {
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
            self.selected_action = None;
            return;
        };
        match library.draft::<Action>(target) {
            Some(draft) => {
                self.draft_base = Some(draft.value.clone());
                self.draft = Some(draft);
                self.recompute_draft_dirty();
            }
            None => {
                self.draft = None;
                self.draft_base = None;
                self.draft_dirty = false;
                self.selected_action = None;
            }
        }
    }

    /// Whether the draft's wire bytes differ from its base's, so a
    /// case-only rename counts as a change. Cached and recomputed when
    /// the draft changes (`Edited`), never encoded per frame.
    fn recompute_draft_dirty(&mut self) {
        self.draft_dirty = match (&self.draft, &self.draft_base) {
            (Some(draft), Some(base)) => wire_bytes(&draft.value) != wire_bytes(base),
            _ => false,
        };
    }

    fn ensure_meta_draft(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        if self
            .meta_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == macro_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Macro>(macro_id) else {
            self.meta_draft = None;
            self.meta_base = None;
            self.meta_dirty = false;
            return;
        };
        match library.draft::<MacroMeta>(target) {
            Some(draft) => {
                self.meta_base = Some(draft.value.clone());
                self.meta_draft = Some(draft);
                self.recompute_meta_dirty();
            }
            None => {
                self.meta_draft = None;
                self.meta_base = None;
                self.meta_dirty = false;
            }
        }
    }

    /// The meta draft's dirty measure, over wire bytes like the action's.
    fn recompute_meta_dirty(&mut self) {
        self.meta_dirty = match (&self.meta_draft, &self.meta_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    fn ensure_var_draft(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        if self
            .var_draft
            .as_ref()
            .is_some_and(|draft| draft.target().id() == variable_id)
        {
            return;
        }
        let library = self.handle.library();
        let Some(target) = library.target::<kind::Variable>(variable_id) else {
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
            return;
        };
        match library.draft::<sqyre_next_domain::VariableDecl>(target) {
            Some(draft) => {
                self.var_base = Some(draft.value.clone());
                self.var_draft = Some(draft);
                self.recompute_var_dirty();
            }
            None => {
                self.var_draft = None;
                self.var_base = None;
                self.var_dirty = false;
            }
        }
    }

    fn recompute_var_dirty(&mut self) {
        self.var_dirty = match (&self.var_draft, &self.var_base) {
            (Some(draft), Some(base)) => {
                serde_yaml::to_string(&draft.value).unwrap_or_default()
                    != serde_yaml::to_string(base).unwrap_or_default()
            }
            _ => false,
        };
    }

    fn save_var(&mut self) {
        let Some(variable_id) = self.selected_variable else {
            return;
        };
        if !self.var_dirty {
            return;
        }
        // The Number-start check is this draft's own gate: an unusable
        // start keeps the draft for fixing (the walk shows the row's
        // problem; saving elsewhere would not rewrite it either way).
        if let Some(draft) = &self.var_draft {
            if !sqyre_next_validate::number_variable_start_ok(&draft.value) {
                let name = self
                    .variable_rows
                    .iter()
                    .find(|row| row.id == variable_id)
                    .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                    .unwrap_or_else(|| EntityName::new(""));
                self.report(
                    variable_path(variable_id),
                    sqyre_next_validate::ValidateError::NumberVariableStart { name }.to_string(),
                );
                return;
            }
        }
        let Some(draft) = self.var_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = variable_path(variable_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.var_base = None;
                self.refresh_derived();
                self.ensure_var_draft();
            }
            false => {
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Variable>(variable_id) {
                    if let Some(mut fresh) =
                        library.draft::<sqyre_next_domain::VariableDecl>(target)
                    {
                        self.var_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.var_draft = Some(fresh);
                        self.recompute_var_dirty();
                    }
                }
            }
        }
    }

    /// Load the YAML Builder's text for the current selection when it
    /// changed (a loaded macro's document, a broken macro as written,
    /// or a blank document to import).
    fn ensure_yaml_loaded(&mut self) {
        if self.macro_view != MacroCenterKind::YamlBuilder {
            return;
        }
        let source = match &self.selected_broken {
            Some(name) => Some(YamlSource::Broken(name.clone())),
            None => self.selected_macro.map(YamlSource::Loaded),
        };
        if source == self.yaml_source {
            return;
        }
        let text = match &source {
            Some(YamlSource::Loaded(id)) => self
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, macro_)| {
                    sqyre_next_serialize::encode_macro_document(name, macro_).unwrap_or_default()
                })
                .unwrap_or_default(),
            Some(YamlSource::Broken(name)) => self
                .handle
                .library()
                .broken_macros()
                .iter()
                .find(|b| b.name() == name)
                .and_then(|entry| entry.yaml_text().ok())
                .map(|value_text| {
                    // The document as written: its name, then its value.
                    format!("name: {}\n{value_text}", name.as_str())
                })
                .unwrap_or_default(),
            None => sqyre_next_serialize::encode_macro_document(
                &EntityName::<kind::Macro>::new("New Macro"),
                &sqyre_next_domain::Macro::with_meta(MacroMeta::default()),
            )
            .unwrap_or_default(),
        };
        self.yaml_text = text.clone();
        self.yaml_loaded_text = text;
        self.yaml_source = source;
    }

    /// Apply the YAML Builder's text: decode and check it, then commit
    /// the whole document as one step (replace, repair, or import).
    fn apply_yaml(&mut self) {
        let source = self.yaml_source.clone();
        let scope = match &source {
            Some(YamlSource::Loaded(id)) => Path::macro_(*id),
            Some(YamlSource::Broken(_)) => broken_path(),
            None => Path::root(),
        };
        let (decoded_name, decoded) =
            match sqyre_next_serialize::decode_macro_document(&self.yaml_text) {
                Ok(decoded) => decoded,
                Err(error) => {
                    self.report(scope, format!("YAML: {error}"));
                    return;
                }
            };
        if let Err(error) = sqyre_next_validate::validate_macro(&decoded) {
            self.report(scope, format!("YAML: {error}"));
            return;
        }
        let source_name: Option<EntityName<kind::Macro>> = match &source {
            Some(YamlSource::Loaded(id)) => self
                .handle
                .library()
                .macros()
                .by_id(*id)
                .map(|(name, _)| name.clone()),
            Some(YamlSource::Broken(name)) => Some(name.clone()),
            None => None,
        };
        // A replacement under a name another macro holds is refused;
        // an import under a taken name is uniquified free by persist.
        if let Some(src) = &source_name {
            if decoded_name.key() != src.key() {
                if let Some(holder) = self.handle.library().macro_holding(decoded_name.key()) {
                    self.report(
                        scope,
                        format!("A macro named {} already exists", holder.as_str()),
                    );
                    return;
                }
            }
        }
        let op = Op::replace_macro_document(source_name, decoded_name.clone(), decoded);
        if self.commit_ops(vec![op], &scope) {
            self.selected_broken = None;
            if let Some(id) = self.handle.library().macros().id(decoded_name.key()) {
                self.selected_macro = Some(id);
            }
            self.yaml_source = None;
            self.refresh_derived();
        }
    }

    /// Start the OS hooks over the bridges, once, lazily (recording
    /// is their first caller here; macro chords drain in step 4).
    fn ensure_hooks(&mut self) -> bool {
        if self.hooks.is_some() {
            return true;
        }
        if self.hooks_tried {
            return false;
        }
        self.hooks_tried = true;
        match sqyre_next_adapters::OsHooks::start(
            self.bridges.clone(),
            Arc::new(|_fired| {}),
            Arc::new(|_error| {}),
        ) {
            Ok(hooks) => {
                self.hooks = Some(hooks);
                true
            }
            Err(error) => {
                self.report(Path::root(), format!("Global hooks did not start: {error}"));
                false
            }
        }
    }

    /// A finished recording becomes actions (and their Temporary
    /// points) inserted at the selected place, as one commit.
    fn insert_recorded(
        &mut self,
        started: std::time::Instant,
        events: &[sqyre_next_bridges::RecordEvent],
    ) {
        use sqyre_next_domain::{MonitorSlot, NameKey, ScalarValue};
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let thresholds = recorder::Thresholds {
            wait_ms: i64::from(self.settings.runtime.record_wait_threshold_ms),
            move_min_px: self.settings.runtime.record_move_min_distance,
            tap_max_ms: i64::from(self.settings.runtime.record_tap_max_ms),
        };
        let library = self.handle.library().clone();
        let used_names: HashSet<String> = library
            .program(&NameKey::of(sqyre_next_domain::TEMPORARY_PROGRAM))
            .map(|program| {
                program
                    .coordinates
                    .values()
                    .flat_map(|bucket| {
                        bucket
                            .points
                            .entries()
                            .map(|(_, name, _)| name.as_str().to_string())
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (actions, points) =
            recorder::events_to_actions(events, started, &thresholds, &used_names);
        if actions.is_empty() {
            return;
        }
        let root = library
            .macros()
            .by_id(macro_id)
            .map(|(_, macro_)| macro_.root.clone())
            .expect("selected macro");
        let (list, base_slot) = self.insert_place(&root);
        // Created actions get fresh identities when the commit applies
        // them, so later inserts cannot slot After an earlier insert;
        // they slot Before the sibling that already followed the place.
        let rest_slot = match base_slot {
            sqyre_next_domain::InsertSlot::After(sibling) => {
                sqyre_next_domain::InsertSlot::Before(sibling)
            }
            other => other,
        };
        let mut slot = base_slot;
        let mut ops: Vec<Op> = Vec::new();
        if !points.is_empty() {
            let Some(temp_target) = library
                .programs()
                .id(&NameKey::of(sqyre_next_domain::TEMPORARY_PROGRAM))
                .and_then(|id| library.target::<kind::Program>(id))
            else {
                self.report(
                    Path::macro_(macro_id),
                    "The Temporary program is missing, so the recording was not inserted",
                );
                return;
            };
            let monitors = self.adapters.capture.monitors();
            let resolution = self
                .primary_resolution
                .or_else(|| monitors.first().and_then(|m| m.resolution()))
                .unwrap_or(sqyre_next_domain::Resolution::new(
                    std::num::NonZeroU32::new(1920).expect("1920 nonzero"),
                    std::num::NonZeroU32::new(1080).expect("1080 nonzero"),
                ));
            for point in &points {
                // Absolute desktop pixels to the monitor-relative point
                // the catalog stores, on the monitor holding it (else
                // the nearest, clamped inside).
                let (index, rect) = monitors
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (i, m.rect))
                    .find(|(_, r)| {
                        point.x >= r.x
                            && point.x < r.x + r.w.max(1)
                            && point.y >= r.y
                            && point.y < r.y + r.h.max(1)
                    })
                    .unwrap_or_else(|| {
                        monitors
                            .iter()
                            .enumerate()
                            .map(|(i, m)| (i, m.rect))
                            .min_by_key(|(_, r)| {
                                let dx = (point.x - r.x).max(r.x + r.w - point.x).max(0);
                                let dy = (point.y - r.y).max(r.y + r.h - point.y).max(0);
                                dx.abs() + dy.abs()
                            })
                            .unwrap_or((0, sqyre_next_ports::DesktopRect::new(0, 0, 1920, 1080)))
                    });
                let rel_x = (point.x - rect.x).clamp(0, rect.w.max(1) - 1);
                let rel_y = (point.y - rect.y).clamp(0, rect.h.max(1) - 1);
                ops.push(Op::create::<sqyre_next_domain::Point>(
                    sqyre_next_persist::InProgram {
                        program: temp_target,
                        at: resolution,
                        name: EntityName::<kind::Point>::new(point.name.clone()),
                    },
                    sqyre_next_domain::Point {
                        monitor: MonitorSlot::new(
                            std::num::NonZeroU32::new(u32::try_from(index + 1).unwrap_or(1))
                                .expect("monitor index is positive"),
                        ),
                        x: ScalarValue::Int(i64::from(rel_x)),
                        y: ScalarValue::Int(i64::from(rel_y)),
                    },
                ));
            }
        }
        for action in &actions {
            ops.push(Op::create::<Action>(
                sqyre_next_persist::InTree { parent: list, slot },
                action.clone(),
            ));
            slot = rest_slot;
        }
        let scope = Path::macro_(macro_id);
        if self.commit_ops(ops, &scope) {
            self.refresh_derived();
            self.selected_action = Some(actions[0].id);
        }
    }

    /// The AI Builder's prompt: the description, the action table,
    /// the catalog's entities, and the document shape to return.
    fn build_ai_prompt(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let _ = writeln!(
            out,
            "Write one Sqyre macro as a single YAML document. Reply with only the YAML, no markdown fences.\n"
        );
        let _ = writeln!(out, "Describe the macro:\n{}\n", self.ai_draft.trim());
        let _ = writeln!(out, "Available actions (type, what it does):");
        for meta in sqyre_next_domain::action_type_table() {
            let _ = writeln!(out, "- {}: {}", meta.label, meta.description);
        }
        let _ = writeln!(out, "\nPrograms and their entities (Program~Name):");
        let library = self.handle.library();
        for (program_name, program) in library.programs().iter() {
            let mut entities: Vec<String> = Vec::new();
            for (name, _) in program.items.iter() {
                entities.push(format!("{}~{}", program_name.as_str(), name.as_str()));
            }
            let mut points: Vec<String> = Vec::new();
            let mut areas: Vec<String> = Vec::new();
            for coordinates in program.coordinates.values() {
                for (name, _) in coordinates.points.iter() {
                    let entity = format!("{}~{}", program_name.as_str(), name.as_str());
                    if !points.contains(&entity) {
                        points.push(entity);
                    }
                }
                for (name, _) in coordinates.search_areas.iter() {
                    let entity = format!("{}~{}", program_name.as_str(), name.as_str());
                    if !areas.contains(&entity) {
                        areas.push(entity);
                    }
                }
            }
            entities.append(&mut points);
            entities.append(&mut areas);
            entities.sort();
            let _ = writeln!(out, "- {}: {}", program_name.as_str(), entities.join(", "));
        }
        let names: Vec<&str> = self
            .macro_names
            .iter()
            .map(|(_, name, _, _)| name.as_str())
            .collect();
        let _ = writeln!(
            out,
            "\nExisting macro names (choose a different name for the new macro): {}",
            names.join(", ")
        );
        out.push_str(
            "\nThe document is one macro: `name: <the macro's name>` first, then \
             `root:` a loop (`type: loop`, `subactions: [...]`), then optional \
             `globaldelay`, `keyboarddelay`, `mousedelay`, `hotkey`, `tags` and \
             `variables:`. Actions nest under `subactions:` (and `elseactions:` \
             where an Else branch is enabled).",
        );
        out
    }

    /// Import the AI reply: decode (a whole `db.yaml` is refused —
    /// a document decoder reads one macro document, no name at the
    /// top level of a database), validate, and commit it as a new
    /// macro under a free name, then select it in the tree view.
    fn import_ai(&mut self) {
        let (decoded_name, decoded) =
            match sqyre_next_serialize::decode_macro_document(&self.ai_import) {
                Ok(decoded) => decoded,
                Err(error) => {
                    self.report(Path::root(), format!("AI import: {error}"));
                    return;
                }
            };
        if let Err(error) = sqyre_next_validate::validate_macro(&decoded) {
            self.report(Path::root(), format!("AI import: {error}"));
            return;
        }
        let before: HashSet<EntityId<kind::Macro>> =
            self.macro_names.iter().map(|(id, _, _, _)| *id).collect();
        let op = Op::replace_macro_document(None, decoded_name, decoded);
        if self.commit_ops(vec![op], &Path::root()) {
            self.ai_import.clear();
            self.refresh_derived();
            if let Some((id, _, _, _)) = self
                .macro_names
                .iter()
                .find(|(id, _, _, _)| !before.contains(id))
            {
                self.selected_macro = Some(*id);
                self.selected_broken = None;
                self.selected_action = None;
                self.macro_view = MacroCenterKind::Tree;
            }
        }
    }

    fn save_meta(&mut self) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        if !self.meta_dirty {
            return;
        }
        // No whole-macro validation gate here: a macro may be unrunnable
        // for reasons outside its meta (its actions), and persist keeps
        // that as its check, not a refused commit. The meta fields are
        // bounded widgets; preview refuses what is truly refused.
        let Some(draft) = self.meta_draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::macro_(macro_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.meta_base = None;
                self.refresh_derived();
                self.ensure_meta_draft();
            }
            false => {
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Macro>(macro_id) {
                    if let Some(mut fresh) = library.draft::<MacroMeta>(target) {
                        self.meta_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.meta_draft = Some(fresh);
                        self.recompute_meta_dirty();
                    }
                }
            }
        }
    }

    /// Rebuild every derived cache from the library. Called on a
    /// commit (and once at load), never per frame.
    fn refresh_derived(&mut self) {
        self.recomputes += 1;
        let library = self.handle.library().clone();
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
            self.draft = None;
            self.draft_base = None;
            self.draft_dirty = false;
        }
        if let Some(id) = self.selected_macro {
            if let Some((name, _)) = library.macros().by_id(id) {
                self.rename_text = name.as_str().to_string();
            }
        }
        self.recompute_macro_rows();
        self.tree_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| view::build_tree_rows(&macro_.root))
            .unwrap_or_default();
        if let Some(action_id) = self.selected_action {
            let current = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .and_then(|(_, macro_)| macro_.root.find_by_id(action_id).cloned());
            match current {
                None => {
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                }
                Some(current) => {
                    // The action changed under an open draft (another
                    // commit, undo, a reload): rebase the draft onto the
                    // new base, keeping the user's edits, and say so once.
                    if self.draft.is_some()
                        && self
                            .draft_base
                            .as_ref()
                            .is_some_and(|base| base != &current)
                    {
                        self.draft_base = Some(current);
                        self.recompute_draft_dirty();
                        self.problems.lock().warning(
                            Path::action(action_id),
                            "This action changed elsewhere; your edits still apply on top of the new version",
                        );
                    }
                }
            }
        }
        // The meta draft rebases like the action draft when its base moved.
        if self.meta_draft.is_some() {
            if let Some(current) = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .map(|(_, macro_)| macro_.meta.clone())
            {
                if self.meta_base.as_ref().is_some_and(|base| base != &current) {
                    let macro_path = Path::macro_(
                        self.meta_draft
                            .as_ref()
                            .expect("draft checked above")
                            .target()
                            .id(),
                    );
                    self.meta_base = Some(current);
                    self.recompute_meta_dirty();
                    self.problems.lock().warning(
                        macro_path,
                        "This macro's settings changed elsewhere; your edits still apply on top of the new version",
                    );
                }
            } else {
                self.meta_draft = None;
                self.meta_base = None;
                self.meta_dirty = false;
            }
        }
        // Declared-variable rows for the selected macro, with the
        // Number-start problem marked per row.
        self.variable_rows = self
            .selected_macro
            .and_then(|id| library.macros().by_id(id))
            .map(|(_, macro_)| {
                macro_
                    .variable_decls
                    .entries()
                    .map(|(id, name, decl)| VariableRow {
                        id,
                        name: name.as_str().to_string(),
                        kind_label: decl.type_.label().to_string(),
                        problem: !sqyre_next_validate::number_variable_start_ok(decl),
                    })
                    .collect()
            })
            .unwrap_or_default();
        if self
            .selected_variable
            .is_some_and(|id| !self.variable_rows.iter().any(|row| row.id == id))
        {
            self.selected_variable = None;
            self.var_draft = None;
            self.var_base = None;
            self.var_dirty = false;
        }
        self.builtin_rows = sqyre_next_domain::builtin_variable_catalog(self.monitor_count)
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
                    self.problems.lock().warning(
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
        self.live_filters = collect_live_filters(&library);
        self.lookup = Arc::new(LibraryLookup::new(library.clone()));
        self.catalog = Arc::new(LibraryCatalog::new(library.clone(), self.data_dir.clone()));
        let options = Arc::new(build_ref_options(&library));
        let geometries = Arc::new(build_coord_geometries(&library, self.primary_resolution));
        self.cx = FrameCx::with_geometries(
            self.services.clone(),
            self.problems.clone(),
            options,
            geometries,
        );
        self.refresh_problem_flags();
    }

    /// Recompute the tree and list problem flags when the problems
    /// generation moved (I17: a problem marks its path, every tree
    /// ancestor and its entity's list row). Gated on the generation,
    /// so a frame without a problems change computes nothing.
    fn refresh_problem_flags(&mut self) {
        let (gen, scopes) = {
            let problems = self.problems.lock();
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
        fn rollup(
            rows: &mut [sqyre_next_ui::TreeRow],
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

    /// Preview and commit `ops` as one step, reporting any refusal or
    /// save failure as a problem at `scope`. Returns whether the
    /// commit landed; callers refresh their derived caches on `true`.
    fn commit_ops(&mut self, ops: Vec<Op>, scope: &Path) -> bool {
        let Some(writer) = self.handle.writer() else {
            self.problems.lock().error(
                scope.clone(),
                "the library did not load, so nothing was saved",
            );
            return false;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let checked = match writer.preview(ops, &live) {
            Ok(checked) => checked,
            Err(error) => {
                self.problems.lock().error(scope.clone(), error.to_string());
                return false;
            }
        };
        match checked.commit(live) {
            Ok(_) => true,
            Err(error) => {
                self.problems.lock().error(scope.clone(), error.to_string());
                false
            }
        }
    }

    fn validate_draft_value(&self, value: &Action) -> Result<(), ValidateError> {
        let macro_ = self
            .selected_macro
            .and_then(|id| self.handle.library().macros().by_id(id))
            .map(|(_, macro_)| macro_);
        sqyre_next_validate::validate_action_tree_persist(value, macro_)
    }

    fn save_draft(&mut self) {
        let Some(action_id) = self.selected_action else {
            return;
        };
        if !self.draft_dirty {
            return;
        }
        // Ordinary validation failures keep the draft for fixing.
        if let Some(draft) = &self.draft {
            if let Err(error) = self.validate_draft_value(&draft.value) {
                self.report(Path::action(action_id), error.to_string());
                return;
            }
        }
        let Some(draft) = self.draft.take() else {
            return;
        };
        let edited_value = draft.value.clone();
        let scope = Path::action(action_id);
        match self.commit_ops(vec![Op::update(draft)], &scope) {
            true => {
                self.problems.lock().retain_not_at(&scope);
                self.draft_base = None;
                self.refresh_derived();
                self.ensure_draft();
            }
            false => {
                // Restore the edits onto a fresh draft over the
                // unchanged library value.
                let library = self.handle.library();
                if let Some(target) = library.target::<kind::Action>(action_id) {
                    if let Some(mut fresh) = library.draft::<Action>(target) {
                        self.draft_base = Some(fresh.value.clone());
                        fresh.value = edited_value;
                        self.draft = Some(fresh);
                        self.recompute_draft_dirty();
                    }
                }
            }
        }
    }

    fn launch_selected(&mut self) {
        let Some(id) = self.selected_macro else {
            return;
        };
        let Some(name) = self
            .handle
            .library()
            .macros()
            .by_id(id)
            .map(|(name, _)| name.clone())
        else {
            return;
        };
        if self.running.is_some() {
            self.report(
                Path::macro_(id),
                format!("{} is already running", name.as_str()),
            );
            return;
        }
        self.bridges.stop.lower();
        let kit = RunKit::new(
            self.settings.runtime.run_options(),
            build_run_services(&self.adapters, &self.bridges, &self.shared, &self.data_dir),
            self.lookup.clone(),
            self.catalog.clone(),
        );
        let job_name = name.clone();
        let job = self
            .jobs
            .spawn(move || kit.launch(Launch::Toolbar, &job_name));
        self.running = Some(job);
        self.running_macro = Some(name);
        self.running_macro_id = Some(id);
    }

    fn undo_redo(&mut self, undo: bool) {
        let Some(writer) = self.handle.writer() else {
            self.report(
                Path::root(),
                "the library did not load, so nothing can be undone",
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let result = if undo {
            writer.undo(live)
        } else {
            writer.redo(live)
        };
        match result {
            Ok(()) => {
                // An open draft rebases onto the undone/redone value in
                // refresh_derived (or is dropped there if its action is gone).
                self.refresh_derived();
            }
            Err(error) => self.report(Path::root(), error.to_string()),
        }
    }

    fn select(&mut self, path: &Path) {
        match path.segments().last() {
            Some(Segment::Macro(id)) => {
                let id = *id;
                if self.selected_macro != Some(id) || self.selected_broken.is_some() {
                    self.selected_macro = Some(id);
                    self.selected_broken = None;
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                    if let Some((name, macro_)) = self.handle.library().macros().by_id(id) {
                        self.rename_text = name.as_str().to_string();
                        self.tree_rows = view::build_tree_rows(&macro_.root);
                    }
                }
            }
            Some(Segment::Action(id)) if self.selected_action != Some(*id) => {
                self.selected_action = Some(*id);
                self.draft = None;
                self.draft_base = None;
                self.draft_dirty = false;
            }
            Some(Segment::Index(index)) => {
                // A broken macro's list row, by its display-row index:
                // it has no identity to target, only its name.
                if let Some(MacroListRow::Broken { name }) = self.macro_rows.get(*index) {
                    let name = EntityName::<kind::Macro>::new(name.clone());
                    self.selected_broken = Some(name);
                    // Selecting it opens its YAML in the YAML Builder.
                    self.macro_view = MacroCenterKind::YamlBuilder;
                    self.selected_macro = None;
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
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
                // surfaces first — the renderer does that when the page
                // node changes (shell.md, surfaces.md).
                if let Some(page) = PageKind::from_path_name(name) {
                    if PageKind::LANDED.contains(&page) {
                        self.page = page;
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
                }
            }
            _ => {}
        }
    }

    /// Rebuild the macro list's display rows: grouped by tag path
    /// (one row per tag — tags are keywords), nested as the path
    /// nests, filtered by name, tag or group title, ordered by the
    /// sort (reversing reverses groups too), with untagged and
    /// broken macros in the trailing Untagged group. Called on a
    /// commit, a search-row edit and a group toggle, never per frame.
    fn recompute_macro_rows(&mut self) {
        use sqyre_next_domain::NameKey;
        use std::collections::BTreeMap;
        struct Node {
            label: String,
            here: Vec<usize>,
            children: BTreeMap<NameKey, Node>,
        }
        impl Node {
            fn new(label: String) -> Self {
                Self {
                    label,
                    here: Vec::new(),
                    children: BTreeMap::new(),
                }
            }
            fn insert(&mut self, keys: &[NameKey], spellings: &[&str], at: usize) {
                if keys.is_empty() {
                    self.here.push(at);
                    return;
                }
                let child = self
                    .children
                    .entry(keys[0].clone())
                    .or_insert_with(|| Node::new(spellings[0].to_string()));
                if spellings[0] < child.label.as_str() {
                    child.label = spellings[0].to_string();
                }
                child.insert(&keys[1..], &spellings[1..], at);
            }
            fn count(&self) -> usize {
                // Distinct macros in this subtree: a macro tagged at
                // several levels counts once per header.
                let mut ids = std::collections::HashSet::new();
                let mut stack = vec![self];
                while let Some(node) = stack.pop() {
                    ids.extend(node.here.iter().copied());
                    stack.extend(node.children.values());
                }
                ids.len()
            }
        }
        let visible = |index: usize, app: &SqyreApp| -> bool {
            let (_, name, _, tags) = &app.macro_names[index];
            let query = &app.macro_query;
            if query.trim().is_empty() || name_matches(query, name) {
                return true;
            }
            tags.iter().any(|tag| {
                name_matches(query, tag.as_str())
                    || tag
                        .segments()
                        .scan(String::new(), |prefix, segment| {
                            if !prefix.is_empty() {
                                prefix.push('/');
                            }
                            prefix.push_str(segment);
                            Some(name_matches(query, prefix.as_str()))
                        })
                        .any(|hit| hit)
            })
        };
        let mut root = Node::new(String::new());
        let mut untagged: Vec<usize> = Vec::new();
        for index in 0..self.macro_names.len() {
            if !visible(index, self) {
                continue;
            }
            let tags: Vec<TagName> = self.macro_names[index].3.clone();
            let mut placed = false;
            let mut seen: Vec<sqyre_next_domain::TagKey> = Vec::new();
            for tag in &tags {
                if tag.key().is_empty() || seen.contains(tag.key()) {
                    continue;
                }
                seen.push(tag.key().clone());
                placed = true;
                let keys: Vec<NameKey> = tag.key().segments().to_vec();
                let spellings: Vec<&str> = tag.segments().collect();
                if keys.len() == spellings.len() {
                    root.insert(&keys, &spellings, index);
                }
            }
            if !placed {
                untagged.push(index);
            }
        }
        let descending = self.macro_sort == SortDir::Descending;
        fn flatten(
            node: &Node,
            prefix: &mut Vec<NameKey>,
            depth: usize,
            app: &SqyreApp,
            descending: bool,
            out: &mut Vec<MacroListRow>,
        ) {
            let macro_row = |index: usize, out: &mut Vec<MacroListRow>| {
                let (id, name, runnable, _) = &app.macro_names[index];
                out.push(MacroListRow::Macro {
                    id: *id,
                    name: name.clone(),
                    runnable: *runnable,
                    problem: false,
                });
            };
            let mut here = node.here.clone();
            if descending {
                here.reverse();
            }
            for index in here {
                macro_row(index, out);
            }
            let children: Vec<(&NameKey, &Node)> = if descending {
                node.children.iter().rev().collect()
            } else {
                node.children.iter().collect()
            };
            for (key, child) in children {
                prefix.push(key.clone());
                let group_key = prefix
                    .iter()
                    .map(|k| format!("{k:?}"))
                    .collect::<Vec<_>>()
                    .join("/");
                let collapsed = app.collapsed_groups.contains(&group_key);
                out.push(MacroListRow::Group {
                    key: group_key,
                    label: child.label.clone(),
                    depth,
                    count: child.count(),
                    collapsed,
                });
                if !collapsed {
                    flatten(child, prefix, depth + 1, app, descending, out);
                }
                prefix.pop();
            }
        }
        let mut rows: Vec<MacroListRow> = Vec::new();
        flatten(&root, &mut Vec::new(), 0, self, descending, &mut rows);
        // The trailing Untagged group, always last: untagged macros in
        // sort order, then the macros that do not load in name order.
        let mut broken: Vec<String> = self
            .handle
            .library()
            .broken_macros()
            .iter()
            .map(|b| b.name().as_str().to_string())
            .filter(|name| {
                self.macro_query.trim().is_empty() || name_matches(&self.macro_query, name)
            })
            .collect();
        broken.sort();
        if !untagged.is_empty() || !broken.is_empty() {
            if descending {
                untagged.reverse();
            }
            rows.push(MacroListRow::Group {
                key: String::new(),
                label: "Untagged".to_string(),
                depth: 0,
                count: untagged.len() + broken.len(),
                collapsed: self.collapsed_groups.contains(""),
            });
            if !self.collapsed_groups.contains("") {
                for index in untagged {
                    let (id, name, runnable, _) = &self.macro_names[index];
                    rows.push(MacroListRow::Macro {
                        id: *id,
                        name: name.clone(),
                        runnable: *runnable,
                        problem: false,
                    });
                }
                for name in broken {
                    rows.push(MacroListRow::Broken { name });
                }
            }
        }
        self.macro_rows = rows;
    }

    fn edited(&mut self, path: &Path) {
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
            } else if has("panic-save") {
                if let Some(wire) = self.panic_captured.take() {
                    if let Some(key) = sqyre_next_domain::Key::try_parse(&wire) {
                        self.settings.runtime.panic_key =
                            Some(sqyre_next_persist::PanicKey::Key(key));
                    }
                }
                self.panic_capturing = false;
            } else if has("panic-off") {
                self.settings.runtime.panic_key = None;
            } else if has("settings-reload") {
                self.reload_library();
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
                self.report(scope, "Stop the run to record");
            } else if seed::ensure_temporary_program(&mut self.handle, &mut self.live_filters)
                .is_ok()
                && self.ensure_hooks()
            {
                self.bridges.recording.arm();
            }
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("record-stop")))
        {
            self.bridges.recording.on_escape();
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
        // A list group header toggled (the view already flipped the
        // collapsed set; the rows rebuild here).
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("group")))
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
                self.problems.lock().retain_not_at(&scope);
                if !sqyre_next_validate::number_variable_start_ok(&draft.value) {
                    let name = self
                        .variable_rows
                        .iter()
                        .find(|row| row.id == variable_id)
                        .map(|row| EntityName::<kind::Variable>::new(row.name.clone()))
                        .unwrap_or_else(|| EntityName::new(""));
                    self.problems.lock().error(
                        scope,
                        sqyre_next_validate::ValidateError::NumberVariableStart { name }
                            .to_string(),
                    );
                }
            }
            return;
        }
        // The meta form's fields (no action segment, deeper than the
        // macro node itself): dirty measure and validation. Only in
        // the tree view — the builders' edits are their own.
        if self.macro_view == MacroCenterKind::Tree
            && path.segments().len() > 1
            && !path
                .segments()
                .iter()
                .any(|segment| matches!(segment, Segment::Action(_)))
            && self.meta_draft.is_some()
        {
            self.recompute_meta_dirty();
            return;
        }
        let Some(action_id) = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        }) else {
            return;
        };
        // The rename field's Edited needs no recomputation; an
        // action draft's validation does.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("rename")))
        {
            return;
        }
        {
            let Some(draft) = &self.draft else {
                return;
            };
            if draft.target().id() != action_id {
                return;
            }
            let scope = Path::action(action_id);
            self.problems.lock().retain_not_at(&scope);
            if let Err(error) = self.validate_draft_value(&draft.value) {
                self.problems.lock().error(scope, error.to_string());
            }
        }
        self.recompute_draft_dirty();
    }

    fn rename_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let new_name = EntityName::<kind::Macro>::new(self.rename_text.trim().to_string());
        let library = self.handle.library();
        let Some((current, _)) = library.macros().by_id(id) else {
            return;
        };
        if current.as_str() == new_name.as_str() {
            return;
        }
        let Some(target) = library.target::<kind::Macro>(id) else {
            return;
        };
        let scope = Path::macro_(id);
        if self.commit_ops(vec![Op::rename(target, new_name, None)], &scope) {
            self.refresh_derived();
        }
    }

    /// Ask first (a destructive command): preview the delete, remember
    /// it, and let the confirm prompt show its message. Nothing commits
    /// here.
    fn request_delete(&mut self, path: &Path) {
        // A broken macro: preview its by-name delete the same way.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("broken")))
        {
            let Some(name) = self.selected_broken.clone() else {
                return;
            };
            let Some(writer) = self.handle.writer() else {
                self.report(
                    Path::root(),
                    "the library did not load, so nothing was saved".to_string(),
                );
                return;
            };
            let live = LiveHolders {
                hotkey_tag_filters: &mut self.live_filters,
            };
            let ops = vec![Op::delete_broken_macro(name.clone())];
            match writer.preview(ops, &live) {
                Ok(checked) => {
                    let report = checked.report().clone();
                    let mut text = format!("Delete macro {}?", name.as_str());
                    for edit in report.edits() {
                        text.push_str(&format!("\n{edit}"));
                    }
                    self.pending_delete = Some(PendingDelete {
                        path: path.clone(),
                        message: text,
                    });
                }
                Err(error) => self.report(path.clone(), error.to_string()),
            }
            return;
        }
        let Some(id) = self.macro_at(path) else {
            return;
        };
        let Some((name, _)) = self.handle.library().macros().by_id(id) else {
            return;
        };
        let name = name.as_str().to_string();
        let Some(target) = self.handle.library().target::<kind::Macro>(id) else {
            return;
        };
        let scope = Path::macro_(id);
        let Some(writer) = self.handle.writer() else {
            self.report(
                scope.clone(),
                "the library did not load, so nothing was saved".to_string(),
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.live_filters,
        };
        let message = match writer.preview(vec![Op::delete(target)], &live) {
            Ok(checked) => {
                let report = checked.report().clone();
                let mut text = format!("Delete macro {name}?");
                for edit in report.edits() {
                    text.push_str(&format!("\n{edit}"));
                }
                text
            }
            Err(error) => {
                self.report(scope.clone(), error.to_string());
                return;
            }
        };
        self.pending_delete = Some(PendingDelete {
            path: scope,
            message,
        });
    }

    /// The prompt's confirm: rebuild the delete's ops from the pending
    /// path and commit them as one step (re-previewed inside the commit).
    fn confirm_delete(&mut self, path: &Path) {
        let Some(pending) = self.pending_delete.take() else {
            return;
        };
        if pending.path != *path {
            self.pending_delete = Some(pending);
            return;
        }
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("broken")))
        {
            let Some(name) = self.selected_broken.take() else {
                return;
            };
            if self.commit_ops(vec![Op::delete_broken_macro(name)], path) {
                self.refresh_derived();
            }
            return;
        }
        let Some(id) = self.macro_at(path) else {
            return;
        };
        let Some(target) = self.handle.library().target::<kind::Macro>(id) else {
            return;
        };
        let scope = Path::macro_(id);
        if self.commit_ops(vec![Op::delete(target)], &scope) {
            self.refresh_derived();
        }
    }

    fn macro_at(&self, path: &Path) -> Option<EntityId<kind::Macro>> {
        path.segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
    }

    fn writable(&mut self) -> bool {
        self.handle.writer().is_some()
    }

    fn undo_state(&mut self) -> sqyre_next_persist::UndoState {
        self.handle
            .writer()
            .map(|writer| writer.undo_state())
            .unwrap_or_default()
    }

    /// Whether `command` at `path` may run right now — the one table
    /// every offer of a command (button, menu, shortcut, palette)
    /// reads, and dispatch re-checks (`shell.md` Commands). While a
    /// macro runs, every command that changes it is unavailable.
    fn command_enabled(&mut self, path: &Path, command: Command) -> bool {
        let running = self.running.is_some();
        match command {
            Command::New => self.writable() && !running,
            Command::Duplicate | Command::Rename => {
                self.macro_at(path)
                    .is_some_and(|id| self.handle.library().macros().by_id(id).is_some())
                    && self.writable()
                    && !running
            }
            Command::Delete => {
                // A broken macro's only command, and a loaded macro's
                // delete with everything else.
                let loaded = self
                    .macro_at(path)
                    .is_some_and(|id| self.handle.library().macros().by_id(id).is_some());
                let broken = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Field("broken")))
                    && self.selected_broken.is_some();
                (loaded || broken) && self.writable() && !running
            }
            Command::Move => self.keyboard_move(path).is_some() && self.writable() && !running,
            Command::Save => {
                if self.macro_view == MacroCenterKind::YamlBuilder {
                    return self.writable() && !running && self.yaml_text != self.yaml_loaded_text;
                }
                // By path: an action's strip saves its draft, a macro's
                // strip the meta draft, a variable's strip the variable.
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.is_some() && self.draft_dirty && self.writable() && !running
                } else if has_variable {
                    self.var_draft.is_some() && self.var_dirty && self.writable() && !running
                } else {
                    self.meta_draft.is_some() && self.meta_dirty && self.writable() && !running
                }
            }
            Command::Revert => {
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft.is_some()
                } else if has_variable {
                    self.var_draft.is_some()
                } else {
                    self.meta_draft.is_some()
                }
            }
            Command::Undo => {
                let undo = self.undo_state();
                self.writable() && !running && undo.can_undo
            }
            Command::Redo => {
                let undo = self.undo_state();
                self.writable() && !running && undo.can_redo
            }
            Command::RunMacro => {
                !running
                    && self.macro_at(path).is_some_and(|id| {
                        self.macro_names
                            .iter()
                            .any(|(mid, _, runnable, _)| *mid == id && *runnable)
                    })
            }
            Command::StopRun => running,
            Command::DismissWarnings => self
                .problems
                .lock()
                .iter()
                .any(|p| p.severity == Severity::Warning),
        }
    }

    /// The keyboard move `path` names: an action plus a
    /// `Field("move-up")` / `Field("move-down")` segment, resolved to
    /// the adjacent slot in its own list.
    fn keyboard_move(&self, path: &Path) -> Option<sqyre_next_ui::TreeMove> {
        let down = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-down")));
        let up = path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("move-up")));
        if down == up {
            return None;
        }
        let action_id = path.segments().iter().find_map(|segment| match segment {
            Segment::Action(id) => Some(*id),
            _ => None,
        })?;
        let root = self
            .selected_macro
            .and_then(|id| self.handle.library().macros().by_id(id))
            .map(|(_, macro_)| &macro_.root)?;
        let (to, slot) = adjacent_slot(root, action_id, down)?;
        Some(sqyre_next_ui::TreeMove {
            source: action_id,
            to,
            slot,
        })
    }

    fn duplicate_selected(&mut self, path: &Path) {
        let Some(id) = path
            .segments()
            .iter()
            .find_map(|segment| match segment {
                Segment::Macro(id) => Some(*id),
                _ => None,
            })
            .or(self.selected_macro)
        else {
            return;
        };
        let Some(target) = self.handle.library().target::<kind::Macro>(id) else {
            return;
        };
        let before = existing_macro_ids(self);
        let scope = Path::macro_(id);
        if self.commit_ops(vec![Op::duplicate(target)], &scope) {
            self.refresh_derived();
            select_new_macro(self, &before);
        }
    }

    fn new_macro(&mut self) {
        let before = existing_macro_ids(self);
        let scope = Path::root();
        let created = Op::create::<MacroMeta>(
            EntityName::<kind::Macro>::new("New Macro"),
            MacroMeta::default(),
        );
        if self.commit_ops(vec![created], &scope) {
            self.refresh_derived();
            select_new_macro(self, &before);
        }
    }

    /// Where a new action goes: into the selected branch's children,
    /// after the selected action in its list, or at the root loop's
    /// end when nothing is selected.
    fn insert_place(
        &self,
        root: &Action,
    ) -> (
        sqyre_next_domain::TreeNodeRef,
        sqyre_next_domain::InsertSlot,
    ) {
        use sqyre_next_domain::{InsertSlot, TreeNodeRef};
        match self.selected_action {
            Some(selected) if root.find_by_id(selected).is_some_and(|a| a.is_branch()) => {
                (TreeNodeRef::Action(selected), InsertSlot::Last)
            }
            Some(selected) => adjacent_slot(root, selected, true).unwrap_or_else(|| {
                (
                    containing_list_of(root, selected).unwrap_or(TreeNodeRef::Action(root.id)),
                    InsertSlot::Last,
                )
            }),
            None => (TreeNodeRef::Action(root.id), InsertSlot::Last),
        }
    }

    /// Insert a blank action of `action_type` at the selected place.
    /// One commit; the new action is selected.
    fn insert_action(&mut self, action_type: sqyre_next_domain::ActionType) {
        let Some(macro_id) = self.selected_macro else {
            return;
        };
        let Some(root) = self
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .map(|(_, macro_)| macro_.root.clone())
        else {
            return;
        };
        let (parent, slot) = self.insert_place(&root);
        let before: HashSet<EntityId<kind::Action>> =
            self.tree_rows.iter().map(|r| r.node.owner()).collect();
        let blank = Action::new(sqyre_next_domain::ActionKind::blank(action_type));
        let scope = Path::macro_(macro_id);
        let insert = Op::create::<Action>(sqyre_next_persist::InTree { parent, slot }, blank);
        if self.commit_ops(vec![insert], &scope) {
            self.refresh_derived();
            if let Some(row) = self
                .tree_rows
                .iter()
                .find(|r| !before.contains(&r.node.owner()))
            {
                self.selected_action = Some(row.node.owner());
            }
            self.add_action_open = false;
        }
    }

    fn move_action(&mut self, moved: sqyre_next_ui::TreeMove) {
        let Some(target) = self.handle.library().target::<kind::Action>(moved.source) else {
            return;
        };
        let scope = Path::action(moved.source);
        if self.commit_ops(vec![Op::move_action(target, moved.to, moved.slot)], &scope) {
            self.refresh_derived();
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
            Command::StopRun => self.bridges.stop.raise(),
            Command::Save => {
                if self.macro_view == MacroCenterKind::YamlBuilder {
                    self.apply_yaml();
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
                let has_action = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Action(_)));
                let has_variable = path
                    .segments()
                    .iter()
                    .any(|segment| matches!(segment, Segment::Variable(_)));
                if has_action {
                    self.draft = None;
                    self.draft_base = None;
                    self.draft_dirty = false;
                    if let Some(id) = self.selected_action {
                        self.problems.lock().retain_not_at(&Path::action(id));
                    }
                } else if has_variable {
                    self.var_draft = None;
                    self.var_base = None;
                    self.var_dirty = false;
                    if let Some(id) = self.selected_variable {
                        self.problems.lock().retain_not_at(&variable_path(id));
                    }
                } else {
                    self.meta_draft = None;
                    self.meta_base = None;
                    self.meta_dirty = false;
                    if let Some(id) = self.selected_macro {
                        self.problems.lock().retain_not_at(&Path::macro_(id));
                    }
                }
            }
            Command::Undo => self.undo_redo(true),
            Command::Redo => self.undo_redo(false),
            Command::Rename => self.rename_selected(path),
            Command::Delete => self.request_delete(path),
            Command::New => {
                // A picker pick names the type in its path; anything
                // else at the root is a new macro.
                let picked = path.segments().iter().find_map(|segment| match segment {
                    Segment::Named(name) => sqyre_next_domain::action_type_table()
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
            Command::Duplicate => self.duplicate_selected(path),
            Command::DismissWarnings => self.problems.lock().dismiss_warnings(),
            Command::Move => {
                if let Some(moved) = self.keyboard_move(path) {
                    self.move_action(moved);
                }
            }
        }
    }
}

/// The slot beside `action_id` in its own list: before its previous
/// sibling (up) or after its next one (down). `None` at either end,
/// and for the root itself, which has no containing list.
fn adjacent_slot(
    root: &Action,
    action_id: EntityId<kind::Action>,
    down: bool,
) -> Option<(
    sqyre_next_domain::TreeNodeRef,
    sqyre_next_domain::InsertSlot,
)> {
    use sqyre_next_domain::{InsertSlot, TreeNodeRef};
    fn in_list(
        list: TreeNodeRef,
        kids: &[Action],
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        let pos = kids.iter().position(|a| a.id == action_id)?;
        if down {
            kids.get(pos + 1)
                .map(|next| (list, InsertSlot::After(next.id)))
        } else {
            (pos > 0).then(|| (list, InsertSlot::Before(kids[pos - 1].id)))
        }
    }
    fn search(
        action: &Action,
        action_id: EntityId<kind::Action>,
        down: bool,
    ) -> Option<(TreeNodeRef, InsertSlot)> {
        if let Some(found) = in_list(
            TreeNodeRef::Action(action.id),
            action.children(),
            action_id,
            down,
        ) {
            return Some(found);
        }
        if let Some(kids) = action.else_children() {
            if let Some(found) = in_list(
                TreeNodeRef::ElseFolder {
                    parent_id: action.id,
                },
                kids,
                action_id,
                down,
            ) {
                return Some(found);
            }
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id, down) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id, down)
}

/// The list holding `action_id`, from the macro root.
fn containing_list_of(
    root: &Action,
    action_id: EntityId<kind::Action>,
) -> Option<sqyre_next_domain::TreeNodeRef> {
    use sqyre_next_domain::TreeNodeRef;
    fn search(action: &Action, action_id: EntityId<kind::Action>) -> Option<TreeNodeRef> {
        if action.children().iter().any(|a| a.id == action_id) {
            return Some(TreeNodeRef::Action(action.id));
        }
        if action
            .else_children()
            .is_some_and(|kids| kids.iter().any(|a| a.id == action_id))
        {
            return Some(TreeNodeRef::ElseFolder {
                parent_id: action.id,
            });
        }
        for child in action.children() {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        for child in action.else_children().unwrap_or(&[]) {
            if let Some(found) = search(child, action_id) {
                return Some(found);
            }
        }
        None
    }
    search(root, action_id)
}

/// Derived coordinate geometries for the walk's canvases, from
/// the library snapshot. Bucket choice mirrors the executor's
/// placement rule: the bucket recorded at the primary monitor's
/// resolution when it holds the name, else the first that does
/// (map order). Non-literal edges have no geometry (the canvas
/// stays hidden; numeric editing still works).
fn build_coord_geometries(
    library: &sqyre_next_persist::Library,
    primary: Option<Resolution>,
) -> sqyre_next_ui::CoordGeometries {
    use sqyre_next_domain::{Coordinates, NameKey};
    use sqyre_next_ui::{AreaGeometry, PointGeometry};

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

    let mut geometries = sqyre_next_ui::CoordGeometries::new();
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
            geometries.insert_area(
                program_name,
                area_name,
                AreaGeometry {
                    monitor_size: (resolution.width.get(), resolution.height.get()),
                    rect: (l, t, r, b),
                    grid: (area.rows.get(), area.cols.get()),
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

fn existing_macro_ids(app: &SqyreApp) -> HashSet<EntityId<kind::Macro>> {
    app.macro_names.iter().map(|(id, _, _, _)| *id).collect()
}

fn select_new_macro(app: &mut SqyreApp, before: &HashSet<EntityId<kind::Macro>>) {
    if let Some((id, _, _, _)) = app
        .macro_names
        .iter()
        .find(|(id, _, _, _)| !before.contains(id))
    {
        app.selected_macro = Some(*id);
        app.selected_action = None;
        app.draft = None;
        app.draft_base = None;
        app.draft_dirty = false;
        if let Some((name, macro_)) = app.handle.library().macros().by_id(*id) {
            app.rename_text = name.as_str().to_string();
            app.tree_rows = view::build_tree_rows(&macro_.root);
        }
    }
}

impl App for SqyreApp {
    type Root<'a> = SqyreRoot<'a>;

    fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
        self.poll_jobs();
        if let Some((started, events)) = self.bridges.recording.take_finished() {
            self.insert_recorded(started, &events);
        }
        let _ = self.bridges.recording.take_cancelled();
        self.refresh_problem_flags();
        self.ensure_draft();
        self.ensure_meta_draft();
        self.ensure_var_draft();
        self.ensure_yaml_loaded();
        let undo = if self.running.is_some() {
            sqyre_next_persist::UndoState::default()
        } else {
            self.undo_state()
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
            self.handle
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
        let dirty = self.draft_dirty;
        let (errors, warnings, first, newest_since) = {
            let problems = self.problems.lock();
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
        if self.macro_view == MacroCenterKind::Variables {
            self.runtime_snapshot = self
                .shared
                .live_vars
                .snapshot()
                .into_iter()
                .map(|(name, value)| (name.as_str().to_string(), value))
                .collect();
        }
        let yaml_can_apply = self.yaml_text != self.yaml_loaded_text && self.writable();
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
        Frame {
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
                    undo,
                },
                status: StatusView {
                    errors,
                    warnings,
                    first,
                    newest_since,
                    seen_since: &mut self.status_seen,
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
                            macro_view: self.macro_view,
                        },
                        center: MacroCenterView {
                            rows: &self.tree_rows,
                            selected_action: self.selected_action,
                            macro_path: macro_path.clone().unwrap_or_default(),
                            rename_text: &mut self.rename_text,
                            rename_enabled,
                            confirm_delete,
                            meta: self.meta_draft.as_mut().map(|draft| MetaFormView {
                                draft,
                                path: macro_path.clone().unwrap_or_default(),
                                dirty: self.meta_dirty,
                            }),
                            broken,
                            broken_delete_enabled,
                            add_open: &mut self.add_action_open,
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
                        } else {
                            RightFormView::Action(ActionFormView {
                                draft: self.draft.as_mut(),
                                action_id: self.selected_action,
                                dirty,
                            })
                        },
                    })),
                    PageKind::Settings => PageView::Settings(SettingsPageView {
                        sections: &self.settings_sections,
                        selected: self.selected_section,
                        query: &mut self.settings_query,
                        settings: &mut self.settings,
                        panic_capturing: &mut self.panic_capturing,
                        panic_captured: &mut self.panic_captured,
                    }),
                },
            },
            cx: &self.cx,
            jobs: self.jobs.clone(),
            theme,
        }
    }

    fn apply(&mut self, intents: Vec<Intent>) {
        for intent in intents {
            match intent {
                Intent::Select(path) => self.select(&path),
                Intent::Open(_) => {}
                Intent::Close(path) => {
                    if self
                        .pending_delete
                        .as_ref()
                        .is_some_and(|pending| pending.path == path)
                    {
                        self.pending_delete = None;
                    }
                }
                Intent::Confirm(path) => self.confirm_delete(&path),
                Intent::Run(path, command) => self.run_command(&path, command),
                Intent::Edited(path) => self.edited(&path),
                Intent::MoveAction(moved) => self.move_action(moved),
            }
        }
        // The search row's sort toggle edits `macro_sort` in place during
        // the frame; fold it back into the persisted choice here.
        self.settings.ui.macro_sort = Retained::Known(match self.macro_sort {
            SortDir::Ascending => ListSort::Ascending,
            SortDir::Descending => ListSort::Descending,
        });
        self.sync_panic_key();
        self.save_settings_if_changed();
        self.sync_settings_problems();
    }

    fn jobs(&self) -> &Jobs {
        &self.jobs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_domain::{ActionKind, ImageSearch, NameKey};
    use std::path::PathBuf;

    fn fixture_app() -> (SqyreApp, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        let app = SqyreApp::load(&data).expect("app loads on an empty data dir");
        (app, dir)
    }

    #[test]
    fn load_seeds_general_through_the_door() {
        let (app, _dir) = fixture_app();
        let library = app.handle.library();
        assert!(library.program(&NameKey::of("General")).is_some());
        let general = library.program(&NameKey::of("General")).expect("General");
        let coordinates = general
            .coordinates
            .values()
            .next()
            .expect("a resolution bucket");
        assert!(coordinates
            .search_areas
            .contains(&NameKey::of(sqyre_next_domain::DEFAULT_SEARCH_AREA)));
    }

    #[test]
    fn settings_save_only_when_they_change() {
        let (mut app, dir) = fixture_app();
        let file = dir.path().join("data/settings.yaml");
        app.apply(vec![]);
        app.apply(vec![]);
        assert!(!file.exists(), "an unchanged settings writes nothing");
        app.macro_sort = SortDir::Descending;
        app.apply(vec![]);
        let text = std::fs::read_to_string(&file).expect("settings saved");
        assert!(text.contains("macro_sort: descending"), "{text}");
        assert_eq!(app.settings, app.settings_saved);
        app.apply(vec![]);
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            text,
            "a second unchanged batch rewrites nothing"
        );
    }

    #[test]
    fn sort_toggle_persists_the_choice() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Sorted A to Z");
        harness.run_steps(2);
        let state = harness.state();
        let loaded = Settings::load(&state.data_dir).expect("settings load");
        assert_eq!(loaded.ui.macro_sort, Retained::Known(ListSort::Descending));
    }

    #[test]
    fn the_panic_key_reaches_the_bridges_on_change() {
        let (mut app, _dir) = fixture_app();
        assert_eq!(
            app.bridges.panic_key.get(),
            Some(sqyre_next_domain::Key::Esc),
            "the default panic key is synced at load"
        );
        app.settings.runtime.panic_key = Some(sqyre_next_persist::PanicKey::Unknown("xyz".into()));
        app.apply(vec![]);
        assert_eq!(
            app.bridges.panic_key.get(),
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
        let app = SqyreApp::load(&data).expect("app loads");
        assert_eq!(app.settings.runtime.loop_limit, 0);
        let problems = app.problems.lock();
        let messages: Vec<&str> = problems.iter().map(|p| p.message.as_str()).collect();
        assert!(
            messages.iter().any(|m| m.contains("loop limit is 0")),
            "per-field problem at its walk path: {messages:?}"
        );
    }

    #[test]
    fn frame_without_a_commit_recomputes_nothing() {
        let (mut app, _dir) = fixture_app();
        let _frame = app.frame();
        let after_first = app.recomputes;
        let _frame = app.frame();
        assert_eq!(app.recomputes, after_first);
    }

    #[test]
    fn editing_and_saving_an_action_is_one_commit() {
        let (mut app, _dir) = fixture_app();
        // Seed one macro with an Image Search action directly through
        // the door, as the builder will.
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
        let scope = Path::root();
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        app.selected_macro = Some(macro_id);
        app.tree_rows = {
            let (_, macro_) = app
                .handle
                .library()
                .macros()
                .by_id(macro_id)
                .expect("macro");
            view::build_tree_rows(&macro_.root)
        };
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        // Insert an Image Search into the root loop through the door.
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let _ = target;
        let action = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Find".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_next_persist::InTree {
                parent: sqyre_next_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_next_domain::InsertSlot::Last,
            },
            action,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        let action_id = app.tree_rows[1].node.owner();
        app.selected_action = Some(action_id);
        app.ensure_draft();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty);
        app.save_draft();
        assert!(!app.draft_dirty);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved action");
        match &saved.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 42),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    /// An app on a temp data dir with macro "Farm" holding one named
    /// Image Search action, selected with its draft open.
    fn app_with_macro() -> (
        SqyreApp,
        tempfile::TempDir,
        EntityId<kind::Macro>,
        EntityId<kind::Action>,
    ) {
        let (mut app, dir) = fixture_app();
        let scope = Path::root();
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Farm"), MacroMeta::default());
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        let root_id = app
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
            sqyre_next_persist::InTree {
                parent: sqyre_next_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_next_domain::InsertSlot::Last,
            },
            action,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);
        app.tree_rows = {
            let (_, macro_) = app
                .handle
                .library()
                .macros()
                .by_id(macro_id)
                .expect("macro");
            view::build_tree_rows(&macro_.root)
        };
        let action_id = app.tree_rows[1].node.owner();
        app.selected_action = Some(action_id);
        app.ensure_draft();
        (app, dir, macro_id, action_id)
    }

    #[test]
    fn slice_page_renders_and_save_round_trips() {
        let (mut app, _dir, macro_id, action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        assert!(harness.has_label_contains("Farm"), "macro list renders");
        assert!(harness.has_label_contains("Image Search"), "tree renders");
        assert!(harness.has_label("Save action"), "form renders");
        // The walk's number steppers are icon buttons named by field.
        assert!(harness.has_label("Decrease Tolerance"), "stepper renders");
        assert!(harness.has_label("Increase Tolerance"), "stepper renders");
        harness.click_label("Save action");
        harness.run();
        let app = harness.state();
        assert!(
            !app.draft_dirty,
            "problems: {:?}",
            app.problems
                .lock()
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
        );
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved action");
        match &saved.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 42),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
    }

    #[test]
    fn rename_keeps_selection() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.type_into_label("Macro name", "2");
        harness.click_label("Rename");
        harness.run();
        let app = harness.state();
        assert_eq!(
            app.selected_macro,
            Some(macro_id),
            "selection survives rename"
        );
        let (name, _) = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro still there");
        assert_ne!(name.as_str(), "Farm", "rename committed: {name}");
    }

    #[test]
    fn large_macro_frames_from_cached_rows() {
        let (mut app, _dir) = fixture_app();
        let scope = Path::root();
        let created =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Big"), MacroMeta::default());
        assert!(app.commit_ops(vec![created], &scope));
        app.refresh_derived();
        let macro_id = app.macro_names[0].0;
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let mut ops = Vec::new();
        for _ in 0..2000 {
            ops.push(Op::create::<Action>(
                sqyre_next_persist::InTree {
                    parent: sqyre_next_domain::TreeNodeRef::Action(root_id),
                    slot: sqyre_next_domain::InsertSlot::Last,
                },
                Action::new(ActionKind::Wait(sqyre_next_domain::Wait::default())),
            ));
        }
        assert!(app.commit_ops(ops, &scope));
        app.refresh_derived();
        assert_eq!(app.tree_rows.len(), 2001);
        let recomputes = app.recomputes;
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        let started = std::time::Instant::now();
        harness.run();
        harness.run();
        assert!(
            started.elapsed() < std::time::Duration::from_secs(30),
            "two frames over 2000 cached rows took {:?}",
            started.elapsed()
        );
        assert_eq!(harness.state().recomputes, recomputes);
    }

    #[test]
    fn audit_scene_macros_page_screenshot() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label_contains("Farm"));
        // Rendering needs a wgpu adapter; like the old layout audit,
        // only render when asked (SQYRE_NEXT_AUDIT=1), so headless CI
        // without a GPU still runs the scene assertions above.
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("macros-page.png"))
                .expect("page renders to a screenshot");
        }
    }

    /// The root audit scene: toolbar (page tab, run state, undo/redo),
    /// status line, and the Macros page, every control named.
    #[test]
    fn audit_scene_root_with_page_tabs_screenshot() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label("Macros"), "the Macros page tab renders");
        assert!(harness.has_label("Run"), "the run button is named");
        assert!(harness.has_label("Undo"), "undo is named");
        assert!(harness.has_label("Redo"), "redo is named");
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("root-with-page-tabs.png"))
                .expect("root renders to a screenshot");
        }
    }

    /// The accessible-name walk over the root and the Macros page:
    /// every control a screen reader can reach has its name.
    #[test]
    fn accessible_names_over_the_root_and_macros_page() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        // `label_rects` (not `has_label`): a field label may be borne
        // by both a summary and its form, which is still named.
        for label in [
            "Macros",
            "Run",
            "Undo",
            "Redo",
            "Search macros",
            "Sorted A to Z",
            "New macros",
            "Macro name",
            "Rename",
            "Blur",
            "Decrease Tolerance",
            "Increase Tolerance",
            "Search area",
            "Save action",
            "Revert action",
        ] {
            assert!(
                !harness.label_rects(label).is_empty(),
                "{label} has an accessible name"
            );
        }
        // "Name" is borne by both the macro name field's row and the
        // action form's name field; both must be named.
        assert!(
            harness.label_rects("Name").len() >= 2,
            "both Name fields are named"
        );
        // The Macros tab is labelled and clickable; selecting it keeps
        // the Macros page showing.
        harness.click_label("Macros");
        harness.run();
        assert_eq!(harness.state().page, PageKind::Macros);
        assert!(
            harness.has_label_contains("Farm"),
            "macros page still shows"
        );
    }

    /// The macro list's search row filters (subsequence) and its
    /// sort reverses the rows; the selection stays the same macro.
    #[test]
    fn macro_list_search_filters_and_sort_reverses() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let scope = Path::root();
        let barn =
            Op::create::<MacroMeta>(EntityName::<kind::Macro>::new("Barn"), MacroMeta::default());
        assert!(app.commit_ops(vec![barn], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);

        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // Farm's list label carries its unrunnable marker, so rows
        // are found by containment.
        let barn_first = harness.rects_containing("Barn");
        let farm_first = harness.rects_containing("Farm");
        assert_eq!(barn_first.len(), 1, "Barn row renders");
        assert_eq!(farm_first.len(), 1, "Farm row renders");
        assert!(barn_first[0][1] < farm_first[0][1], "A-Z: Barn above Farm");

        harness.type_into_label("Search macros", "far");
        harness.run_steps(2);
        assert_eq!(harness.rects_containing("Farm").len(), 1);
        assert!(
            harness.rects_containing("Barn").is_empty(),
            "the filter hides Barn"
        );

        harness.state_mut().macro_query.clear();
        harness.state_mut().recompute_macro_rows();
        harness.run_steps(1);
        harness.click_label("Sorted A to Z");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(
            state.selected_macro,
            Some(macro_id),
            "reversing keeps the selection on the same macro"
        );
        let barn_after = harness.rects_containing("Barn");
        let farm_after = harness.rects_containing("Farm");
        assert_eq!(barn_after.len(), 1);
        assert_eq!(farm_after.len(), 1);
        assert!(
            farm_after[0][1] < barn_after[0][1],
            "Z-A: Farm above Barn (farm {farm_after:?}, barn {barn_after:?})"
        );
    }

    /// A problem at a deep action marks its tree ancestors and its
    /// macro's list row; clearing it unmarks both (I17).
    #[test]
    fn problems_roll_up_to_tree_ancestors_and_the_list_row() {
        let (app, _dir, macro_id, action_id) = app_with_macro();
        app.problems
            .lock()
            .error(Path::action(action_id), "bad blur");
        app.problems
            .lock()
            .error(Path::macro_(macro_id), "cannot run");
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let state = harness.state();
        let flagged = state.tree_rows.iter().filter(|r| r.problem).count();
        assert!(
            flagged >= 2,
            "the action row and its ancestors are marked ({flagged})"
        );
        assert!(
            state.macro_rows.iter().any(|row| matches!(
                row,
                MacroListRow::Macro { id, problem: true, .. } if *id == macro_id
            )),
            "the macro's list row is marked"
        );
        assert!(
            harness.rects_containing("⚠").len() >= 2,
            "the marks render in the tree"
        );

        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::action(action_id));
        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::macro_(macro_id));
        harness.run_steps(1);
        assert!(
            harness.state().tree_rows.iter().all(|r| !r.problem),
            "clearing the problems unmarks the tree"
        );
    }

    /// Warnings dismiss from the status line; errors stay.
    #[test]
    fn status_dismisses_warnings_but_keeps_errors() {
        let (app, _dir, _macro_id, _action_id) = app_with_macro();
        app.problems.lock().warning(Path::root(), "careful");
        app.problems.lock().error(Path::root(), "broken");
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        // With an error present the status line shows the error;
        // dismiss is offered alongside warnings only. Clear the
        // error to reach the warnings branch.
        harness
            .state_mut()
            .problems
            .lock()
            .retain_not_at(&Path::root());
        harness
            .state_mut()
            .problems
            .lock()
            .warning(Path::root(), "later");
        harness.run_steps(1);
        assert!(harness.has_label("Dismiss warnings"));
        harness.click_label("Dismiss warnings");
        harness.run_steps(1);
        let problems = harness.state().problems.lock();
        assert!(
            problems.iter().all(|p| p.severity != Severity::Warning),
            "warnings dismissed"
        );
    }

    /// Coordinate geometries derive from the library at load:
    /// the seeded General search area resolves (its cell canvas
    /// in the walk can draw over it).
    #[test]
    fn coordinate_geometries_come_from_the_library() {
        use sqyre_next_domain::CoordRef;
        use sqyre_next_ui::ViewCx as _;

        let (app, _dir) = fixture_app();
        let coord: CoordRef<kind::SearchArea> = CoordRef::parse(&format!(
            "General~{}",
            sqyre_next_domain::DEFAULT_SEARCH_AREA
        ));
        let geometry = app
            .cx
            .area_geometry(&coord)
            .expect("seeded General area has geometry");
        assert!(geometry.rect.2 > geometry.rect.0, "rect has width");
        assert!(geometry.rect.3 > geometry.rect.1, "rect has height");
        assert!(geometry.monitor_size.0 > 0 && geometry.monitor_size.1 > 0);
    }

    /// Every node of the slice form sits inside the window: a row
    /// wider than the right panel grows the panel past its max and
    /// egui clips the row's left edge (the Search area picker's rect
    /// ran to x=1239 in a 1200-wide window).
    #[test]
    fn form_rows_fit_the_window() {
        let (app, _dir, _, _) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        for label in [
            "Name",
            "Blur",
            "Search area",
            "Save action",
            "Revert action",
            "Disabled",
            "Else",
            "Macro name",
            "Rename",
        ] {
            let rects = harness.label_rects(label);
            assert!(!rects.is_empty(), "{label} renders");
            for [x0, y0, x1, y1] in rects {
                assert!(
                    x0 >= 0.0 && y0 >= 0.0 && x1 <= 1200.0 && y1 <= 800.0,
                    "{label} rect [{x0}, {y0}, {x1}, {y1}] fits the window"
                );
            }
        }
    }

    /// The enablement table (`shell.md` Commands): every command,
    /// every state — clean, dirty, running, read-only.
    #[test]
    fn command_enablement_table() {
        let (mut app, _dir, macro_id, action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        let action_path = Path::action(action_id);
        // Clean draft, history present, nothing running.
        assert!(
            !app.command_enabled(&action_path, Command::Save),
            "clean-save"
        );
        assert!(
            app.command_enabled(&action_path, Command::Revert),
            "draft-revert"
        );
        assert!(app.command_enabled(&macro_path, Command::Delete), "delete");
        assert!(app.command_enabled(&macro_path, Command::Rename), "rename");
        assert!(
            app.command_enabled(&macro_path, Command::Duplicate),
            "duplicate"
        );
        assert!(app.command_enabled(&Path::root(), Command::New), "new");
        assert!(app.command_enabled(&Path::root(), Command::Undo), "undo");
        assert!(
            !app.command_enabled(&Path::root(), Command::Redo),
            "redo-empty"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::StopRun),
            "stop-idle"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::DismissWarnings),
            "no-warnings"
        );
        // Dirty draft: Save enables.
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 42;
            }
        }
        app.recompute_draft_dirty();
        assert!(
            app.command_enabled(&action_path, Command::Save),
            "dirty-save"
        );
        // While a macro runs, every command that changes it is off.
        app.running = Some(app.jobs.spawn(|| ()));
        assert!(
            !app.command_enabled(&action_path, Command::Save),
            "running-save"
        );
        assert!(
            !app.command_enabled(&macro_path, Command::Delete),
            "running-delete"
        );
        assert!(
            !app.command_enabled(&macro_path, Command::Rename),
            "running-rename"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::New),
            "running-new"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::Undo),
            "running-undo"
        );
        assert!(
            app.command_enabled(&Path::root(), Command::StopRun),
            "running-stop"
        );
        assert!(
            app.command_enabled(&action_path, Command::Revert),
            "running-revert-discards-local-edits"
        );
        app.running = None;
        // A warning enables its dismiss.
        app.problems.lock().warning(Path::root(), "careful");
        assert!(
            app.command_enabled(&Path::root(), Command::DismissWarnings),
            "warnings-dismiss"
        );
    }

    /// A read-only library (db.yaml did not load) enables no change.
    #[test]
    fn command_enablement_on_a_readonly_library() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(data.db_file(), "this is not a db\n").expect("bad db");
        let mut app = SqyreApp::load(&data).expect("app opens read-only");
        assert!(!app.writable(), "no writer");
        assert!(
            !app.command_enabled(&Path::root(), Command::New),
            "readonly-new"
        );
        assert!(
            !app.command_enabled(&Path::root(), Command::Undo),
            "readonly-undo"
        );
    }

    /// A case-only change is a change: dirty is measured over wire bytes.
    #[test]
    fn a_case_only_edit_is_dirty() {
        let (mut app, _dir, _macro_id, _action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.name = "find".to_string();
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty, "case-only rename counts");
    }

    /// The library changes under an open draft: the draft rebases onto
    /// the new base, keeps its edits, and says so once.
    #[test]
    fn a_draft_rebases_when_its_action_changed_elsewhere() {
        let (mut app, _dir, _macro_id, action_id) = app_with_macro();
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::ImageSearch(search) = &mut draft.value.kind {
                search.blur = 99;
            }
        }
        app.recompute_draft_dirty();
        // Commit a different blur through the door, as another change would.
        let scope = Path::root();
        let target = app
            .handle
            .library()
            .target::<kind::Action>(action_id)
            .expect("target");
        let mut other = app.handle.library().draft::<Action>(target).expect("draft");
        if let ActionKind::ImageSearch(search) = &mut other.value.kind {
            search.blur = 7;
        }
        assert!(app.commit_ops(vec![Op::update(other)], &scope));
        app.refresh_derived();
        let draft = app.draft.as_ref().expect("draft kept");
        match &draft.value.kind {
            ActionKind::ImageSearch(search) => assert_eq!(search.blur, 99, "edits kept"),
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        match &app.draft_base.expect("base").kind {
            ActionKind::ImageSearch(search) => {
                assert_eq!(search.blur, 7, "base is the new library value")
            }
            other => panic!("expected ImageSearch, got {other:?}"),
        }
        assert!(app.draft_dirty, "still dirty against the new base");
        let warnings: Vec<String> = app
            .problems
            .lock()
            .iter()
            .filter(|p| p.severity == Severity::Warning)
            .map(|p| p.message.clone())
            .collect();
        assert!(
            warnings.iter().any(|m| m.contains("changed elsewhere")),
            "{warnings:?}"
        );
    }

    /// Delete asks first: the prompt shows the preview, Confirm commits
    /// as one step, Cancel commits nothing.
    #[test]
    fn delete_asks_before_it_commits() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
        assert!(app.pending_delete.is_some(), "pending after Delete");
        assert!(
            app.handle.library().macros().by_id(macro_id).is_some(),
            "nothing committed yet"
        );
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("Delete macro Farm?"),
            "confirm prompt shows the preview"
        );
        harness.click_label("Cancel");
        harness.run_steps(2);
        let state = harness.state();
        assert!(state.pending_delete.is_none(), "cancel clears the pending");
        assert!(
            state.handle.library().macros().by_id(macro_id).is_some(),
            "cancel commits nothing"
        );
    }

    #[test]
    fn delete_confirm_commits_one_step() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        let macro_path = Path::macro_(macro_id);
        app.apply(vec![Intent::Run(macro_path.clone(), Command::Delete)]);
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Delete");
        harness.run_steps(2);
        {
            let state = harness.state();
            assert!(state.pending_delete.is_none());
            assert!(
                state.handle.library().macros().by_id(macro_id).is_none(),
                "confirmed delete committed"
            );
        }
        assert!(
            harness.state_mut().undo_state().can_undo,
            "the delete is one undo step"
        );
    }

    /// Keyboard move: Run(path + move-up, Move) swaps adjacent siblings
    /// through the same commit door as a drag.
    #[test]
    fn keyboard_move_swaps_adjacent_actions() {
        let (mut app, _dir, macro_id, _first_id) = app_with_macro();
        // Add a second named Image Search after the first.
        let scope = Path::root();
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Second".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_next_persist::InTree {
                parent: sqyre_next_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_next_domain::InsertSlot::Last,
            },
            second,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        let second_id = app.tree_rows[2].node.owner();
        let labels_before: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels_before[1].contains("Find"), "{labels_before:?}");
        assert!(labels_before[2].contains("Second"), "{labels_before:?}");
        let up_path = Path::action(second_id).child(Segment::Field("move-up"));
        assert!(
            app.command_enabled(&up_path, Command::Move),
            "move-up enabled"
        );
        app.apply(vec![Intent::Run(up_path, Command::Move)]);
        let labels_after: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels_after[1].contains("Second"), "{labels_after:?}");
        assert!(labels_after[2].contains("Find"), "{labels_after:?}");
    }

    fn tagged_macro(app: &mut SqyreApp, name: &str, tags: &[&str]) {
        let meta = MacroMeta {
            tags: tags.iter().map(|t| TagName::new(*t)).collect(),
            ..MacroMeta::default()
        };
        let created = Op::create::<MacroMeta>(EntityName::<kind::Macro>::new(name), meta);
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
    }

    /// The macro list groups by tag path, nested, with counts; a
    /// header click collapses its subtree for the session.
    #[test]
    fn macro_list_groups_by_tag_path_and_collapses() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        let farm = harness.rects_containing("Farm (2)");
        let barley = harness.rects_containing("Barley");
        let wheat_header = harness.rects_containing("Wheat (1)");
        let wheat = harness.rects_containing("Wheat");
        let untagged = harness.rects_containing("Untagged");
        let solo = harness.rects_containing("Solo");
        assert_eq!(farm.len(), 1, "Farm header renders once");
        assert_eq!(barley.len(), 1, "Barley renders");
        assert_eq!(wheat_header.len(), 1, "Wheat subgroup header renders");
        assert_eq!(untagged.len(), 1, "Untagged header renders");
        assert_eq!(solo.len(), 1, "Solo renders");
        assert!(farm[0][1] < barley[0][1], "header above its rows");
        assert!(
            barley[0][1] < wheat[0][1],
            "direct row above the subgroup's row"
        );
        assert!(untagged[0][1] < solo[0][1], "Untagged above its rows");
        assert!(solo[0][1] > wheat[0][1], "Untagged group is trailing");
        harness.click_label("Farm (2)");
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Wheat").is_empty(),
            "collapsed group hides its rows"
        );
        assert!(
            harness.rects_containing("Barley").is_empty(),
            "collapse covers direct rows too"
        );
        assert_eq!(
            harness.rects_containing("Solo").len(),
            1,
            "other groups stay"
        );
    }

    #[test]
    fn audit_scene_grouped_macro_list_screenshot() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Barley", &["Farm"]);
        tagged_macro(&mut app, "Wheat", &["Farm/Wheat"]);
        tagged_macro(&mut app, "Solo", &[]);
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run();
        assert!(harness.has_label_contains("Farm (2)"));
        assert!(harness.has_label_contains("Untagged"));
        if env::audit_requested() {
            let kept = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("macros-grouped-list.png"))
                .expect("grouped list renders to a screenshot");
        }
    }

    /// A macro that does not load sits in Untagged, opens its load
    /// error, and its only command is Delete — through the confirm.
    #[test]
    fn a_broken_macro_lists_untagged_and_deletes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.db_file(),
            "macros:\n  Good:\n    root:\n      type: loop\n      name: root\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
        )
        .expect("db");
        let app = SqyreApp::load(&data).expect("app loads");
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        assert!(harness.has_label_contains("Bad"), "broken row renders");
        assert!(
            harness.has_label_contains("Untagged"),
            "in the Untagged group"
        );
        harness.click_label("Bad ⚠");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.selected_broken.is_some(),
            "selecting the row selects the broken macro"
        );
        // Selecting it opens its YAML in the YAML Builder (shell.md);
        // back in the tree view its load error and Delete show.
        assert_eq!(state.macro_view, MacroCenterKind::YamlBuilder);
        harness.click_label("Macro tree");
        harness.run_steps(2);
        assert!(
            harness.has_label_contains("does not load"),
            "its load error shows"
        );
        harness.click_label("Delete");
        harness.run_steps(2);
        assert!(
            harness.state().pending_delete.is_some(),
            "delete asks first"
        );
        assert!(harness.has_label_contains("Delete macro Bad?"));
        // The prompt's Delete and the centre's Delete share a name;
        // confirm by intent here (the prompt button itself is covered
        // by the renderer's confirm fixture and the loaded-macro flow).
        harness
            .state_mut()
            .apply(vec![Intent::Confirm(broken_path())]);
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().broken_macros().is_empty(),
            "confirmed delete committed"
        );
        let saved = std::fs::read_to_string(data.db_file()).unwrap();
        assert!(!saved.contains("not_a_real_action"), "{saved}");
    }

    /// The meta form edits a MacroMeta draft and saves it as one commit.
    #[test]
    fn macro_meta_saves_as_one_commit() {
        let (mut app, _dir, macro_id, _action_id) = app_with_macro();
        app.ensure_meta_draft();
        {
            let draft = app.meta_draft.as_mut().expect("meta draft");
            draft.value.global_delay = 42;
        }
        app.recompute_meta_dirty();
        assert!(app.meta_dirty);
        let path = Path::macro_(macro_id);
        assert!(
            app.command_enabled(&path, Command::Save),
            "dirty meta saves"
        );
        app.apply(vec![Intent::Run(path, Command::Save)]);
        let (_, macro_) = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro");
        assert_eq!(macro_.meta.global_delay, 42);
        assert!(!app.meta_dirty, "clean after save");
    }

    /// Alt+ArrowDown in the tree moves the selected action beside its
    /// sibling through Command::Move, end to end.
    #[test]
    fn alt_arrow_moves_the_selected_action() {
        let (mut app, _dir, macro_id, first_id) = app_with_macro();
        let scope = Path::root();
        let root_id = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .id;
        let second = Action::new(ActionKind::ImageSearch(Box::new(ImageSearch {
            name: "Second".to_string(),
            ..Default::default()
        })));
        let insert = Op::create::<Action>(
            sqyre_next_persist::InTree {
                parent: sqyre_next_domain::TreeNodeRef::Action(root_id),
                slot: sqyre_next_domain::InsertSlot::Last,
            },
            second,
        );
        assert!(app.commit_ops(vec![insert], &scope));
        app.refresh_derived();
        app.selected_macro = Some(macro_id);
        app.selected_action = Some(first_id);
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.alt_arrow(true);
        harness.run_steps(2);
        let state = harness.state();
        let labels: Vec<&str> = state.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels[1].contains("Second"), "moved down: {labels:?}");
        assert!(labels[2].contains("Find"), "moved down: {labels:?}");
    }

    /// The input family through the Add Action picker: insert a Mouse
    /// Move after the selection, point it, and save it as one commit.
    #[test]
    fn add_action_picker_inserts_a_mouse_move_and_saves_it() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Add action");
        harness.run_steps(1);
        harness.click_label("Mouse Move");
        harness.run_steps(2);
        let state = harness.state();
        let labels: Vec<&str> = state.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(labels[1].contains("Find"), "{labels:?}");
        assert!(labels[2].contains("Move"), "{labels:?}");
        let move_id = state.selected_action.expect("new action selected");
        {
            let state = harness.state_mut();
            let draft = state.draft.as_mut().expect("move draft");
            if let ActionKind::Move(move_) = &mut draft.value.kind {
                move_.point = sqyre_next_domain::CoordRef::parse("General~Monitor 1 Top Left");
            } else {
                panic!("expected Move draft");
            }
            state.recompute_draft_dirty();
            assert!(state.draft_dirty);
        }
        harness.run_steps(1);
        harness.click_label("Save action");
        harness.run_steps(2);
        let state = harness.state();
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(move_id)
            .expect("saved move");
        match &saved.kind {
            ActionKind::Move(move_) => {
                assert_eq!(move_.point.to_wire(), "General~Monitor 1 Top Left")
            }
            other => panic!("expected Move, got {other:?}"),
        }
    }

    /// The flow family: each type inserts through the picker's
    /// dispatch (the same `New` intent its rows emit), selects, and
    /// the last one's field edit saves as one commit.
    #[test]
    fn flow_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 8] = [
            ("Wait", |k| matches!(k, ActionKind::Wait(_))),
            ("Prompt", |k| matches!(k, ActionKind::Prompt(_))),
            ("Break / Continue", |k| matches!(k, ActionKind::LoopJump(_))),
            ("Set", |k| matches!(k, ActionKind::SetVariable(_))),
            ("Save to", |k| matches!(k, ActionKind::SaveVariable(_))),
            ("Loop", |k| matches!(k, ActionKind::Loop(_))),
            ("If", |k| matches!(k, ActionKind::Conditional(_))),
            ("Run macro", |k| matches!(k, ActionKind::RunMacro(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(
                want(&draft.value.kind),
                "{label} inserted, got {:?}",
                draft.value.kind
            );
        }
        // The last inserted (Run Macro) edits and saves as one commit.
        let action_id = app.selected_action.expect("run macro selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::RunMacro(run) = &mut draft.value.kind {
                run.macro_name = EntityName::<kind::Macro>::new("Farm");
            }
        }
        app.recompute_draft_dirty();
        assert!(app.draft_dirty);
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved run macro");
        assert!(
            matches!(&saved.kind, ActionKind::RunMacro(run) if run.macro_name.as_str() == "Farm")
        );
    }

    /// The detection family beyond the slice's Image Search: OCR and
    /// Find Pixel insert through the picker dispatch and save edits.
    #[test]
    fn detection_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 2] = [
            ("OCR", |k| matches!(k, ActionKind::Ocr(_))),
            ("Find pixel", |k| matches!(k, ActionKind::FindPixel(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(want(&draft.value.kind), "{label} inserted");
        }
        // The last inserted was Find Pixel; add OCR again for the edit
        // round-trip on its name field.
        let path = Path::root().child(Segment::Named("OCR"));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.ensure_draft();
        let action_id = app.selected_action.expect("ocr selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::Ocr(ocr) = &mut draft.value.kind {
                ocr.name = "Read".to_string();
            }
        }
        app.recompute_draft_dirty();
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved ocr");
        assert!(matches!(&saved.kind, ActionKind::Ocr(ocr) if ocr.name == "Read"));
    }

    /// The iteration family: ForEachRow, ForEachCell, NavigateSelect
    /// and NavigateKey insert through the picker dispatch and save.
    #[test]
    fn iteration_actions_insert_edit_and_save() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        type KindCheck = fn(&ActionKind) -> bool;
        let cases: [(&str, KindCheck); 4] = [
            ("For each row", |k| matches!(k, ActionKind::ForEachRow(_))),
            ("For each cell", |k| matches!(k, ActionKind::ForEachCell(_))),
            ("Navigate Select", |k| {
                matches!(k, ActionKind::NavigateSelect(_))
            }),
            ("Nav Key", |k| matches!(k, ActionKind::NavigateKey(_))),
        ];
        for (label, want) in cases {
            let path = Path::root().child(Segment::Named(label));
            app.apply(vec![Intent::Run(path, Command::New)]);
            app.ensure_draft();
            let draft = app.draft.as_ref().expect("inserted draft");
            assert!(want(&draft.value.kind), "{label} inserted");
        }
        // Edit round-trip on a fresh Navigate Key's chord.
        let path = Path::root().child(Segment::Named("Nav Key"));
        app.apply(vec![Intent::Run(path, Command::New)]);
        app.ensure_draft();
        let action_id = app.selected_action.expect("navkey selected");
        {
            let draft = app.draft.as_mut().expect("draft");
            if let ActionKind::NavigateKey(key) = &mut draft.value.kind {
                key.chord = vec![sqyre_next_domain::Key::Esc];
            }
        }
        app.recompute_draft_dirty();
        app.apply(vec![Intent::Run(Path::action(action_id), Command::Save)]);
        let saved = app
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .root
            .find_by_id(action_id)
            .expect("saved navkey");
        assert!(
            matches!(&saved.kind, ActionKind::NavigateKey(key) if key.chord == [sqyre_next_domain::Key::Esc]),
            "saved kind: {:?}",
            saved.kind
        );
    }

    /// The Variables view: declared rows (a bad Number start marked),
    /// runtime values, built-ins; editing the start to a number saves,
    /// while a non-number is refused at the strip.
    #[test]
    fn variables_view_marks_and_gates_a_number_start() {
        use sqyre_next_domain::VariableType;
        use sqyre_next_ports::RuntimeVars as _;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let target = app
            .handle
            .library()
            .target::<kind::Macro>(macro_id)
            .expect("target");
        let decl = sqyre_next_domain::VariableDecl {
            type_: VariableType::Number,
            initial_value: "abc".to_string(),
            ..sqyre_next_domain::VariableDecl::default()
        };
        let created = Op::create::<sqyre_next_domain::VariableDecl>(
            sqyre_next_persist::InMacro {
                macro_: target,
                name: EntityName::<kind::Variable>::new("count"),
            },
            decl,
        );
        assert!(app.commit_ops(vec![created], &Path::root()));
        app.refresh_derived();
        let row = &app.variable_rows[0];
        assert_eq!(row.name, "count");
        assert!(row.problem, "a non-number Number start is marked");
        let variable_id = row.id;
        // Publish a runtime value, as a run would.
        app.shared
            .live_vars
            .publish(&[(EntityName::<kind::Variable>::new("count"), "41".to_string())]);
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Variables");
        harness.run_steps(2);
        assert_eq!(harness.state().macro_view, MacroCenterKind::Variables);
        assert!(
            harness.has_label_contains("count: Number"),
            "declared row shows"
        );
        assert!(
            harness.has_label_contains("count = 41"),
            "runtime row shows"
        );
        assert!(
            harness.has_label_contains("foundX") || harness.has_label_contains("CellX"),
            "built-ins show"
        );
        harness.click_label("count: Number ⚠");
        harness.run_steps(2);
        let state = harness.state_mut();
        assert_eq!(state.selected_variable, Some(variable_id));
        state.ensure_var_draft();
        // A non-number start is refused at Save; fixing it saves.
        {
            let draft = state.var_draft.as_mut().expect("var draft");
            draft.value.initial_value = "xyz".to_string();
        }
        state.recompute_var_dirty();
        state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .variable_decls
            .by_id(variable_id)
            .map(|(_, decl)| decl.initial_value.clone());
        assert_eq!(
            saved.as_deref(),
            Some("abc"),
            "refused save kept the stored value"
        );
        {
            let draft = state.var_draft.as_mut().expect("var draft");
            draft.value.initial_value = "42".to_string();
        }
        state.recompute_var_dirty();
        state.apply(vec![Intent::Run(variable_path(variable_id), Command::Save)]);
        let saved = state
            .handle
            .library()
            .macros()
            .by_id(macro_id)
            .expect("macro")
            .1
            .variable_decls
            .by_id(variable_id)
            .map(|(_, decl)| decl.initial_value.clone());
        assert_eq!(saved.as_deref(), Some("42"), "fixed start saved");
    }

    /// The YAML Builder loads the selected macro as a document;
    /// Apply commits the edited document as one step.
    #[test]
    fn yaml_builder_applies_the_edited_document() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        let macro_id = app.macro_names[0].0;
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert_eq!(state.macro_view, MacroCenterKind::YamlBuilder);
            assert!(
                state.yaml_text.contains("name: Farm"),
                "{}",
                state.yaml_text
            );
            assert!(
                state.yaml_text.contains("globaldelay: 0"),
                "{}",
                state.yaml_text
            );
            state.yaml_text = state.yaml_text.replace("globaldelay: 0", "globaldelay: 7");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        {
            let state = harness.state();
            // Identity is the name: the document replaced the macro
            // wholesale under the same name (a fresh internal id).
            let macro_ = state
                .handle
                .library()
                .macro_(&NameKey::of("Farm"))
                .expect("macro under its name");
            assert_eq!(macro_.meta.global_delay, 7, "edited document committed");
            let _ = macro_id;
        }
        assert!(harness.state_mut().undo_state().can_undo, "one undo step");
    }

    /// A broken macro opens in the YAML Builder as written (selecting
    /// its row switches views); fixing the text and applying repairs it.
    #[test]
    fn yaml_builder_repairs_a_broken_macro() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(
            data.db_file(),
            "macros:\n  Bad:\n    root: { type: not_a_real_action }\nprograms: {}\n",
        )
        .expect("db");
        let app = SqyreApp::load(&data).expect("app loads");
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Bad ⚠");
        harness.run_steps(2);
        {
            let state = harness.state_mut();
            assert_eq!(
                state.macro_view,
                MacroCenterKind::YamlBuilder,
                "builder opens"
            );
            assert!(
                state.yaml_text.contains("not_a_real_action"),
                "as written: {}",
                state.yaml_text
            );
            state.yaml_text = sqyre_next_serialize::encode_macro_document(
                &EntityName::<kind::Macro>::new("Bad"),
                &sqyre_next_domain::Macro::with_meta(MacroMeta::default()),
            )
            .expect("encode fixed");
        }
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().broken_macros().is_empty(),
            "repaired"
        );
        assert!(state.handle.library().macro_(&NameKey::of("Bad")).is_some());
    }

    /// Invalid YAML is refused with a problem and commits nothing;
    /// with no macro selected the builder imports a new one.
    #[test]
    fn yaml_builder_refuses_invalid_and_imports_new() {
        let (app, _dir, macro_id, _action_id) = app_with_macro();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("YAML Macro Builder");
        harness.run_steps(2);
        harness.state_mut().yaml_text = "root: [broken\n".to_string();
        harness.run_steps(1);
        harness.click_label("Apply");
        harness.run_steps(2);
        let state = harness.state();
        assert!(
            state.handle.library().macros().by_id(macro_id).is_some(),
            "macro untouched"
        );
        let messages: Vec<String> = state
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect();
        assert!(messages.iter().any(|m| m.contains("YAML:")), "{messages:?}");
        // Import: no selection (fresh app), blank text replaced by a doc.
        let (mut app2, _dir2) = fixture_app();
        app2.macro_view = MacroCenterKind::YamlBuilder;
        app2.ensure_yaml_loaded();
        app2.yaml_text = sqyre_next_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Imported"),
            &sqyre_next_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode");
        app2.apply(vec![Intent::Run(Path::root(), Command::Save)]);
        assert!(app2
            .handle
            .library()
            .macro_(&NameKey::of("Imported"))
            .is_some());
    }

    /// The AI Builder: describe, generate a prompt naming the actions
    /// and catalog, paste a reply, import it as a new selected macro;
    /// a whole database as the reply is refused.
    #[test]
    fn ai_builder_generates_a_prompt_and_imports() {
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        app.macro_view = MacroCenterKind::AiBuilder;
        app.ai_draft = "Click the start button when it appears".to_string();
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-generate")),
        )]);
        let prompt = app.ai_prompt.clone();
        assert!(prompt.contains("Click the start button"), "{prompt}");
        assert!(prompt.contains("Mouse Move"), "action table: {prompt}");
        assert!(prompt.contains("General"), "catalog named: {prompt}");
        assert!(prompt.contains("name: <the macro's name>"), "{prompt}");
        // Import a valid reply.
        app.ai_import = sqyre_next_serialize::encode_macro_document(
            &EntityName::<kind::Macro>::new("Imported AI"),
            &sqyre_next_domain::Macro::with_meta(MacroMeta::default()),
        )
        .expect("encode");
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-import")),
        )]);
        assert!(
            app.handle
                .library()
                .macro_(&NameKey::of("Imported AI"))
                .is_some(),
            "imported"
        );
        assert_eq!(app.macro_view, MacroCenterKind::Tree, "shows the import");
        assert!(
            app.selected_macro.is_some_and(|id| app
                .macro_names
                .iter()
                .any(|(mid, name, _, _)| *mid == id && name == "Imported AI")),
            "import selected"
        );
        assert!(app.ai_import.is_empty(), "import text cleared");
        // A whole database is refused.
        app.macro_view = MacroCenterKind::AiBuilder;
        app.ai_import = "macros:\n  X: {}\nprograms: {}\n".to_string();
        let before = app.handle.library().macros().len();
        app.apply(vec![Intent::Edited(
            Path::root().child(Segment::Field("ai-import")),
        )]);
        assert_eq!(
            app.handle.library().macros().len(),
            before,
            "nothing imported"
        );
        let messages: Vec<String> = app
            .problems
            .lock()
            .iter()
            .map(|p| p.message.clone())
            .collect();
        assert!(
            messages.iter().any(|m| m.contains("AI import:")),
            "{messages:?}"
        );
    }

    /// A finished recording inserts its actions and their Temporary
    /// points as one commit — one undo step removes the lot.
    #[test]
    fn recording_inserts_as_one_commit() {
        use sqyre_next_domain::MouseButton;
        let (mut app, _dir) = fixture_app();
        tagged_macro(&mut app, "Farm", &[]);
        app.bridges.recording.arm();
        app.bridges.recording.pointer_at(100, 100);
        app.bridges.recording.on_button(MouseButton::Left, true);
        app.bridges.recording.on_button(MouseButton::Left, false);
        assert!(app.bridges.recording.on_escape(), "esc finished it");
        let _frame = app.frame();
        let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert!(
            labels.iter().any(|l| l.contains("Move")),
            "{labels:?} problems: {:?}",
            app.problems
                .lock()
                .iter()
                .map(|p| p.message.clone())
                .collect::<Vec<_>>()
        );
        assert!(labels.iter().any(|l| l.contains("Press")), "{labels:?}");
        let temporary = app
            .handle
            .library()
            .program(&NameKey::of(sqyre_next_domain::TEMPORARY_PROGRAM))
            .expect("temporary program seeded");
        let point_names: Vec<String> = temporary
            .coordinates
            .values()
            .flat_map(|bucket| {
                bucket
                    .points
                    .entries()
                    .map(|(_, name, _)| name.as_str().to_string())
            })
            .collect();
        assert_eq!(point_names, ["Rec001"], "{point_names:?}");
        app.undo_redo(true);
        let labels: Vec<&str> = app.tree_rows.iter().map(|r| r.label.as_str()).collect();
        assert_eq!(
            labels,
            ["Loop"],
            "one undo removes the recording: {labels:?}"
        );
    }

    /// The Settings page: sections left, basic centre, advanced
    /// right; edits are live and save when settled.
    #[test]
    fn settings_page_edits_live_and_saves_when_settled() {
        let (app, _dir) = fixture_app();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert_eq!(harness.state().page, PageKind::Settings);
        for label in ["General", "Appearance", "Overlay", "Sound", "Data"] {
            assert!(harness.has_label(label), "section {label} in nav");
        }
        assert!(
            !harness.rects_containing("Loop limit").is_empty(),
            "basic field in the centre"
        );
        assert!(
            !harness.rects_containing("Worker threads").is_empty(),
            "advanced field on the right"
        );
        // A live edit saves after the batch, with no draft in between.
        {
            let state = harness.state_mut();
            state.settings.runtime.loop_limit = 5;
            state.apply(vec![]);
        }
        harness.run_steps(1);
        let state = harness.state();
        let text = std::fs::read_to_string(state.data_dir.settings_file()).expect("saved");
        assert!(text.contains("loop_limit: 5"), "{text}");
        // The panic row shows the stored key and can turn it off.
        assert!(harness.has_label_contains("Panic key"));
        harness.click_label("Turn off");
        harness.run_steps(2);
        let state = harness.state();
        assert_eq!(state.settings.runtime.panic_key, None);
        assert_eq!(state.bridges.panic_key.get(), None);
    }

    /// An unusable stored value marks its row on the Settings page.
    #[test]
    fn settings_page_marks_an_unusable_value() {
        let dir = tempfile::tempdir().expect("tempdir");
        let data = DataDir::at(dir.path().join("data"));
        data.create().expect("data dir");
        std::fs::write(data.settings_file(), "runtime:\n  loop_limit: 0\n").expect("settings");
        let app = SqyreApp::load(&data).expect("app loads");
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("⚠").is_empty(),
            "the unusable loop limit is marked"
        );
    }

    /// Settings search filters sections by everyday words; the Data
    /// section's reload reads the library from disk again.
    #[test]
    fn settings_search_and_reload() {
        let (app, dir) = fixture_app();
        let mut harness = sqyre_next_ui::test::Harness::with_size(app, [1200.0, 800.0]);
        harness.run_steps(2);
        harness.click_label("Settings");
        harness.run_steps(2);
        harness.type_into_label("Search settings", "backup");
        harness.run_steps(2);
        assert!(harness.has_label("Data"), "backup finds Data");
        assert!(!harness.has_label("Appearance"), "others filtered out");
        harness.click_label("Data");
        harness.run_steps(2);
        assert_eq!(
            harness.state().selected_section,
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
                .handle
                .library()
                .macro_(&NameKey::of("External"))
                .is_some(),
            "reloaded from disk"
        );
    }

    /// Owner-copy broken count for the 0d live gate: set
    /// `SQYRE_OWNER_DATA_COPY` to a copied `~/.sqyre-next` data dir.
    #[test]
    fn owner_copy_broken_count() {
        let Some(path) = env::owner_data_copy() else {
            return;
        };
        let handle = LibraryHandle::load(&DataDir::at(&path));
        let library = handle.library();
        println!(
            "owner copy: {} macros, {} broken macros, {} programs, {} broken programs",
            library.macros().len(),
            library.broken_macros().len(),
            library.programs().len(),
            library.broken_programs().len()
        );
        for broken in library.broken_macros() {
            println!("broken macro: {} ({})", broken.name(), broken.error());
        }
        for broken in library.broken_programs() {
            println!("broken program: {}", broken.name());
        }
    }
}
