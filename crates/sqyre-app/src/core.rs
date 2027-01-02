//! What every area shares: the library and what derives from it. Nothing a
//! page selects, types, filters or opens belongs here.

use sqyre_domain::LogType;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::Hash;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use sqyre_bridges::Bridges;
use sqyre_domain::{kind, EntityId, NameKey, Resolution, TagName};
use sqyre_persist::settings::bounds::SOUND_VOLUME;
use sqyre_persist::{
    DataDir, Entity, Library, LibraryHandle, LiveHolders, Op, SaveError, Settings, Writer,
};
use sqyre_ports::Cue;
use sqyre_ui::{FrameCx, Jobs, LibraryCx, Path, Problem, Problems};

use crate::catalog::{
    build_coord_geometries, build_ref_options, item_tags, load_entity_images, load_program_icons,
    macro_tags, EntityImages, LibraryCatalog, LibraryLookup,
};
use crate::seed;
use crate::services::{AdapterSet, PromptService, SharedSinks};

/// How long the status line says what was undone or redone.
pub(crate) const STEP_NOTE_FOR: Duration = Duration::from_secs(4);

/// The services and library data every area can reach.
pub(crate) struct Core {
    pub(crate) library: LibraryData,
    pub(crate) platform: Platform,
    pub(crate) report: Report,
    pub(crate) settings: SettingsStore,
    /// What a frame draws with. Its library part is rebuilt on a commit;
    /// the rest lasts as long as the app.
    pub(crate) cx: FrameCx,
    /// What the last undo or redo did, and when.
    pub(crate) step_note: Option<(String, Instant)>,
}

/// The library, where it lives, and the caches rebuilt from it on a
/// commit.
pub(crate) struct LibraryData {
    pub(crate) handle: LibraryHandle,
    /// Counts what changed the library: a commit, an undo or redo, and
    /// a reload. The caches are rebuilt when it has moved.
    pub(crate) generation: u64,
    pub(crate) data_dir: DataDir,
    /// The primary monitor's resolution at startup: of a program's
    /// recordings of its places, the one made at it counts, and new
    /// places are recorded at it.
    pub(crate) primary: Option<Resolution>,
    /// The tags whose macros' hotkeys are armed; none arms them all, and
    /// a blank one stands for untagged macros. Saved in the settings.
    pub(crate) live_filters: Vec<TagName>,
    /// The focused program's tags, in place of the chosen ones while the
    /// hotkeys follow it. Not saved.
    pub(crate) followed_tags: Option<Vec<TagName>>,
    pub(crate) lookup: Arc<LibraryLookup>,
    pub(crate) catalog: Arc<LibraryCatalog>,
    /// Every bound program's saved process icon bytes, by name
    /// key (derived at refresh; the selected program's entry may
    /// freshen when its file derivation runs).
    pub(crate) program_icons: HashMap<NameKey, Arc<[u8]>>,
    /// Every program entity's saved images, for the icon grids, tooltips
    /// and canvases (rebuilt at commit).
    pub(crate) images: EntityImages,
}

impl LibraryData {
    /// The tags whose macros' hotkeys are armed now; none arms them all.
    pub(crate) fn armed_tags(&self) -> &[TagName] {
        self.followed_tags.as_deref().unwrap_or(&self.live_filters)
    }

    /// Read the saved icons from the library's files.
    pub(crate) fn read_icons(&mut self) {
        let library = self.handle.library();
        self.program_icons = load_program_icons(library, &self.data_dir);
        self.images = load_entity_images(library, &self.data_dir);
    }

    /// Hold a freshly loaded library in place of this one.
    pub(crate) fn replace(&mut self, handle: LibraryHandle) {
        self.handle = handle;
        self.generation += 1;
    }
}

impl Core {
    /// Preview and commit `ops` as one step, reporting any refusal or
    /// save failure as a problem at `scope`. Whether the commit landed.
    pub(crate) fn commit(&mut self, ops: Vec<Op>, scope: &Path) -> bool {
        let Some(writer) = self.library.handle.writer() else {
            self.report.error(
                scope.clone(),
                "the library did not load, so nothing was saved",
            );
            return false;
        };
        let cue = if ops.iter().any(Op::adds) {
            Some(Cue::Add)
        } else {
            ops.iter().any(Op::deletes).then_some(Cue::Delete)
        };
        let done = seed::commit(writer, ops, &mut self.library.live_filters);
        let landed = self.landed(done.map_err(|error| error.to_string()), scope);
        if let Some(cue) = cue.filter(|_| landed) {
            self.play(cue);
        }
        landed
    }

