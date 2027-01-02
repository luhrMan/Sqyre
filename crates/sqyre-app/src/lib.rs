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
mod capture;
mod catalog;
mod changelog;
mod confirms;
mod control;
mod core;
mod data;
mod draft_slot;
mod env;
mod feedback;
mod field_path;
mod files;
mod forms;
mod gate;
mod hooks;
mod hotkey_tags;
mod launch;
mod logs;
mod macros;
mod making;
mod monitor_looks;
mod name_edit;
mod overlay;
mod palette;
mod parts;
mod placement;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod preview_outline;
mod recorder;
mod request;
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
mod title;
mod tray;
mod unsaved;
mod updates;
mod view;

/// The release this copy was built as (`build.rs`).
pub const VERSION: &str = env!("SQYRE_VERSION");

pub use android::{ActiveRun, AndroidKit, ShellEvents};
pub use updates::AfterQuit;

use sqyre_domain::{kind, EntityId, LogType};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Instant, SystemTime};

use parking_lot::Mutex;
use sqyre_bridges::Bridges;
use sqyre_persist::{DataDir, LibraryHandle, PersistError, Settings};
use sqyre_ports::{InputError, Tray, TrayCommand};
use sqyre_ui::{
    App, Command, Frame, FrameCx, Intent, Jobs, Path, Problems, Segment, Severity, Submenu,
    TreeNode,
};

use crate::core::{Core, LibraryData, Platform, Report, SettingsStore};
use backups::BackupState;
use catalog::{EntityImages, LibraryCatalog, LibraryLookup};
use confirms::{PendingDelete, PendingReplace};
use control::Control;
use data::draft::DataDraft;
use data::entities::data_target_at;
use data::tools::{match_check_path, screen_cap_path};
use data::{DataEdits, DataPage};
use feedback::RunFeedback;
use gate::Gate;
use hooks::Hooks;
use hotkey_tags::HotkeyTags;
use logs::LogsWindow;
use macros::page_view::Around;
use macros::{templates, yaml_problems_of, MacroEdits, MacroPage};
use monitor_looks::MonitorLooks;
use name_edit::NameEdit;
use overlay::{Editing, OverlaySync};
use palette::{Offer, Palette};
use parts::PartsState;
use request::Request;
use run::RunState;
use services::{AdapterSet, PromptService, SharedSinks};
use settings::action_defaults::{new_action, type_named_in};
use settings::basic_path;
use settings::SettingsPage;
use startup::Startup;
use surfaces::Surface;
use title::TitleOf;
use unsaved::Answer;
use updates::UpdateState;
use view::data::{DataSelection, DataTab};
use view::macros::MacroCenterKind;
use view::overlays::{unsaved_path, ShellOverlaysView};
use view::{
    PageKind, PageView, RunButton, ShellRootView, SqyreRoot, StatusView, TitleView, ToolbarView,
};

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

/// The slice app: the library door, the run wiring, and the pages.
pub struct SqyreApp {
    core: Core,
    /// The Android shell's slots (stop, continue, overlay runs,
    /// picks): a value on every platform, installed into the
    /// bridge only on Android, its kit refreshed on commits and
    /// settings changes.
    shell_events: android::ShellEvents,
    overlay: OverlaySync,
    macros: MacroPage,
    /// The open submenu of the left bar.
    submenu: Option<Submenu>,
    /// The name being typed in the window's top row.
    title: NameEdit<TitleOf>,
    /// A delete awaiting its confirm prompt, with the message it shows.
    pending_delete: Option<PendingDelete>,
    /// A rename onto a taken name awaiting its answer.
    pending_replace: Option<PendingReplace>,
    backup: BackupState,
    startup: Startup,
    /// What the recording under way is for, when it is one mouse path.
    path_for: Option<capture::PathFor>,
    monitor_looks: MonitorLooks,
    update: UpdateState,
    parts: PartsState,
    feedback: RunFeedback,
    /// What showed after the last sync of the forms: where their unsaved
    /// edits are.
    shown: Option<unsaved::Place>,
    /// The question about unsaved edits, until it is answered.
    leaving: Option<unsaved::Leaving>,
    run: RunState,
    hooks: Hooks,
    /// The system tray icon, when the platform installed one; its
    /// picks are drained in `frame` (`poll_tray`).
    tray: Option<std::rc::Rc<dyn Tray>>,
    /// The colour the tray icon last took.
    tray_accent: Option<sqyre_theme::Color>,
    /// Whether the main window hides in the tray. The one copy: the
    /// tray's check mark mirrors it through `set_hidden`, and every
    /// hide/show (tray picks today) writes it.
    tray_hidden: bool,
    settings: SettingsPage,
    /// Pop-once watermark for the status line (I17).
    status_seen: u64,
    recomputes: u64,
    /// The library generation the derived caches were built from.
    refreshed: u64,
    /// The page showing now; the only "is it showing" state (no back stack).
    page: PageKind,
    data: DataPage,
    /// The places that what is under the pointer names.
    hovered_places: Vec<sqyre_ui::PlaceRef>,
    hotkey_tags: HotkeyTags,
    palette: Palette,
    logs: LogsWindow,
}

impl SqyreApp {
    /// What to start once the app has ended: set when the user restarts
    /// into an update.
    pub fn after_quit(&self) -> AfterQuit {
        self.update.after_quit()
    }

