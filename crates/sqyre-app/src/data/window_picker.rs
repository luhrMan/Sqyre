//! A program's running program: its window picker, its binding and its icon.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::{kind, EntityId};
use sqyre_ports::{FocusError, ProcessIcon, WindowInfo};
use sqyre_ui::{name_matches, JobId, WindowPickerRow};

use super::ProgramId;
use crate::core::Core;
use crate::data::draft::DataDraft;
use crate::surfaces::Surface;
use crate::view::data::{running_program_path, DataTab};
use crate::view::PageKind;
use crate::SqyreApp;

/// The window picker open over one program's running-program row
/// (`data-editor-forms.md`): the focuser's own-order window list,
/// fetched on a job when it opened, its filter query, and the
/// already-filtered display rows. A pick writes the window's
/// binding into the program draft (the existing draft path, no
/// new commit door) and closes it.
pub(crate) struct WindowPicker {
    pub(crate) program: EntityId<kind::Program>,
    pub(crate) query: String,
    pub(crate) windows: Vec<WindowInfo>,
    pub(crate) rows: Vec<WindowPickerRow>,
    pub(crate) job: Option<JobId>,
    pub(crate) loading: bool,
    pub(crate) error: Option<String>,
}

/// A process icon's RGBA encoded as PNG, the bytes a program
/// save carries into its icon file; `None` when the pixels do
/// not fit the size or will not encode.
pub(crate) fn process_icon_png(icon: &ProcessIcon) -> Option<Arc<[u8]>> {
    let img = image::RgbaImage::from_raw(icon.width, icon.height, icon.rgba.clone())?;
    let mut out = Vec::new();
    {
        let encoder = image::codecs::png::PngEncoder::new(&mut out);
        use image::ImageEncoder as _;
        encoder
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .ok()?;
    }
    Some(Arc::from(out))
}

/// The running-program row's loaded icon for the draft binding:
/// the OS icon a listed or picked window carried, or the saved
/// process icon's bytes. Resolved by `sync_program_icon` whenever
/// the binding, the window list or the saved icon moves, so the
/// walk only reads it.
pub(crate) enum ProgramIcon {
    Window(ProcessIcon),
    Saved(Arc<[u8]>),
}

/// Read the saved icon of `program` into the icons that the views read, as
/// at a refresh: it leads the running-program row while the draft path is
/// the saved one.
pub(super) fn freshen_saved_icon(core: &mut Core, program: ProgramId) {
    let library = core.library.handle.library();
    let Some((name, _)) = library.programs().by_id(program) else {
        return;
    };
    let key = name.key().clone();
    let file = library.process_icon_file(&core.library.data_dir, &key);
    if let Some(bytes) = file.and_then(|file| std::fs::read(file).ok()) {
        let icon: Arc<[u8]> = Arc::from(bytes);
        let icons = &mut core.library.program_icons;
        icons.insert(key.clone(), icon.clone());
        core.cx.set_program_icon(&key, icon);
    }
}

impl SqyreApp {
    /// Drop the window picker when the form it opened from is no
    /// longer showing (another page, tab or program): leaving
    /// closes its surfaces (`surfaces.md`).
    pub(crate) fn sync_window_picker(&mut self) {
        let valid = self.page == PageKind::Data
            && self.data.tab == DataTab::Programs
            && self
                .window_picker
                .as_ref()
                .is_some_and(|picker| Some(picker.program) == self.data.selection.program)
            && matches!(self.data.edited(), Some(DataDraft::Program(open)) if Some(open.id()) == self.data.selection.program);
        if !valid {
            self.window_picker = None;
            self.window_picker_seen_open = false;
        }
    }

