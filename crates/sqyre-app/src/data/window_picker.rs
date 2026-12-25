//! A program's running program: its window picker, its binding and its icon.

#[cfg(test)]
mod tests;

use std::sync::Arc;

use sqyre_domain::ProgramMeta;
use sqyre_persist::{Op, PngImage};
use sqyre_ports::{FocusError, ProcessIcon, WindowBinding, WindowInfo};
use sqyre_ui::{name_matches, JobId, ProcessIconView, WindowPickerRow, WindowPickerView};

use super::ProgramId;
use crate::core::{Core, LibraryData, Platform};
use crate::draft_slot::OpenDraft;
use crate::view::data::running_program_path;

/// The running-program row of the program form. All of it belongs to the
/// loaded library. The form's draft holds the binding, and is told to it.
#[derive(Default)]
pub(super) struct RunningProgram {
    picker: Option<WindowPicker>,
    /// The icon of the last listed or picked window, with the binding it
    /// is of.
    window: Option<(WindowBinding, Option<ProcessIcon>)>,
    /// What leads the row, for the draft's binding.
    icon: Option<ProgramIcon>,
}

/// The window picker open over one program's running-program row
/// (`data-editor-forms.md`): the focuser's own-order window list,
/// fetched on a job when it opened, its filter query, and the
/// already-filtered display rows. A pick writes the window's
/// binding into the program draft (the existing draft path, no
/// new commit door) and closes it.
struct WindowPicker {
    program: ProgramId,
    query: String,
    windows: Vec<WindowInfo>,
    rows: Vec<WindowPickerRow>,
    /// Lists the windows, until it has.
    job: Option<JobId>,
    error: Option<String>,
    /// It showed a frame: its search takes focus when it appears
    /// (`surfaces.md`).
    seen: bool,
}

/// The running-program row's loaded icon for the draft binding:
/// the OS icon a listed or picked window carried, or the saved
/// process icon's bytes.
enum ProgramIcon {
    Window(ProcessIcon),
    Saved(Arc<[u8]>),
}

/// The row's parts as the page shows them.
pub(crate) struct Shown<'a> {
    pub(crate) icon: Option<ProcessIconView<'a>>,
    pub(crate) picker: Option<WindowPickerView<'a>>,
}

