//! What is open over the page (`surfaces.md`): opening one surface
//! closes every other it was not opened from.

#[cfg(test)]
mod tests;

use sqyre_ui::{Path, Segment, SidePanel};

use crate::settings;
use crate::view::macros::{templates_path, MacroCenterKind, TreePopup};
use crate::view::overlays::{
    chooser_path, menu_path, palette_path, recorded_path, replace_path, restore_path,
    run_prompt_path, stale_yaml_path,
};
use crate::view::PageKind;
use crate::SqyreApp;

/// Everything Sqyre opens over a page. Tooltips are not here: they
/// follow the pointer and open nothing. Nor is the question about unsaved
/// edits (`unsaved.rs`): no opening may close it, so it waits its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// A popup of the action tree's toolbar.
    TreePopup,
    /// The macros to start from.
    Templates,
    Logs,
    Palette,
    WindowPicker,
    /// A row menu, a choice list or a suggestion list opened from
    /// the page's panels: egui holds it, not the app.
    Menu,
    Chooser,
    KeyRecorder,
    /// The macro recording's own prompt.
    Recording,
    /// Whether to add a finished recording.
    Recorded,
    DeletePrompt,
    ReplacePrompt,
    /// Which of the edited YAML and the macro changed under it to keep.
    StaleYaml,
    /// How to restore a backup that was picked.
    RestorePrompt,
    RunPrompt,
}

impl Surface {
    const ALL: [Self; 15] = [
        Self::TreePopup,
        Self::Templates,
        Self::Logs,
        Self::Palette,
        Self::WindowPicker,
        Self::Menu,
        Self::Chooser,
        Self::KeyRecorder,
        Self::Recording,
        Self::Recorded,
        Self::DeletePrompt,
        Self::ReplacePrompt,
        Self::StaleYaml,
        Self::RestorePrompt,
        Self::RunPrompt,
    ];

    /// The surface that is opened, closed or confirmed at `path`. A delete's
    /// prompt is at the path of what it deletes, so it is not among them.
    pub(crate) fn at(path: &Path) -> Option<Self> {
        let whole = [
            (Self::Templates, templates_path()),
            (Self::Palette, palette_path()),
            (Self::Menu, menu_path()),
            (Self::Chooser, chooser_path()),
            (Self::Recorded, recorded_path()),
            (Self::ReplacePrompt, replace_path()),
            (Self::StaleYaml, stale_yaml_path()),
            (Self::RestorePrompt, restore_path()),
            (Self::RunPrompt, run_prompt_path()),
        ];
        if let Some((surface, _)) = whole.into_iter().find(|(_, own)| own == path) {
            Some(surface)
        } else if TreePopup::from_path(path).is_some() {
            Some(Self::TreePopup)
        } else if path.segments().last() == Some(&Segment::Field("window-picker")) {
            Some(Self::WindowPicker)
        } else if path.has_named("logs") {
            Some(Self::Logs)
        } else {
            None
        }
    }

    /// Whether the surface belongs to the page under it, and so
    /// closes when the page is left. A run's Prompt belongs to the
    /// run, and a recording goes on whatever page shows.
    const fn of_page(self) -> bool {
        !matches!(self, Self::RunPrompt | Self::Recording)
    }
}

impl SqyreApp {
    /// Every opening goes through here: `opened` is opening from
    /// inside `from` (`None`: from the page, or by itself), so every
    /// other open surface closes.
    pub(crate) fn opening(&mut self, opened: Surface, from: Option<Surface>) {
        for surface in Surface::ALL {
            if surface != opened && Some(surface) != from {
                self.close_surface(surface);
            }
        }
    }

    /// Open the toolbar popup at `path`, while the toolbar is there.
    pub(crate) fn open_tree_popup(&mut self, path: &Path) {
        let toolbar = self.page == PageKind::Macros
            && self.macros.shows(MacroCenterKind::Tree)
            && self.macros.selected().is_some();
        if let Some(popup) = TreePopup::from_path(path).filter(|_| toolbar) {
            self.opening(Surface::TreePopup, None);
            self.macros.open_popup(popup);
        }
    }

    /// Open the templates in the macro list's panel, which opens too.
    pub(crate) fn open_templates(&mut self) {
        if self.page == PageKind::Macros {
            self.opening(Surface::Templates, None);
            settings::open_panel(&mut self.core, SidePanel::Left);
            self.macros.open_templates();
        }
    }

    /// Open the window picker over the form of the program in `path`
    /// (`data-editor-forms.md`).
    pub(crate) fn open_window_picker(&mut self, path: &Path) {
        let page = self.page == PageKind::Data;
        let program = path.program_id();
        if let Some(program) = program.filter(|id| page && self.data.can_pick_window(*id)) {
            self.opening(Surface::WindowPicker, None);
            self.data.open_window_picker(&self.core.platform, program);
        }
    }

    /// Follow the log of the action in `path`.
    pub(crate) fn open_logs(&mut self, path: &Path) {
        if let Some(action) = path.action_id() {
            self.opening(Surface::Logs, None);
            self.logs.open(action);
        }
    }

    /// Leaving a page closes every surface of the page it leaves
    /// first, and coming back does not reopen them.
    pub(crate) fn close_page_surfaces(&mut self) {
        for surface in Surface::ALL {
            if surface.of_page() {
                self.close_surface(surface);
            }
        }
    }

    /// Close `surface` if it is open. For a prompt or a recorder
    /// that is its Cancel: nothing it was editing is kept.
    pub(crate) fn close_surface(&mut self, surface: Surface) {
        match surface {
            Surface::TreePopup => self.macros.close_popup(),
            Surface::Templates => self.macros.close_templates(),
            Surface::Logs => self.logs.close(),
            Surface::Palette => self.palette.close(),
            Surface::WindowPicker => self.data.close_window_picker(),
            Surface::Menu => self.core.cx.request_close_popups(),
            Surface::Chooser => self.run.close_chooser(),
            Surface::KeyRecorder => self.macros.cancel_key_record(&self.core),
            Surface::Recording => {
                if self.core.platform.bridges.recording.is_armed() {
                    self.core.platform.bridges.recording.cancel();
                }
            }
            Surface::Recorded => self.macros.drop_recorded(),
            Surface::DeletePrompt => self.pending_delete = None,
            Surface::ReplacePrompt => self.pending_replace = None,
            Surface::StaleYaml => self.macros.close_which_yaml(),
            Surface::RestorePrompt => self.backup.drop_opened(),
            Surface::RunPrompt => {
                if let Some(pending) = self.core.platform.prompts.pending() {
                    self.core.platform.prompts.cancel(pending.id);
                }
            }
        }
    }
}