    /// Open the window picker for `program`'s row: list windows
    /// off the UI thread through Jobs, like the permissions
    /// probe. Reopening the open picker keeps its list and query.
    pub(crate) fn open_window_picker(&mut self, program: EntityId<kind::Program>) {
        if self.page != PageKind::Data
            || self.data.tab != DataTab::Programs
            || self.data.selection.program != Some(program)
        {
            return;
        }
        if self
            .window_picker
            .as_ref()
            .is_some_and(|picker| picker.program == program)
        {
            return;
        }
        self.opening(Surface::WindowPicker, None);
        let focuser = self.core.platform.adapters.windows.clone();
        let job = self.core.platform.jobs.spawn(move || focuser.list());
        self.window_picker = Some(WindowPicker {
            program,
            query: String::new(),
            windows: Vec::new(),
            rows: Vec::new(),
            job: Some(job),
            loading: true,
            error: None,
        });
        self.window_picker_seen_open = false;
    }

    /// Poll a finished window-list job into the picker, and from
    /// a window matching the draft binding, its OS icon.
    pub(crate) fn poll_window_picker(&mut self) {
        let (program, result) = {
            let Some(picker) = self.window_picker.as_mut() else {
                return;
            };
            let Some(job) = picker.job else {
                return;
            };
            if !self.core.platform.jobs.is_done(job) {
                return;
            }
            picker.job = None;
            picker.loading = false;
            let result = self
                .core
                .platform
                .jobs
                .drain::<Result<Vec<WindowInfo>, FocusError>>(job);
            let program = picker.program;
            match &result {
                Some(Ok(windows)) => {
                    picker.windows = windows.clone();
                    picker.error = None;
                }
                Some(Err(error)) => {
                    picker.error = Some(error.to_string());
                }
                None => {
                    picker.error = Some("the window list result was lost".into());
                }
            }
            (program, result)
        };
        match result {
            Some(Ok(windows)) => {
                self.recompute_window_rows();
                if let Some(DataDraft::Program(open)) = self.data.edited() {
                    if open.id() == program && !open.draft.value.process_path.trim().is_empty() {
                        let binding = sqyre_ports::WindowBinding {
                            process_path: open.draft.value.process_path.clone(),
                            window_title: open.draft.value.window_title.clone(),
                        };
                        if let Some(window) = binding.pick(&windows) {
                            self.program_window_icon = Some((
                                open.draft.value.process_path.clone(),
                                open.draft.value.window_title.clone(),
                                window.icon.clone(),
                            ));
                        }
                    }
                }
                self.sync_program_icon();
            }
            Some(Err(error)) => {
                self.core.report.problems.lock().error(
                    running_program_path(program),
                    format!("Could not list windows: {error}"),
                );
            }
            None => {
                self.core.report.problems.lock().error(
                    running_program_path(program),
                    "Could not list windows: the window list result was lost",
                );
            }
        }
    }

    /// Rebuild the picker's display rows: the focuser's windows
    /// in their own order (`lists.md`), filtered by the query as
    /// every list filter matches (case-folding subsequence of
    /// title, process name or path), the bound window current.
    pub(crate) fn recompute_window_rows(&mut self) {
        let Some(picker) = self.window_picker.as_mut() else {
            return;
        };
        let binding = match self.data.edited() {
            Some(DataDraft::Program(open)) => Some(sqyre_ports::WindowBinding {
                process_path: open.draft.value.process_path.clone(),
                window_title: open.draft.value.window_title.clone(),
            }),
            _ => None,
        };
        let bound = binding.as_ref().is_some_and(|binding| {
            !binding.process_path.trim().is_empty() || !binding.window_title.trim().is_empty()
        });
        let query = picker.query.clone();
        picker.rows = picker
            .windows
            .iter()
            .enumerate()
            .filter(|(_, window)| {
                query.trim().is_empty()
                    || name_matches(&query, &window.title)
                    || name_matches(&query, &window.process_name)
                    || name_matches(&query, &window.process_path)
            })
            .map(|(index, window)| WindowPickerRow {
                label: window.label(),
                window: index,
                icon: window.icon.clone(),
                current: bound
                    && binding
                        .as_ref()
                        .is_some_and(|binding| binding.matches(window)),
            })
            .collect();
    }