    /// Load the library at `data_dir`, seed General, and build the
    /// services. A library that did not load still opens (read-only,
    /// its error as a problem); only platform/input failure refuses.
    pub fn load(data_dir: &DataDir) -> Result<Self, StartupError> {
        // The tray's wake closure is the jobs' wake: a menu pick on
        // the backend's thread repaints the frame that polls it.
        let jobs = Jobs::new();
        let wake_jobs = jobs.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || wake_jobs.wake());
        let mut app = Self::build(data_dir, jobs, AdapterSet::new(data_dir, wake)?)?;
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
        let bridges = Bridges::new(android::continue_source());
        let shared = SharedSinks::default();
        let (settings, settings_error) = match Settings::load(data_dir) {
            Ok(settings) => (settings, None),
            Err(error) => (Settings::default(), Some(error)),
        };
        let mut live_filters = hotkey_tags::saved_hotkey_tags(&settings);
        let seeded = seed::seed_library(&mut handle, &*adapters.monitors, &mut live_filters);
        let problems = Arc::new(Mutex::new(Problems::new()));
        let shell_events = android::ShellEvents::new(&bridges, jobs.clone(), Arc::clone(&problems));
        let snapshot = handle.library().clone();
        let catalog = Arc::new(LibraryCatalog::new(snapshot.clone(), data_dir.clone()));
        let lookup = Arc::new(LibraryLookup::new(snapshot));
        let mut cx = FrameCx::new(problems.clone());
        settings::show_right_panel(&mut cx, &settings.ui);
        let macros = MacroPage::new(adapters.monitors.monitors().len(), &settings.ui);
        let data = DataPage::new(&settings.ui);
        let tray = adapters.tray.clone();
        let core = Core {
            library: LibraryData {
                handle,
                generation: 0,
                data_dir: data_dir.clone(),
                primary: adapters.monitors.primary_resolution(),
                live_filters,
                followed_tags: None,
                lookup,
                catalog,
                program_icons: HashMap::new(),
                images: EntityImages::new(),
            },
            platform: Platform {
                adapters,
                shared,
                bridges,
                prompts: PromptService::new(jobs.clone()),
                jobs,
            },
            report: Report::new(problems),
            settings: SettingsStore::new(settings, data_dir, settings_error.is_some()),
            cx,
            step_note: None,
        };
        let overlay = OverlaySync::new(&core, shell_events.clone());
        let mut app = Self {
            core,
            shell_events,
            tray,
            tray_accent: None,
            tray_hidden: false,
            overlay,
            macros,
            submenu: None,
            pending_delete: None,
            pending_replace: None,
            backup: BackupState::default(),
            startup: Startup::default(),
            path_for: None,
            monitor_looks: MonitorLooks::default(),
            update: UpdateState::default(),
            parts: PartsState::default(),
            feedback: RunFeedback::default(),
            shown: None,
            leaving: None,
            run: RunState::default(),
            status_seen: 0,
            recomputes: 0,
            refreshed: 0,
            page: PageKind::Macros,
            data,
            hooks: Hooks::default(),
            settings: SettingsPage::default(),
            hovered_places: Vec::new(),
            hotkey_tags: HotkeyTags::default(),
            palette: Palette::default(),
            logs: LogsWindow::default(),
            title: NameEdit::default(),
        };
        if let Some(error) = app.core.library.handle.load_error() {
            let message = error.to_string();
            app.core.report.error(basic_path("reload"), message);
        }
        app.report_seeding(seeded);
        if let Some(error) = settings_error {
            let message = format!("Settings did not load: {error}");
            app.core.report.error(Path::root(), message);
        }
        if let Some(error) = prune_error {
            sqyre_ports::diag::note(
                LogType::Application.failed(),
                &format!("could not prune old trash: {error}"),
            );
            let message = format!("Could not prune old trash: {error}");
            app.core.report.error(Path::root(), message);
        }
        #[cfg(target_os = "android")]
        app.shell_events.install();
        settings::push_panic_key(&app.core);
        settings::sync_logging(&app.core.settings.value);
        app.feedback.follow_settings(&mut app.core);
        app.macros.restore_last(&app.core);
        app.overlay.follow_settings(&app.core);
        settings::offer_new_values(&mut app.core);
        settings::sync_problems(&mut app.core);
        app.parts.look(&app.core);
        app.refresh_derived();
        Ok(app)
    }

    /// The last of starting, once the app is built. Until the first-start
    /// prompt is answered nothing that makes the desktop ask starts.
    fn start(&mut self) {
        // Sets starting at login again: Sqyre may have moved since.
        self.sync_startup();
        if self.startup.ask_intro(&self.core.settings.value) {
            return;
        }
        self.start_hooks();
        if self.core.settings.value.data.start_minimized && self.can_hide_window() {
            self.set_tray_visible(false);
        }
    }

    /// The first-start prompt was answered.
    fn finish_intro(&mut self) {
        if self.startup.finish_intro(&mut self.core.settings.value) {
            self.start_hooks();
        }
    }

    fn start_hooks(&mut self) {
        // A phone has no global keys to watch.
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        self.hooks.start(&self.core, self.run.fired_sink());
    }

    /// Whether closing the window hides it in the tray.
    fn closes_to_tray(&self) -> bool {
        self.core.settings.value.data.close_to_tray && self.can_hide_window()
    }

    /// Whether there is a tray icon the window can hide behind.
    fn can_hide_window(&self) -> bool {
        self.tray
            .as_ref()
            .is_some_and(|tray| tray.can_hide_window())
    }

    /// Follow the settings that say how Sqyre starts and closes.
    fn sync_startup(&mut self) {
        self.core.cx.set_close_to_tray(self.closes_to_tray());
        self.startup.follow_settings(&mut self.core);
    }

    /// Use `settings` from now on, as if Sqyre had started with them.
    /// What each pushes elsewhere follows at the end of the batch.
    pub(crate) fn adopt_settings(&mut self, settings: core::SettingsStore) {
        self.core.library.live_filters = hotkey_tags::saved_hotkey_tags(&settings.value);
        self.core.settings = settings;
        self.macros.follow_settings(&self.core);
        self.data.follow_settings(&self.core);
        self.overlay.follow_settings(&self.core);
    }

    /// Reload the library from disk (Settings → Data): a fresh handle,
    /// re-seeded, with selection, drafts and caches reset against it.
    /// A file that still does not load keeps the current library.
    fn reload_library(&mut self) {
        let mut handle = LibraryHandle::load(&self.core.library.data_dir);
        if let Some(error) = handle.load_error() {
            let message = error.to_string();
            self.core.report.error(
                basic_path("reload"),
                format!("Library did not load: {message}"),
            );
            return;
        }
        let seeded = seed::seed_library(
            &mut handle,
            &*self.core.platform.adapters.monitors,
            &mut self.core.library.live_filters,
        );
        self.core.library.replace(handle);
        self.core.report.forget(&basic_path("reload"));
        self.macros.reload(&self.core.report);
        self.data.reload(&self.core);
        self.title.close();
        self.close_page_surfaces();
        self.report_seeding(seeded);
    }

    /// Report why a loaded library could not be seeded, if it was not.
    fn report_seeding(&self, seeded: Result<(), seed::SeedError>) {
        if let Err(error) = seeded {
            let message = format!("Could not seed General: {error}");
            self.core.report.error(Path::root(), message);
        }
    }

    /// Keep the tray icon in its colour, including while the window is hidden.
    fn sync_tray_icon(&mut self) {
        let Some(tray) = &self.tray else {
            return;
        };
        let accent = settings::palette(&self.core.settings.value.ui)
            .parts
            .tray_icon;
        if self.tray_accent == Some(accent) {
            return;
        }
        match crate::tray::load_tray_rgba(accent) {
            Ok((rgba, width, height)) => tray.set_icon(rgba, width, height),
            Err(error) => sqyre_ports::diag::note(
                LogType::SystemTray.failed(),
                &format!("system tray unavailable: {error}"),
            ),
        }
        self.tray_accent = Some(accent);
    }

    /// Follow a closed window, and apply the tray menu's picks queued since the last frame
    /// (runs while the window is hidden in the tray, so Focus and
    /// Quit land there too): Focus shows and focuses, the Hide
    /// toggle flips, Quit asks the shell to close — never by
    /// showing the window first.
    fn poll_tray(&mut self) {
        if self.core.cx.take_closed() {
            if self.closes_to_tray() {
                self.set_tray_visible(false);
            } else {
                self.quit();
            }
        }
        let Some(tray) = self.tray.clone() else {
            return;
        };
        for command in tray.poll() {
            match command {
                TrayCommand::Focus => self.set_tray_visible(true),
                TrayCommand::ToggleHidden => self.set_tray_visible(self.tray_hidden),
                TrayCommand::Quit => {
                    sqyre_ports::diag::event_log(
                        LogType::SystemTray,
                        "SQYRE_TRAY",
                        &[("quit", "yes")],
                    );
                    self.quit();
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
            LogType::SystemTray,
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
    /// changed (and once at load), never per frame. Each step reads the
    /// library; what else it needs of the steps before it is said beside it.
    fn refresh_derived(&mut self) {
        self.refreshed = self.core.library.generation;
        self.recomputes += 1;
        self.overlay.refresh();
        // An image saved over an old one keeps its path, so a kept
        // template would still show the old picture.
        self.core.platform.adapters.templates.forget();
        self.macros.follow_selection(&self.core);
        self.core.library.read_icons();
        self.hotkey_tags.refresh(&mut self.core);
        // The icons are on its group headers and tree rows, the armed tags
        // on its switches, and its tree is the followed selection's.
        self.macros.refresh(&self.core);
        // A group goes with the last macro in it.
        if matches!(&self.submenu, Some(open) if !self.macros.has_submenu(open)) {
            self.close_submenu();
        }
        self.data.refresh(&self.core);
        // The icons are in the reference pickers.
        self.core.offer_library();
        settings::show_right_panel(&mut self.core.cx, &self.core.settings.value.ui);
        // The followed selection's variables, and the item icons.
        self.sync_fields();
        // The armed tags pick the hotkeys.
        hotkey_tags::bind_hotkeys(&mut self.core);
        // The icons are on its rows, and the followed selection decides what
        // it offers.
        self.rebuild_palette();
        self.logs.refresh(self.core.library.handle.library());
        // The tree's action may have an open form, which was rebased.
        self.macros.check_fields(&mut self.core);
        // Every report of the steps above, on the rows they made.
        self.refresh_problem_flags();
        // The Data Editor's followed selection and the new catalog. It may
        // read the selected program's icon again, into what was offered.
        self.data.derive(&mut self.core);
        // The new lookup and catalog, and the settings with the chosen tags
        // written back: a commit replaces the kit wholesale, a frame never
        // touches it.
        self.refresh_shell();
    }

    /// Give the Android shell the kit, lookup and settings as they are now.
    fn refresh_shell(&mut self) {
        let kit = self.build_kit();
        let lookup = Arc::clone(&self.core.library.lookup);
        let settings = self.core.settings.value.clone();
        self.shell_events.refresh(kit, lookup, settings);
    }

    /// Recompute the tree and list problem flags when the problems
    /// generation moved (I17). Gated on it, so a frame without a change
    /// computes nothing.
    fn refresh_problem_flags(&mut self) {
        self.macros.mark_problems(&self.core);
        self.data.mark_problems(&self.core);
    }

    /// Bring what a frame shows up to date, once `poll` has taken in what
    /// finished and refreshed.
    fn sync_frame(&mut self) {
        // The view says it again while the pointer stays.
        self.hovered_places.clear();
        self.sync_forms();
        let naming = self.macros.renamed().is_some();
        self.core.cx.set_submenu(self.submenu.clone(), naming);
        // The drafts that the forms opened or dropped.
        self.core.cx.set_ask_before_close(self.any_unsaved());
        // After the forms, which can report problems.
        self.refresh_problem_flags();
        self.data.follow_moved_selection(&mut self.core);
        // The followed selection is what the tools look for.
        let (gate, showing) = (self.gate(), self.showing(PageKind::Data));
        self.data.run_tools(&self.core, &gate, showing);
        self.show_looks();
        let making = self.making();
        self.core.cx.set_making(making);
    }

    /// Give the canvases the looks at the monitors that are of what shows.
    fn show_looks(&mut self) {
        let shown = monitor_looks::Shown {
            page: self.page,
            tab: self.data.tab(),
            data: self.data.entity(),
            action: self.macros.selected_action(),
            review: self.macros.asks_about_recording(),
        };
        self.monitor_looks.show(&mut self.core, shown);
    }

    /// The overlay's part of a frame: the buttons and the marks on the
    /// desktop follow what shows here, then what was done to the buttons
    /// is carried out.
    fn sync_overlay(&mut self) {
        let selected = if let Some(DataSelection::OverlayButton(id)) = self.data.entity() {
            Some(id)
        } else {
            None
        };
        let draft = if let Some(DataDraft::OverlayButton(open)) = self.data.edited() {
            Some(&open.draft.value)
        } else {
            None
        };
        let editing = Editing {
            tab_shows: self.page == PageKind::Data && self.data.tab() == DataTab::OverlayButtons,
            selected,
            draft,
        };
        // Before the sync, which would put it back where it was saved.
        if let Some(place) = self.shell_events.take_stop_place() {
            overlay::save_stop_place(&mut self.core, place);
            self.overlay.follow_settings(&self.core);
        }
        self.overlay.sync(&self.core, &editing);
        #[cfg(any(target_os = "linux", target_os = "windows"))]
        {
            let (picking, picked) = self.cell_pick_marks().unzip();
            let marks = overlay::Marks {
                places: picking.map_or_else(|| self.previewed_places(), |area| vec![area]),
                picked: picked.unwrap_or_default(),
                find: self.logs.outlined_find(&self.core.platform),
            };
            self.overlay.mark(&self.core, marks);
            let window = self.overlay.window_in_front(&self.core);
            self.follow_focused_window(window);
        }
        let asked = self.overlay.poll_clicks();
        self.carry_out(asked);
        for moved in self.overlay.poll_moves() {
            overlay::save_move(&mut self.core, &moved);
            self.refresh_if_changed();
        }
        for pick in self.overlay.poll_menu_picks() {
            let asked = overlay::menu_picked(&mut self.core, pick);
            self.carry_out(asked);
            self.refresh_if_changed();
        }
    }

    /// Follow the program window in front with the hotkey tags.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    fn follow_focused_window(&mut self, window: Option<sqyre_ports::WindowInfo>) {
        if self.hotkey_tags.follow(&mut self.core, window) {
            self.arm_other_tags();
        }
    }

    /// Arm the hotkeys that other tags pick now, and show the tags' switches
    /// in the macro list.
    fn arm_other_tags(&mut self) {
        self.macros.rebuild_list(&self.core.library);
        hotkey_tags::bind_hotkeys(&mut self.core);
    }

    /// Open the surface at `path`.
    fn open_path(&mut self, path: &Path) {
        match Surface::at(path) {
            Some(Surface::Palette) => {
                self.opening(Surface::Palette, None);
                self.palette.open();
            }
            Some(Surface::Menu) => self.opening(Surface::Menu, None),
            Some(Surface::TreePopup) => self.open_tree_popup(path),
            Some(Surface::WindowPicker) => self.open_window_picker(path),
            Some(Surface::Logs) => self.open_logs(path),
            // These open when something happens, not at a path.
            Some(
                Surface::Submenu
                | Surface::Chooser
                | Surface::KeyRecorder
                | Surface::Recording
                | Surface::Recorded
                | Surface::DeletePrompt
                | Surface::ReplacePrompt
                | Surface::StaleYaml
                | Surface::RestorePrompt
                | Surface::RunPrompt,
            )
            | None => {}
        }
    }

    /// Close what is at `path`, which for a question is its Cancel.
    fn close_path(&mut self, path: &Path) {
        match Surface::at(path) {
            Some(
                surface @ (Surface::Palette
                | Surface::Chooser
                | Surface::Recorded
                | Surface::ReplacePrompt
                | Surface::StaleYaml
                | Surface::RestorePrompt
                | Surface::RunPrompt
                | Surface::Logs),
            ) => self.close_surface(surface),
            Some(Surface::WindowPicker) => {
                if self.data.picks_window_for() == path.program_id() {
                    self.close_surface(Surface::WindowPicker);
                }
            }
            // egui closes the first four itself. The others have controls of
            // their own.
            Some(
                Surface::Menu
                | Surface::TreePopup
                | Surface::Submenu
                | Surface::KeyRecorder
                | Surface::Recording
                | Surface::DeletePrompt,
            ) => {}
            None if *path == unsaved_path() => self.answer_unsaved(Answer::Cancel),
            None if self.asks_to_delete(path) => self.close_surface(Surface::DeletePrompt),
            None => {}
        }
    }

    /// Carry out what the prompt at `path` asked about.
    fn confirm_path(&mut self, path: &Path) {
        match Surface::at(path) {
            Some(Surface::RunPrompt) => self.run.confirm_prompt(&self.core.platform.prompts),
            Some(Surface::Recorded) => self.add_recorded(),
            // The rest of these are not confirmed, but answered with buttons
            // of their own.
            Some(
                Surface::TreePopup
                | Surface::Submenu
                | Surface::Logs
                | Surface::Palette
                | Surface::WindowPicker
                | Surface::Menu
                | Surface::Chooser
                | Surface::KeyRecorder
                | Surface::Recording
                | Surface::DeletePrompt
                | Surface::ReplacePrompt
                | Surface::StaleYaml
                | Surface::RestorePrompt,
            ) => {}
            None => self.confirm_delete(path),
        }
    }

    /// Do what an area asked for, step by step.
    fn carry_out(&mut self, requests: Vec<Request>) {
        for request in requests {
            match request {
                Request::ShowPage(page) => self.show_page(page),
                Request::Select(path) => {
                    self.settings.unhide(&path);
                    self.select(&path);
                }
                Request::Open(path) => self.open_path(&path),
                // Leaving the page may have been refused.
                Request::MacroSubmenu(of) => {
                    if self.page == PageKind::Macros {
                        self.open_submenu(of);
                    }
                }
                Request::Run(path, command) => self.run_command(&path, command),
                Request::Launch(name, origin) => self.launch(&name, origin),
                Request::Quit => self.quit(),
                Request::ToggleWindow => self.set_tray_visible(self.tray_hidden),
                Request::PickShotArea => self.pick_shot_area(),
                Request::NewEntity(tab) => {
                    self.select(&tab.path());
                    self.run_command(&Path::named("center"), Command::New);
                }
            }
        }
    }

    fn gate(&self) -> Gate {
        Gate::new(&self.core.library.handle, self.run.is_running())
    }

    /// Offer in the palette what can be done now.
    fn rebuild_palette(&mut self) {
        let offer = Offer {
            running: self.run.is_running(),
            macro_selected: self.macros.selected().is_some(),
        };
        self.palette.rebuild(&self.core.library, &offer);
    }

    /// Where a shortcut acts on the page on show.
    fn shortcut_path(&self) -> Option<Path> {
        match self.page {
            PageKind::Macros => self.macros.shortcut_path(),
            PageKind::Data => Some(self.data.scope()),
            PageKind::Settings => None,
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
        let Some(last) = path.segments().last() else {
            return;
        };
        match (*last, self.page) {
            (Segment::Named(name), _) => self.show_named(name, path),
            (Segment::Macro(id), _) => self.macros.select_macro(&self.core, id),
            (Segment::Action(_) | Segment::Else, _) => {
                self.select_rows(TreeNode::at(path).into_iter().collect());
            }
            (Segment::Variable(id), _) => {
                self.macros.select_variable(id);
                settings::open_right_panel(&mut self.core);
            }
            // What does not load has no identity, only its row in the list.
            (Segment::Index(row), PageKind::Data) => self.data.select_broken(row),
            (Segment::Index(row), PageKind::Macros | PageKind::Settings) => {
                self.macros.select_broken(&self.core, row);
            }
            (
                Segment::Program(_)
                | Segment::Item(_)
                | Segment::Point(_)
                | Segment::SearchArea(_)
                | Segment::MousePath(_)
                | Segment::Mask(_)
                | Segment::Atlas(_)
                | Segment::OverlayButton(_)
                | Segment::Variant(_),
                page,
            ) => {
                if page != PageKind::Data {
                    return;
                }
                self.select_data(path);
            }
            (Segment::Field(_), _) => {}
        }
    }

    /// Select a Data Editor path and open the panel its form needs.
    /// A program's own row fills the middle only.
    pub(crate) fn select_data(&mut self, path: &Path) {
        self.data.select(&self.core, path);
        if !matches!(path.segments().last(), Some(Segment::Program(_))) {
            settings::open_right_panel(&mut self.core);
        }
    }

    /// Show the page, Data Editor tab, middle view of the Macros page or
    /// part of Settings that `path` ends with the `name` of.
    fn show_named(&mut self, name: &str, path: &Path) {
        if let Some(page) = PageKind::from_path_name(name) {
            self.show_page(page);
        } else if let Some(tab) = DataTab::from_path_name(name) {
            self.data.show_tab(&self.core, tab);
        } else if let Some(center) = MacroCenterKind::from_path_name(name) {
            self.macros.show_center(center);
        } else {
            let selected = self.settings.select(&self.core.platform, path);
            if selected && self.settings.fills_right_panel() {
                settings::open_right_panel(&mut self.core);
            }
        }
    }

    /// Select rows of the tree, with their form on show. None unselects
    /// every action and leaves the panel as it is.
    fn select_rows(&mut self, rows: Vec<TreeNode>) {
        let any = !rows.is_empty();
        self.macros.select_rows(rows);
        if any {
            settings::open_right_panel(&mut self.core);
        }
    }

    /// Unselect the inner thing `path` names: a variable, an entity, an
    /// icon variant, or an action type. The macro, program or section stays.
    fn deselect(&mut self, path: &Path) {
        let Some(last) = path.segments().last() else {
            return;
        };
        match *last {
            Segment::Named(name)
                if MacroCenterKind::from_path_name(name) == Some(MacroCenterKind::Variables) =>
            {
                self.macros.deselect_variable();
            }
            Segment::Named(name)
                if view::settings::SettingsSection::from_path_name(name)
                    == Some(view::settings::SettingsSection::ActionDefaults) =>
            {
                self.settings.deselect_default();
            }
            Segment::Program(_) => self.data.deselect_entity(),
            Segment::Item(_) => self.data.deselect_variant(),
            _ => {}
        }
    }

    fn edited(&mut self, path: &Path) {
        let gate = self.gate();
        match (Control::at(path), self.page) {
            (Control::Tool(field), _) => {
                let asked = self.data.tool_edited(&mut self.core, &gate, field);
                self.carry_out(asked);
            }
            (Control::Palette, _) => {
                let asked = self.palette.edited(path);
                self.carry_out(asked);
            }
            (Control::Chooser, _) => {
                let asked = self.run.edited(path);
                self.carry_out(asked);
            }
            (Control::Logs, _) => self.logs.edited(&self.core.platform, path),
            (Control::Unsaved(answer), _) => self.answer_unsaved(answer),
            (Control::OverwriteYaml, _) => {
                self.close_surface(Surface::StaleYaml);
                self.save_yaml(true);
            }
            (Control::ReloadYaml, _) => {
                self.close_surface(Surface::StaleYaml);
                self.macros.drop_edits(&self.core.report, MacroEdits::Yaml);
            }
            (Control::Replace(answer), _) => self.confirm_replace(answer),
            (Control::FinishIntro, _) => self.finish_intro(),
            (Control::Update(press), _) => {
                let asked = self.update.pressed(&self.core, &gate, press);
                self.carry_out(asked);
            }
            (Control::Part(press), _) => self.parts.pressed(&self.core, &gate, press),
            (Control::Zoom(press), _) => {
                settings::zoom(&mut self.core.settings.value.ui, press);
            }
            (Control::RightPanel, _) => settings::toggle_right_panel(&mut self.core),
            (Control::Row(change), _) => {
                let showing = self.showing(PageKind::Macros);
                self.macros
                    .change_row(&mut self.core, path, change, showing);
            }
            (Control::PasteHere, _) => self.macros.paste_at(TreeNode::at(path)),
            (Control::SaveKeys, _) => self.save_key_record(),
            (Control::CancelKeys, _) => self.macros.cancel_key_record(&self.core),
            (Control::RecordKeys, _) => self.open_key_record(path),
            (Control::PickOnScreen, _) => {
                self.pick_on_screen(path);
            }
            (Control::OnPage, PageKind::Macros) => {
                self.macros.edited(&mut self.core, path);
            }
            (Control::OnPage, PageKind::Data) => {
                self.data.control_edited(&mut self.core, &gate, path);
            }
            (Control::OnPage, PageKind::Settings) => self.settings.edited(&mut self.core, path),
            (Control::StartRecording, PageKind::Macros) => self.start_recording(),
            (Control::RecordPath, _) => self.record_path(path),
            (Control::StopRecording, _) => {
                self.core.platform.bridges.recording.on_escape();
            }
            (Control::ImportAi, PageKind::Macros) => self.macros.import_ai(&mut self.core),
            (Control::HotkeyTags, PageKind::Macros) => self.arm_other_tags(),
            (Control::PromptAnswer, _) => self.run.answered(&self.core.library, path),
            (Control::TagRename, PageKind::Macros) => {
                if gate.may_change() {
                    self.rename_tag(path);
                }
            }
            (Control::NameEntered, PageKind::Macros) if path.has_field("tag") => {
                if gate.may_change() {
                    self.save_macro_edits(MacroEdits::Name);
                }
            }
            (Control::NameEntered, page) => {
                if self.command_enabled(path, Command::Rename) {
                    self.save_entered_name(page, path);
                }
            }
            (Control::TitleRename, _) => {
                if self.command_enabled(path, Command::Rename) {
                    self.rename_in_title(path);
                }
            }
            (Control::TitleEntered, _) => {
                if self.command_enabled(path, Command::Rename) {
                    self.save_title();
                }
            }
            (Control::ButtonMacro, PageKind::Data) => self.rename_button(),
            (Control::Backup(press), PageKind::Settings) => {
                self.backup.pressed(&mut self.core, &gate, press);
            }
            (Control::ReloadLibrary, PageKind::Settings) => self.reload_library(),
            (Control::Restore(mode), PageKind::Settings) => self.restore_backup(mode),
            // The page of these is no longer the one on show.
            (
                Control::StartRecording
                | Control::ImportAi
                | Control::HotkeyTags
                | Control::TagRename,
                PageKind::Data | PageKind::Settings,
            )
            | (Control::ButtonMacro, PageKind::Macros | PageKind::Settings)
            | (
                Control::Backup(_) | Control::ReloadLibrary | Control::Restore(_),
                PageKind::Macros | PageKind::Data,
            ) => {}
        }
    }

    fn command_enabled(&self, path: &Path, command: Command) -> bool {
        let gate = self.gate();
        let library = self.core.library.handle.library();
        let of_data = data_target_at(path).is_some();
        match command {
            Command::New => gate.may_change(),
            Command::Save if self.yaml_shown() => {
                self.macros.is_unsaved(MacroEdits::Yaml) && gate.may_change()
            }
            Command::Save if of_data => self.data.may(path, command, library, &gate),
            Command::Duplicate | Command::Rename | Command::Delete
                if of_data || path.has_field("broken-program") =>
            {
                self.data.may(path, command, library, &gate)
            }
            Command::Save
            | Command::Duplicate
            | Command::Rename
            | Command::ToggleFavorite
            | Command::ToggleHotkey
            | Command::Delete
            | Command::Move
            | Command::Copy
            | Command::Cut
            | Command::RunMacro => self.macros.may(path, command, library, &gate),
            Command::Undo => gate.may_change() && gate.undo.undo.is_some(),
            Command::Redo => gate.may_change() && gate.undo.redo.is_some(),
            Command::StopRun => gate.running,
            Command::DismissWarnings => {
                let problems = self.core.report.problems.lock();
                let mut problems = problems.iter();
                problems.any(|problem| problem.severity == Severity::Warning)
            }
        }
    }

    /// Carry out one intent; `apply` syncs what follows from it.
    fn take(&mut self, intent: Intent) {
        match intent {
            Intent::Select(path) => self.select(&path),
            Intent::Open(path) => self.open_path(&path),
            Intent::Close(path) => self.close_path(&path),
            Intent::Confirm(path) => self.confirm_path(&path),
            Intent::Run(path, command) => self.run_command(&path, command),
            Intent::Edited(path) => self.edited(&path),
            Intent::Preview(place) => self.hovered_places.push(place),
            Intent::Look(monitor) => {
                let gate = self.gate();
                self.monitor_looks.look_at(&self.core, &gate, monitor);
            }
            Intent::Submenu(Some(of)) => self.open_submenu(of),
            Intent::Submenu(None) => self.leave_submenu(),
            Intent::Make(new) => self.make(new),
            Intent::SelectRows(rows) => self.select_rows(rows),
            Intent::Deselect(path) => self.deselect(&path),
            Intent::Paste(text) => {
                let gate = self.gate();
                self.macros.paste(&mut self.core, &gate, &text);
            }
            Intent::MoveActions(moved) => self.macros.move_actions(&mut self.core, &moved),
            Intent::GoTo(path) => self.go_to_problem(&path),
        }
    }

    /// Show the row of macro `id` in the whole list.
    fn list_macro(&mut self, id: EntityId<kind::Macro>) {
        self.open_submenu(Submenu::List);
        self.macros.reveal(&self.core.library, id);
    }

    /// Go to the problem at `path`: open what hides it, select what holds
    /// it, and ask the next frames to put the keyboard in its field.
    fn go_to_problem(&mut self, path: &Path) {
        // A tool's problems are on its tab.
        let tool = [
            (screen_cap_path(), DataTab::ScreenCap),
            (match_check_path(), DataTab::MatchCheck),
        ]
        .into_iter()
        .find(|(of_tool, _)| path.is_within(of_tool));
        if let Some((_, tab)) = tool {
            return self.go_to_problem(&tab.path());
        }
        if path.is_root() {
            return;
        }
        // Only what is wrong with a macro itself is marked in the list alone.
        // Selecting a form's thing opens the right panel.
        let holder = path.without_fields();
        if path.program_id().is_some() {
            self.show_page(PageKind::Data);
            self.data.reveal(&self.core, &holder);
            self.select(&holder);
            self.data.reveal(&self.core, &holder);
        } else if let Some(id) = path.variable_id() {
            self.show_page(PageKind::Macros);
            self.macros.reveal_variable(&mut self.core, id);
            self.select(&holder);
        } else if let Some(id) = path.action_id() {
            self.show_page(PageKind::Macros);
            // A macro's own root has no row, only the macro has.
            if self.macros.reveal_action(&mut self.core, id) {
                self.select(&holder);
            } else if let Some(of) = self.macros.selected() {
                self.list_macro(of);
            }
        } else if let Some(id) = path.macro_id() {
            self.show_page(PageKind::Macros);
            if !path.is_within(&yaml_problems_of(id)) {
                self.list_macro(id);
            }
            self.macros.select_macro(&self.core, id);
            self.select(&holder);
        } else if settings::section_holding(path).is_some() {
            self.show_page(PageKind::Settings);
            self.settings.reveal_problem(&mut self.core, path);
        } else {
            if let Some(page) = PageKind::of_place(path) {
                self.show_page(page);
            }
            self.select(path);
            // A row of the list: a macro that does not load, whose YAML
            // opened and marks the line that causes it.
            if matches!(path.segments(), [Segment::Index(_)]) && self.yaml_shown() {
                let yaml = MacroCenterKind::YamlBuilder.path();
                return self.core.cx.cue_problem(yaml);
            }
        }
        self.core.cx.cue_problem(path.clone());
    }

    fn run_command(&mut self, path: &Path, command: Command) {
        // Dispatch re-checks enablement: a command offered while disabled
        // (a shortcut, a palette entry, a stale menu) does nothing.
        if !self.command_enabled(path, command) {
            return;
        }
        let target = data_target_at(path);
        match command {
            Command::RunMacro => self.launch_selected(),
            Command::StopRun => {
                self.run.stop(&self.core.platform.bridges.stop);
            }
            Command::Save if self.yaml_shown() => self.save_yaml(false),
            Command::Save if target.is_some() => self.save_data_edits(DataEdits::Form),
            Command::Save => self.save_macro_edits(MacroEdits::at(path)),
            Command::Undo => self.undo(path),
            Command::Redo => self.redo(path),
            Command::Rename => {
                if let Some(target) = target {
                    self.rename_data(target);
                } else if let Some(id) = self.macros.macro_at(path) {
                    self.rename_macro(id);
                }
            }
            Command::Duplicate => {
                if let Some(target) = target {
                    self.data.duplicate(&mut self.core, target);
                } else {
                    self.macros.duplicate(&mut self.core, path);
                }
            }
            Command::ToggleFavorite => self
                .macros
                .switch_meta(&mut self.core, path, |meta| meta.favorite ^= true),
            Command::ToggleHotkey => self
                .macros
                .switch_meta(&mut self.core, path, |meta| meta.hotkey_off ^= true),
            Command::Delete => self.request_delete(path),
            Command::Copy => {
                self.macros.copy(&self.core, path);
            }
            Command::Cut => self.cut_actions(path),
            Command::New if self.page == PageKind::Data => {
                self.close_submenu();
                self.data.new_at(&mut self.core, path);
            }
            Command::New if templates::is_pick(path) => {
                self.close_submenu();
                if let Some(id) = self.macros.add_template(&mut self.core, path) {
                    self.refresh_if_changed();
                    self.macros.reveal(&self.core.library, id);
                }
            }
            Command::New => {
                // A pick in Add action names its type in the path.
                if let Some(picked) = type_named_in(path.segments()) {
                    let action = new_action(&self.core, picked);
                    self.macros.insert_action(&mut self.core, path, action);
                } else if let Some(id) = self.macros.new_macro(&mut self.core) {
                    self.refresh_if_changed();
                    self.macros.reveal(&self.core.library, id);
                    self.rename_macro(id);
                }
            }
            Command::DismissWarnings => self.core.report.problems.lock().dismiss_warnings(),
            Command::Move => self.macros.nudge(&mut self.core, path),
        }
    }
}

impl App for SqyreApp {
    type Root<'a> = ShellRootView<'a>;

    fn poll(&mut self) {
        self.core.settings.report_failure(&self.core.report);
        let passing = self.core.report.problems.lock().drop_passed(Instant::now());
        if let Some(left) = passing {
            self.core.platform.jobs.wake_after(left);
        }
        self.poll_runs();
        self.sync_tray_icon();
        self.poll_tray();
        // Here, not in `apply`: keys and picks arrive from the hook
        // and the grab, in frames that raise no intent.
        self.macros.poll_key_record(&self.core);
        self.macros.poll_paste();
        self.poll_screen_pick();
        self.refresh_if_changed();
        if let Some((started, events)) = self.core.platform.bridges.recording.take_finished() {
            self.recording_finished(started, events);
        }
        if self.core.platform.bridges.recording.take_cancelled() {
            self.path_for = None;
        }
        self.sync_overlay();
        // Page-shell syncs: the permissions probe, the chooser queue, the
        // run Prompt's drafts, and the Logs window's follow.
        self.settings.poll(&self.core.platform);
        self.drain_fired();
        self.drain_record_request();
        self.sync_prompt();
        self.logs.sync(&self.core);
        let showing = self.showing(PageKind::Data);
        self.data.poll(&mut self.core, showing);
        self.monitor_looks.poll(&self.core);
        let (gate, showing) = (self.gate(), self.showing(PageKind::Settings));
        let now = SystemTime::now();
        if self.backup.poll(&mut self.core, &gate, showing, now) {
            self.opening(Surface::RestorePrompt, None);
        }
        self.update.poll(&mut self.core, SystemTime::now());
        self.parts.poll(&mut self.core);
        self.refresh_if_changed();
    }

    fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
        self.sync_frame();
        let gate = self.gate();
        // What is read from several areas, before the views borrow them.
        let selected_path = self.shortcut_path();
        let choice = self.choice_prompt();
        let title_parts = self.title_parts();
        let suspended = self.prompt_waiting() || self.leaving.is_some();
        let run_highlight = self.run_highlight();
        let recording = self.core.platform.bridges.recording.status();
        let library = self.core.library.handle.library();
        let selected = self.macros.describe_selected(library, &gate);
        let can_run = self.macros.selected_can_run();
        let asking = self.pending_delete.as_ref();
        let theme = settings::theme(&self.core.settings.value.ui);
        // One view for each area.
        let data_tools = self.backup.view(&self.core, &gate);
        let update = self.update.view(&self.core, &gate);
        let notice = self.update.notice();
        let parts = self.parts.view(&gate);
        let problems = self.core.report.problems.lock();
        let note = self.core.step_note(Instant::now());
        let status = StatusView::of(&problems, &mut self.status_seen, note, notice);
        drop(problems);
        let data = if self.page == PageKind::Data {
            let icons = &self.core.library.images;
            let page = self.data.page_view(&self.core, icons, &gate, asking);
            Some(Box::new(page))
        } else {
            None
        };
        let run = self.run.view(&self.core.platform.prompts);
        let mut macros = self.macros.view(
            &self.core.platform,
            &self.core.settings.value.ui,
            &mut self.core.library.live_filters,
            &gate,
        );
        let undo = if gate.running {
            sqyre_persist::UndoState::default()
        } else {
            gate.undo.clone()
        };
        let toolbar = ToolbarView {
            pages: PageKind::LANDED,
            current: self.page,
            run_button: (self.page == PageKind::Macros).then_some(RunButton {
                running: gate.running,
                can_run,
            }),
            running_macro: run.running_macro,
            undo: undo.clone(),
            title: TitleView {
                parts: title_parts,
                typed: &mut self.title,
                may_change: gate.may_change(),
            },
            status,
        };
        let overlays = ShellOverlaysView {
            recording_keys: macros.key_record.is_some() || recording.is_some(),
            palette: self.palette.view(),
            chooser_rows: run.chooser_rows,
            key_record: macros.key_record.take(),
            recorded: macros.recorded.take(),
            recording_events: recording
                .filter(|_| self.page != PageKind::Macros)
                .map(|status| status.events),
            logs: self.logs.view(),
            intro: self.startup.intro(),
            choice,
            prompt: run.prompt,
            suspended,
            popup_open: macros.popup.is_some(),
            running: gate.running,
            selected_path,
            tree_shown: self.page == PageKind::Macros && macros.center == MacroCenterKind::Tree,
            page: self.page,
        };
        let page = match self.page {
            PageKind::Macros => PageView::Macros(Box::new(macros.into_page(Around {
                selected,
                run: run_highlight,
                gate: &gate,
                undo,
                confirm_delete: asking.map(PendingDelete::question),
                recording_events: recording.map(|status| status.events),
            }))),
            PageKind::Data => PageView::Data(data.expect("made above for this page")),
            PageKind::Settings => PageView::Settings(Box::new(self.settings.view(
                &mut self.core.settings,
                data_tools,
                update,
                parts,
            ))),
        };
        Frame {
            root: ShellRootView {
                root: SqyreRoot { toolbar, page },
                overlays,
            },
            cx: &self.core.cx,
            theme,
        }
    }

    fn apply(&mut self, intents: Vec<Intent>) {
        // The frame showed the fields: what none took has none.
        self.core.cx.set_made(None);
        for intent in intents {
            self.take(intent);
            self.refresh_if_changed();
            self.sync_forms();
        }
        self.settings
            .sync_form(&self.core, self.page == PageKind::Settings);
        self.macros.check_fields(&mut self.core);
        self.sync_fields();
        // Hide the window while a capture is armed
        // (`recording-input.md`): off on Android, whose one
        // window is the pick's surface.
        let hide_for_recording = HIDE_FOR_RECORDING_SUPPORTED
            && (self.run.hides_window()
                || self.core.settings.value.ui.hide_app_during_recording
                    && (self.core.platform.bridges.screen_click.is_armed()
                        || self.core.platform.bridges.recording.is_armed()));
        self.core.cx.set_hidden_for_recording(hide_for_recording);
        settings::push_panic_key(&self.core);
        settings::sync_logging(&self.core.settings.value);
        self.feedback.follow_settings(&mut self.core);
        self.sync_startup();
        self.macros.keep_last(&mut self.core);
        if self.core.settings.save(&self.core.platform.jobs) {
            self.overlay.follow_settings(&self.core);
            self.macros.follow_settings(&self.core);
            self.data.follow_settings(&self.core);
            self.data.rebuild_programs(&self.core);
        }
        // A settled settings change rebuilds the Android kit (its
        // run options changed); an unchanged batch rebuilds
        // nothing.
        if !self.shell_events.kit_is_current(&self.core.settings.value) {
            self.refresh_shell();
        }
        settings::offer_new_values(&mut self.core);
        settings::sync_problems(&mut self.core);
    }

    fn jobs(&self) -> &Jobs {
        &self.core.platform.jobs
    }

    fn exit(&mut self) {
        self.end_run_for_good();
        macros::temporary::clear_unused(&mut self.core.library, &self.core.settings.value);
        self.core.settings.file().write_now();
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
        sqyre_ports::diag::note(
            LogType::Application.failed(),
            "android: could not find the home directory",
        );
        return;
    };
    let data_dir = match home.data_dir() {
        Ok(data_dir) => data_dir,
        Err(error) => {
            sqyre_ports::diag::note(
                LogType::Application.failed(),
                &format!("android: could not resolve the data directory: {error}"),
            );
            return;
        }
    };
    sqyre_ports::diag::start(data_dir.logs());
    let app = match SqyreApp::load(&data_dir) {
        Ok(app) => app,
        Err(error) => {
            sqyre_ports::diag::note(
                LogType::Application.failed(),
                &format!("android: could not start: {error}"),
            );
            return;
        }
    };
    // An idle window draws nothing until it is woken.
    let jobs = app.core.platform.jobs.clone();
    sqyre_android::set_insets_handler(std::sync::Arc::new(move || jobs.wake()));
    let options = sqyre_ui::ShellOptions {
        app_id: sqyre_domain::APP_ID,
        covered_edges: Some(|| {
            let sqyre_android::Insets {
                left,
                top,
                right,
                bottom,
            } = sqyre_android::insets().get();
            sqyre_ui::CoveredEdges {
                left,
                top,
                right,
                bottom,
            }
        }),
        // The event loop would end only at the next event, and a phone
        // at rest sends none.
        on_closed: Some(|| {
            if let Err(error) = sqyre_android::bridge::finish_activity() {
                sqyre_ports::diag::note(
                    LogType::Application.failed(),
                    &format!("android: could not finish the activity: {error}"),
                );
            }
        }),
        ..sqyre_ui::ShellOptions::default()
    };
    if let Err(error) = sqyre_ui::run_android(options, app, android_app) {
        sqyre_ports::diag::note(LogType::Application.failed(), &format!("android: {error}"));
    }
}
