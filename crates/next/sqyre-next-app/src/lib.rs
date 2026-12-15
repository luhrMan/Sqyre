#![forbid(unsafe_code)]

//! The next app (slice): root value, view state, intent dispatcher
//! and service wiring. It names no egui type; the renderer in
//! `sqyre-next-ui` draws and the shell drives frames.

mod catalog;
#[cfg(test)]
mod env;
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
    ActionFormView, MacroCenterView, MacroListView, MacroPageView, PageView, SqyreRoot, StatusView,
    ToolbarView,
};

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
    rename_text: String,
    running: Option<JobId>,
    running_macro: Option<EntityName<kind::Macro>>,
    running_macro_id: Option<EntityId<kind::Macro>>,
    macro_names: Vec<(EntityId<kind::Macro>, String, bool)>,
    /// The macro list's filter query; its sort choice is persisted in
    /// `settings.ui.macro_sort` and mirrored here for the frame.
    macro_query: String,
    macro_sort: SortDir,
    /// Derived display rows: `macro_names` filtered by the query
    /// and ordered by the sort, rebuilt on query/sort/commit. The
    /// last flag is the row's problem mark (I17), refreshed per
    /// problems generation.
    macro_rows: Vec<(EntityId<kind::Macro>, String, bool, bool)>,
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
        let seed_error = seed::seed_general(&mut handle, &adapters.capture, &mut live_filters)
            .err()
            .map(|error| error.to_string());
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
        } else {
            let unusable = app.settings.unusable_rows();
            if !unusable.is_empty() {
                let names: Vec<&str> = unusable.iter().map(|row| row.field).collect();
                app.problems.lock().error(
                    Path::root(),
                    format!(
                        "{} setting value(s) could not be used as stored: {}",
                        unusable.len(),
                        names.join(", ")
                    ),
                );
            }
        }
        app.sync_panic_key();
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
            self.selected_action = None;
            return;
        };
        match library.draft::<Action>(target) {
            Some(draft) => {
                self.draft_base = Some(draft.value.clone());
                self.draft = Some(draft);
            }
            None => {
                self.draft = None;
                self.draft_base = None;
                self.selected_action = None;
            }
        }
    }

    fn draft_dirty(&self) -> bool {
        match (&self.draft, &self.draft_base) {
            (Some(draft), Some(base)) => &draft.value != base,
            _ => false,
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
            .map(|(id, name, _macro)| {
                (
                    id,
                    name.as_str().to_string(),
                    matches!(library.runnable(id), Some(Ok(_))),
                )
            })
            .collect();
        if !self
            .macro_names
            .iter()
            .any(|(id, _, _)| Some(*id) == self.selected_macro)
        {
            self.selected_macro = self.macro_names.first().map(|(id, _, _)| *id);
            self.selected_action = None;
            self.draft = None;
            self.draft_base = None;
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
            let still_there = self
                .selected_macro
                .and_then(|id| library.macros().by_id(id))
                .is_some_and(|(_, macro_)| macro_.root.find_by_id(action_id).is_some());
            if !still_there {
                self.selected_action = None;
                self.draft = None;
                self.draft_base = None;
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
        for (id, _, _, problem) in &mut self.macro_rows {
            *problem = scopes.contains(&Path::macro_(*id));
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
        if !self.draft_dirty() {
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
                self.draft = None;
                self.draft_base = None;
                self.refresh_derived();
            }
            Err(error) => self.report(Path::root(), error.to_string()),
        }
    }

    fn select(&mut self, path: &Path) {
        match path.segments().last() {
            Some(Segment::Macro(id)) => {
                let id = *id;
                if self.selected_macro != Some(id) {
                    self.selected_macro = Some(id);
                    self.selected_action = None;
                    self.draft = None;
                    self.draft_base = None;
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
            }
            _ => {}
        }
    }

    /// Rebuild the macro list's display rows from the full list,
    /// the query and the sort. Called on a commit (via
    /// `refresh_derived`) and on a search-row edit, never per frame.
    fn recompute_macro_rows(&mut self) {
        let mut rows: Vec<_> = self
            .macro_names
            .iter()
            .filter(|(_, name, _)| name_matches(&self.macro_query, name))
            .map(|(id, name, runnable)| (*id, name.clone(), *runnable, false))
            .collect();
        if self.macro_sort == SortDir::Descending {
            rows.reverse();
        }
        self.macro_rows = rows;
    }

    fn edited(&mut self, path: &Path) {
        // The macro list's search row: query or sort changed.
        if path
            .segments()
            .iter()
            .any(|segment| matches!(segment, Segment::Field("search")))
        {
            self.recompute_macro_rows();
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

    fn delete_selected(&mut self, path: &Path) {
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
        let scope = Path::macro_(id);
        if self.commit_ops(vec![Op::delete(target)], &scope) {
            self.refresh_derived();
        }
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
        match command {
            Command::RunMacro => self.launch_selected(),
            Command::StopRun => self.bridges.stop.raise(),
            Command::Save => self.save_draft(),
            Command::Revert => {
                self.draft = None;
                self.draft_base = None;
                if let Some(id) = self.selected_action {
                    self.problems.lock().retain_not_at(&Path::action(id));
                }
            }
            Command::Undo => self.undo_redo(true),
            Command::Redo => self.undo_redo(false),
            Command::Rename => self.rename_selected(path),
            Command::Delete => self.delete_selected(path),
            Command::New => self.new_macro(),
            Command::Duplicate => self.duplicate_selected(path),
            Command::DismissWarnings => self.problems.lock().dismiss_warnings(),
            Command::Move => {}
        }
    }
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
    app.macro_names.iter().map(|(id, _, _)| *id).collect()
}

fn select_new_macro(app: &mut SqyreApp, before: &HashSet<EntityId<kind::Macro>>) {
    if let Some((id, _, _)) = app
        .macro_names
        .iter()
        .find(|(id, _, _)| !before.contains(id))
    {
        app.selected_macro = Some(*id);
        app.selected_action = None;
        app.draft = None;
        app.draft_base = None;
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
        self.refresh_problem_flags();
        self.ensure_draft();
        let undo = self
            .handle
            .writer()
            .map(|writer| writer.undo_state())
            .unwrap_or_default();
        let selected = self.selected_macro;
        let macro_path = selected.map(Path::macro_);
        let can_run = selected.is_some_and(|id| {
            self.macro_names
                .iter()
                .any(|(mid, _, runnable)| *mid == id && *runnable)
        });
        let dirty = self.draft_dirty();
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
        Frame {
            root: SqyreRoot {
                toolbar: ToolbarView {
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
                page: PageView::Macros(MacroPageView {
                    list: MacroListView {
                        macros: &self.macro_rows,
                        selected,
                        query: &mut self.macro_query,
                        sort: &mut self.macro_sort,
                    },
                    center: MacroCenterView {
                        rows: &self.tree_rows,
                        selected_action: self.selected_action,
                        macro_path: macro_path.unwrap_or_default(),
                        rename_text: &mut self.rename_text,
                    },
                    form: ActionFormView {
                        draft: self.draft.as_mut(),
                        action_id: self.selected_action,
                        dirty,
                    },
                }),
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
                Intent::Open(_) | Intent::Close(_) | Intent::Confirm(_) => {}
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
            messages
                .iter()
                .any(|m| m.contains("could not be used as stored")),
            "{messages:?}"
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
        assert!(app.draft_dirty());
        app.save_draft();
        assert!(!app.draft_dirty());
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
            !app.draft_dirty(),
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
            state
                .macro_rows
                .iter()
                .find(|(id, _, _, _)| *id == macro_id)
                .is_some_and(|(_, _, _, problem)| *problem),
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