    /// Pick window `index`: write its binding into the program
    /// draft (the existing `ProgramMeta` draft path — Save still
    /// commits it as one `Update`), remember its icon, and close
    /// the picker. On Android the window's path is its package.
    pub(crate) fn apply_window_pick(&mut self, index: usize) {
        let Some(window) = self
            .window_picker
            .as_ref()
            .and_then(|picker| picker.windows.get(index).cloned())
        else {
            return;
        };
        let Some(picker) = self.window_picker.take() else {
            return;
        };
        self.window_picker_seen_open = false;
        let program = picker.program;
        if self.data.selection.program != Some(program) {
            return;
        }
        if let Some(DataDraft::Program(open)) = self.data.edited() {
            if open.id() != program {
                return;
            }
            let (path, title) = (window.process_key().to_string(), window.title.clone());
            self.program_window_icon = Some((path.clone(), title.clone(), window.icon.clone()));
            self.data.form.edit_program(|meta| {
                meta.process_path = path;
                meta.window_title = title;
            });
        }
        self.sync_program_icon();
        self.core.report.forget(&running_program_path(program));
    }

    /// The row's eraser: empty the draft binding (unsaved until
    /// Save, like every draft edit), and drop its icon.
    pub(crate) fn clear_running_program(&mut self) {
        self.data.form.edit_program(|meta| {
            meta.process_path.clear();
            meta.window_title.clear();
        });
        self.program_window_icon = None;
        self.sync_program_icon();
        if let Some(program) = self.data.selection.program {
            self.core.report.forget(&running_program_path(program));
        }
    }

    /// The row's folder: open the draft's process path (on
    /// Android, the package's App info screen) through the
    /// revealer service. Success clears any earlier failure at
    /// the row; failure is a problem there, never silence.
    pub(crate) fn reveal_program_folder(&mut self) {
        let Some(program) = self.data.selection.program else {
            return;
        };
        let path = match self.data.edited() {
            Some(DataDraft::Program(open)) if open.id() == program => {
                open.draft.value.process_path.trim().to_string()
            }
            _ => return,
        };
        if path.is_empty() {
            return;
        }
        self.reveal(std::path::Path::new(&path), running_program_path(program));
    }

    /// Open a folder outside Sqyre. Success clears any earlier failure
    /// at `scope`; failure is a problem there.
    pub(crate) fn reveal(&mut self, folder: &std::path::Path, scope: sqyre_ui::Path) {
        let revealed = self.core.platform.adapters.revealer.reveal(folder);
        let mut problems = self.core.report.problems.lock();
        problems.retain_not_at(&scope);
        if let Err(error) = revealed {
            problems.error(scope, format!("Could not open folder: {error}"));
        }
    }

    /// Resolve the row's effective leading icon from the draft
    /// binding: a listed or picked window's icon for exactly
    /// that binding, else the saved process icon while the draft
    /// path is the saved path, else the window glyph (`None`).
    pub(crate) fn sync_program_icon(&mut self) {
        let binding = match self.data.edited() {
            Some(DataDraft::Program(open)) if Some(open.id()) == self.data.selection.program => (
                open.draft.value.process_path.clone(),
                open.draft.value.window_title.clone(),
            ),
            _ => {
                self.program_icon = None;
                return;
            }
        };
        if binding.0.trim().is_empty() {
            self.program_icon = None;
            return;
        }
        if let Some((path, title, icon)) = &self.program_window_icon {
            if *path == binding.0 && *title == binding.1 {
                self.program_icon = icon.clone().map(ProgramIcon::Window);
                return;
            }
        }
        // The saved icon while the draft path is the saved path
        // (the library's meta, read here once per sync).
        let saved = self.data.selection.program.and_then(|program_id| {
            let library = &self.core.library;
            let (name, program) = library.handle.library().programs().by_id(program_id)?;
            let icon = library.program_icons.get(name.key());
            icon.filter(|_| program.meta.process_path == binding.0)
                .cloned()
        });
        self.program_icon = saved.map(ProgramIcon::Saved);
    }
}