    /// Commit `change` to the own fields of entity `id`, which `scope`
    /// names. Whether it landed.
    pub(crate) fn update<E: Entity>(
        &mut self,
        id: EntityId<E::Kind>,
        scope: &Path,
        change: impl FnOnce(&mut E),
    ) -> bool {
        let library = self.library.handle.library();
        let target = library.target::<E::Kind>(id);
        let Some(mut draft) = target.and_then(|target| library.draft::<E>(target)) else {
            return false;
        };
        change(&mut draft.value);
        self.commit(vec![Op::update(draft)], scope)
    }

    /// Commit `op`, which makes something, and find what it made: the one
    /// of `held` that was not there before.
    pub(crate) fn commit_new<T: Eq + Hash>(
        &mut self,
        op: Op,
        scope: &Path,
        held: impl Fn(&Library) -> Vec<T>,
    ) -> Option<T> {
        let before: HashSet<T> = held(self.library.handle.library()).into_iter().collect();
        if !self.commit(vec![op], scope) {
            return None;
        }
        let mut after = held(self.library.handle.library()).into_iter();
        after.find(|one| !before.contains(one))
    }

    /// Give the runs and the fields the library as it is now, with the icons
    /// read last.
    pub(crate) fn offer_library(&mut self) {
        let data = &mut self.library;
        let library = data.handle.library().clone();
        data.lookup = Arc::new(LibraryLookup::new(library.clone()));
        let catalog = LibraryCatalog::new(library.clone(), data.data_dir.clone());
        data.catalog = Arc::new(catalog);
        self.cx.set_library(LibraryCx {
            options: build_ref_options(&library, &data.program_icons, &data.images),
            item_tags: item_tags(&library),
            macro_tags: macro_tags(&library),
            geometries: build_coord_geometries(&library, &data.images, data.primary),
            program_icons: data.program_icons.clone(),
        });
    }

    /// Open a folder outside Sqyre. Success clears any earlier failure
    /// at `scope`; failure is a problem there.
    pub(crate) fn reveal(&self, folder: &std::path::Path, scope: Path) {
        let revealed = self.platform.adapters.revealer.reveal(folder);
        self.report.forget(&scope);
        if let Err(error) = revealed {
            self.report
                .passing(scope, format!("Could not open folder: {error}"));
        }
    }

    /// Play `cue` as the Sound settings say, without waiting for it.
    pub(crate) fn play(&self, cue: Cue) {
        let sound = &self.settings.value.sound;
        let (on, file) = match cue {
            Cue::Finish => (sound.play_finish_sound, &sound.finish_sound_file),
            Cue::Add => (sound.play_add_sound, &sound.add_sound_file),
            Cue::Delete => (sound.play_delete_sound, &sound.delete_sound_file),
        };
        let volume = SOUND_VOLUME.clamp(sound.sound_volume) as f32;
        if !on || volume <= 0.0 {
            return;
        }
        let cues = Arc::clone(&self.platform.adapters.cues);
        let file = file.clone();
        self.platform
            .jobs
            .detach(move || cues.play(cue, volume, &file));
    }

    pub(crate) fn undo(&mut self) {
        let did = |writer: &Writer| writer.undo_state().undo;
        self.step_history("Undid", did, |writer, live| writer.undo(live));
    }

    pub(crate) fn redo(&mut self) {
        let did = |writer: &Writer| writer.undo_state().redo;
        self.step_history("Redid", did, |writer, live| writer.redo(live));
    }

    /// What was just undone or redone, for as long as the status line says
    /// it, waking the window for when it stops.
    pub(crate) fn step_note(&self, now: Instant) -> Option<String> {
        let (note, since) = self.step_note.as_ref()?;
        let left = STEP_NOTE_FOR.checked_sub(now.duration_since(*since))?;
        self.platform.jobs.wake_after(left);
        (!left.is_zero()).then(|| note.clone())
    }