/// A process icon's RGBA encoded as PNG, the bytes a program
/// save carries into its icon file; `None` when the pixels do
/// not fit the size or will not encode.
fn process_icon_png(icon: &ProcessIcon) -> Option<Arc<[u8]>> {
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

fn binding_of(meta: &ProgramMeta) -> WindowBinding {
    WindowBinding {
        process_path: meta.process_path.clone(),
        window_title: meta.window_title.clone(),
    }
}

impl RunningProgram {
    /// List the windows to pick one for `program` from, off the UI thread
    /// through Jobs, like the permissions probe.
    pub(super) fn open_picker(&mut self, platform: &Platform, program: ProgramId) {
        let focuser = platform.adapters.windows.clone();
        self.picker = Some(WindowPicker {
            program,
            query: String::new(),
            windows: Vec::new(),
            rows: Vec::new(),
            job: Some(platform.jobs.spawn(move || focuser.list())),
            error: None,
            seen: false,
        });
    }

    pub(super) fn close_picker(&mut self) {
        self.picker = None;
    }

    /// The program whose window is being picked.
    pub(super) fn picks_for(&self) -> Option<ProgramId> {
        self.picker.as_ref().map(|picker| picker.program)
    }

    /// Take a finished window list into the picker, and the icon of the
    /// window that the edited program is bound to.
    pub(super) fn poll(&mut self, core: &Core, edited: Option<&OpenDraft<ProgramMeta>>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let jobs = &core.platform.jobs;
        let Some(job) = picker.job.take_if(|job| jobs.is_done(*job)) else {
            return;
        };
        let why = match jobs.drain::<Result<Vec<WindowInfo>, FocusError>>(job) {
            Some(Ok(windows)) => {
                picker.windows = windows;
                picker.error = None;
                if let Some(open) = edited {
                    let binding = binding_of(&open.draft.value);
                    let bound = !binding.process_path.trim().is_empty();
                    let window = binding.pick(&picker.windows).filter(|_| bound);
                    if let Some(icon) = window.map(|window| window.icon.clone()) {
                        self.window = Some((binding, icon));
                    }
                }
                self.filter(edited);
                self.sync_icon(&core.library, edited);
                return;
            }
            Some(Err(error)) => error.to_string(),
            None => "the window list result was lost".to_string(),
        };
        let scope = running_program_path(picker.program);
        let problem = format!("Could not list windows: {why}");
        core.report.error(scope, problem);
        picker.error = Some(why);
    }

    /// Rebuild the picker's display rows: the focuser's windows
    /// in their own order (`lists.md`), filtered by the query as
    /// every list filter matches (case-folding subsequence of
    /// title, process name or path), the bound window current.
    pub(super) fn filter(&mut self, edited: Option<&OpenDraft<ProgramMeta>>) {
        let Some(picker) = &mut self.picker else {
            return;
        };
        let binding = edited.map(|open| binding_of(&open.draft.value));
        let binding = binding.filter(|binding| {
            !binding.process_path.trim().is_empty() || !binding.window_title.trim().is_empty()
        });
        let query = &picker.query;
        picker.rows = picker
            .windows
            .iter()
            .enumerate()
            .filter(|(_, window)| {
                query.trim().is_empty()
                    || name_matches(query, &window.title)
                    || name_matches(query, &window.process_name)
                    || name_matches(query, &window.process_path)
            })
            .map(|(index, window)| WindowPickerRow {
                label: window.label(),
                window: index,
                icon: window.icon.clone(),
                current: binding
                    .as_ref()
                    .is_some_and(|binding| binding.matches(window)),
            })
            .collect();
    }

    /// Pick window `index`, which closes the picker: its program, and the
    /// binding to that window. On Android the window's path is its package.
    pub(super) fn take_pick(&mut self, index: usize) -> Option<(ProgramId, WindowBinding)> {
        let window = self.picker.as_ref()?.windows.get(index)?.clone();
        let program = self.picker.take()?.program;
        let binding = WindowBinding {
            process_path: window.process_key().to_string(),
            window_title: window.title,
        };
        self.window = Some((binding.clone(), window.icon));
        Some((program, binding))
    }

    /// The program is bound to no window any more.
    pub(super) fn forget_window(&mut self) {
        self.window = None;
    }

    /// Resolve the row's effective leading icon from the draft
    /// binding: a listed or picked window's icon for exactly
    /// that binding, else the saved process icon while the draft
    /// path is the saved path, else the window glyph (`None`).
    pub(super) fn sync_icon(
        &mut self,
        data: &LibraryData,
        edited: Option<&OpenDraft<ProgramMeta>>,
    ) {
        self.icon = edited.and_then(|open| {
            let binding = binding_of(&open.draft.value);
            if binding.process_path.trim().is_empty() {
                return None;
            }
            match &self.window {
                Some((of, icon)) if *of == binding => icon.clone().map(ProgramIcon::Window),
                Some(_) | None => {
                    let (name, program) = data.handle.library().programs().by_id(open.id())?;
                    let saved = data.program_icons.get(name.key());
                    let saved = saved.filter(|_| program.meta.process_path == binding.process_path);
                    saved.cloned().map(ProgramIcon::Saved)
                }
            }
        });
    }

    /// The process-icon change a program save carries beside its
    /// binding (`data-editor-forms.md`): the icon a listed or
    /// picked window handed over for exactly this binding, encoded
    /// as the program's icon file; a binding changed to a path with
    /// no icon drops the stale file; an unchanged binding, or a
    /// cleared one, leaves the file alone. An icon that will not
    /// encode is noted and skipped — the binding still saves.
    pub(super) fn icon_op(&self, open: &OpenDraft<ProgramMeta>) -> Option<Op> {
        let (target, binding) = (open.draft.target(), binding_of(&open.draft.value));
        let path = binding.process_path.trim();
        if path.is_empty() {
            return None;
        }
        if let Some((of, Some(icon))) = &self.window {
            if *of == binding {
                let png = process_icon_png(icon);
                if png.is_none() {
                    sqyre_ports::diag::note(
                        "could not encode a program's process icon; its binding saved without one",
                    );
                }
                return png.map(|png| Op::set_program_icon(target, Some(PngImage::png(png))));
            }
        }
        (open.base().process_path.trim() != path).then(|| Op::set_program_icon(target, None))
    }

    pub(super) fn view(&mut self) -> Shown<'_> {
        Shown {
            icon: self.icon.as_ref().map(|icon| match icon {
                ProgramIcon::Window(icon) => ProcessIconView::Rgba(icon),
                ProgramIcon::Saved(bytes) => ProcessIconView::Bytes(bytes),
            }),
            picker: self.picker.as_mut().map(|picker| WindowPickerView {
                query: &mut picker.query,
                rows: &picker.rows,
                loading: picker.job.is_some(),
                error: picker.error.as_deref(),
                fresh: !std::mem::replace(&mut picker.seen, true),
            }),
        }
    }
}