    /// Take the step that `did` describes and note that it was `done`.
    fn step_history(
        &mut self,
        done: &str,
        did: impl FnOnce(&Writer) -> Option<Arc<str>>,
        step: impl FnOnce(&mut Writer, LiveHolders<'_>) -> Result<(), SaveError>,
    ) {
        let Some(writer) = self.library.handle.writer() else {
            self.report.error(
                Path::root(),
                "the library did not load, so nothing can be undone",
            );
            return;
        };
        let live = LiveHolders {
            hotkey_tag_filters: &mut self.library.live_filters,
        };
        let did = did(writer);
        let result = step(writer, live).map_err(|error| error.to_string());
        let landed = self.landed(result, &Path::root());
        self.step_note = did
            .filter(|_| landed)
            .map(|did| (format!("{done}: {did}"), Instant::now()));
    }

    fn landed(&mut self, result: Result<(), String>, scope: &Path) -> bool {
        match result {
            Ok(()) => {
                self.library.generation += 1;
                true
            }
            Err(error) => {
                self.report.error(scope.clone(), error);
                false
            }
        }
    }
}

/// What the app reaches the machine, its runs and its background work
/// through, all built once at startup.
pub(crate) struct Platform {
    pub(crate) adapters: AdapterSet,
    pub(crate) shared: SharedSinks,
    pub(crate) bridges: Bridges,
    /// Where a run's Prompt waits for its answer.
    pub(crate) prompts: PromptService,
    pub(crate) jobs: Jobs,
}

/// Where the problems of macro `id` are, or of one that is not there.
pub(crate) fn macro_scope(id: Option<EntityId<kind::Macro>>) -> Path {
    id.map(Path::macro_).unwrap_or_else(Path::root)
}

/// The problems shown to the user, and which of them the app keeps in
/// step with a value rather than reporting once.
pub(crate) struct Report {
    pub(crate) problems: Arc<Mutex<Problems>>,
    /// Settings problems currently reported, by their walk path.
    settings: Vec<(Path, String)>,
    /// Unknown-variable warnings currently reported, by walk path.
    variables: Vec<(Path, String)>,
    /// The number of the error each macro's last run ended with, by the
    /// macro's path.
    runs: HashMap<Path, u64>,
}

impl Report {
    pub(crate) fn new(problems: Arc<Mutex<Problems>>) -> Self {
        Self {
            problems,
            settings: Vec::new(),
            variables: Vec::new(),
            runs: HashMap::new(),
        }
    }

    /// Show exactly `desired` as the settings' errors.
    pub(crate) fn sync_settings(&mut self, desired: Vec<(Path, String)>) {
        Self::sync(&self.problems, &mut self.settings, desired, Problem::error);
    }

    /// Show exactly `desired` as the unknown-variable warnings.
    pub(crate) fn sync_variables(&mut self, desired: Vec<(Path, String)>) {
        Self::sync(
            &self.problems,
            &mut self.variables,
            desired,
            Problem::warning,
        );
    }

    /// Drop the `reported` problems that are no longer `desired` and report
    /// the new ones; one that stays is not reported again.
    fn sync(
        problems: &Mutex<Problems>,
        reported: &mut Vec<(Path, String)>,
        desired: Vec<(Path, String)>,
        problem: fn(Path, String) -> Problem,
    ) {
        let mut problems = problems.lock();
        for gone in reported.iter().filter(|old| !desired.contains(old)) {
            problems.retain_not_at(&gone.0);
        }
        for new in desired.iter().filter(|new| !reported.contains(new)) {
            let (path, message) = new.clone();
            problems.retain_not_at(&path);
            problems.report(problem(path, message));
        }
        *reported = desired;
    }

    /// Show `problem`. Returns the number it is reported as.
    pub(crate) fn report(&self, problem: Problem) -> u64 {
        self.problems.lock().report(problem)
    }

    pub(crate) fn error(&self, scope: Path, message: impl Into<String>) {
        self.problems.lock().error(scope, message);
    }

    /// Report `problem` at `scope`, and write it to the log.
    pub(crate) fn failed(&self, scope: Path, problem: String) {
        sqyre_ports::diag::note(sqyre_domain::LogType::Application.failed(), &problem);
        self.error(scope, problem);
    }

    /// Warn of a request that was refused, or that failed and can just be
    /// made again: it goes by itself.
    pub(crate) fn passing(&self, scope: Path, message: impl Into<String>) {
        let now = Instant::now();
        self.problems.lock().passing(scope, message, now);
    }

    /// Show `problem`, which the run of the macro at `macro_` failed on,
    /// until that macro runs again.
    pub(crate) fn run_failed(&mut self, macro_: Path, problem: Problem) {
        let since = self.report(problem);
        self.runs.insert(macro_, since);
    }

    /// The macro at `macro_` runs again: what its last run failed on is over.
    pub(crate) fn run_started(&mut self, macro_: &Path) {
        if let Some(since) = self.runs.remove(macro_) {
            self.problems.lock().drop_reported(since);
        }
    }

    /// Drop the problems that are fixed at `place`, which was done.
    pub(crate) fn fixed_at(&self, place: &Path) {
        self.problems.lock().drop_fixed_at(place);
    }

    /// Drop the problems at `scope`.
    pub(crate) fn forget(&self, scope: &Path) {
        self.problems.lock().retain_not_at(scope);
    }
}

/// The user's preferences, loaded at startup and saved when they settle
/// (after each intent batch, when changed).
pub(crate) struct SettingsStore {
    pub(crate) value: Settings,
    /// The settings as last handed to `file`. A failed write is not tried
    /// again until the settings change again.
    settled: Settings,
    /// The action defaults and overlay settings that the forms' new values
    /// were last made of.
    pub(crate) offered: Option<(BTreeMap<String, String>, sqyre_persist::OverlaySettings)>,
    /// Whether saving is blocked (the file did not load).
    blocked: bool,
    file: SettingsFile,
}

impl SettingsStore {
    /// `value` as loaded from `data_dir`, or the defaults standing in for a
    /// file that did not load, which is then never written over.
    pub(crate) fn new(value: Settings, data_dir: &DataDir, blocked: bool) -> Self {
        Self {
            settled: value.clone(),
            value,
            offered: None,
            blocked,
            file: SettingsFile::new(data_dir.clone()),
        }
    }

    /// Have the settings written in the background when they differ from
    /// the last time. Whether they did.
    pub(crate) fn save(&mut self, jobs: &Jobs) -> bool {
        if self.blocked || self.value == self.settled {
            return false;
        }
        self.settled = self.value.clone();
        self.file.write_soon(self.value.clone(), jobs);
        true
    }

    /// The file they are written to, for what reads the data folder.
    pub(crate) fn file(&self) -> SettingsFile {
        self.file.clone()
    }

    /// Report the write that failed since the last time, if one did.
    pub(crate) fn report_failure(&self, report: &Report) {
        if let Some(problem) = self.file.0.failed.lock().take() {
            report.error(Path::root(), problem);
        }
    }
}

/// How long a write waits for more changes to go with it.
const SETTINGS_PAUSE: Duration = Duration::from_millis(250);

/// `settings.yaml`, written off the UI thread: the disk can take most of a
/// second, and no frame waits for it. Every clone is the same file.
#[derive(Clone)]
pub(crate) struct SettingsFile(Arc<SettingsFileState>);

struct SettingsFileState {
    data_dir: DataDir,
    /// The newest settings still to be written.
    waiting: Mutex<Option<Settings>>,
    /// Held while writing, so that writes land in order.
    writing: Mutex<()>,
    /// Why the last write failed, until it is reported.
    failed: Mutex<Option<String>>,
}

impl SettingsFile {
    fn new(data_dir: DataDir) -> Self {
        Self(Arc::new(SettingsFileState {
            data_dir,
            waiting: Mutex::new(None),
            writing: Mutex::new(()),
            failed: Mutex::new(None),
        }))
    }

    /// Write `settings` after a pause, or what replaced them by then.
    fn write_soon(&self, settings: Settings, jobs: &Jobs) {
        if self.0.waiting.lock().replace(settings).is_some() {
            return;
        }
        // Weak: settings that were read again have another file, and only
        // that one is written.
        let file = Arc::downgrade(&self.0);
        let wake = jobs.clone();
        jobs.detach(move || {
            std::thread::sleep(SETTINGS_PAUSE);
            let Some(file) = file.upgrade().map(Self) else {
                return;
            };
            file.write_now();
            if file.0.failed.lock().is_some() {
                wake.wake();
            }
        });
    }

    /// Write what waits, on this thread. After it the file holds the
    /// settings last saved, unless they could not be written.
    pub(crate) fn write_now(&self) {
        let _writing = self.0.writing.lock();
        let Some(settings) = self.0.waiting.lock().take() else {
            return;
        };
        let started = Instant::now();
        let written = settings.save(&self.0.data_dir);
        let took = format!("{:.1}", started.elapsed().as_secs_f64() * 1000.0);
        let saved = if written.is_ok() { "yes" } else { "no" };
        sqyre_ports::diag::event_log(
            LogType::Application.failed_if(written.is_err()),
            "SQYRE_SETTINGS",
            &[("saved", saved), ("ms", &took)],
        );
        if let Err(error) = written {
            let problem = format!("Failed to save settings: {error}");
            sqyre_ports::diag::note(LogType::Application.failed(), &problem);
            *self.0.failed.lock() = Some(problem);
        }
    }
}

#[cfg(test)]
mod tests;
