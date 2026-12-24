//! What is open over the page (`surfaces.md`): opening one surface
//! closes every other it was not opened from.

#[cfg(test)]
mod tests;

use crate::SqyreApp;

/// Everything Sqyre opens over a page. Tooltips are not here: they
/// follow the pointer and open nothing. Nor is the question about unsaved
/// edits (`unsaved.rs`): no opening may close it, so it waits its turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Surface {
    /// A popup of the action tree's toolbar.
    TreePopup,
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
    const ALL: [Self; 14] = [
        Self::TreePopup,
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

    /// Leaving a page closes every surface of the page it leaves
    /// first, and coming back does not reopen them.
    pub(crate) fn close_page_surfaces(&mut self) {
        for surface in Surface::ALL {
            if surface.of_page() {
                self.close_surface(surface);
            }
        }
        self.ref_picker = None;
    }

    /// Close `surface` if it is open. For a prompt or a recorder
    /// that is its Cancel: nothing it was editing is kept.
    pub(crate) fn close_surface(&mut self, surface: Surface) {
        match surface {
            Surface::TreePopup => self.tree_popup = None,
            Surface::Logs => {
                self.logs_action = None;
                self.logs_open = false;
                self.logs_for = None;
            }
            Surface::Palette => self.palette_open = false,
            Surface::WindowPicker => {
                self.window_picker = None;
                self.window_picker_seen_open = false;
            }
            Surface::Menu => self.core.cx.request_close_popups(),
            Surface::Chooser => {
                self.chooser_queue.clear();
                self.chooser_rows.clear();
            }
            Surface::KeyRecorder => self.cancel_key_record(),
            Surface::Recording => {
                if self.core.platform.bridges.recording.is_armed() {
                    self.core.platform.bridges.recording.cancel();
                }
            }
            Surface::Recorded => self.pending_recording = None,
            Surface::DeletePrompt => self.pending_delete = None,
            Surface::ReplacePrompt => self.pending_replace = None,
            Surface::StaleYaml => self.stale_yaml = false,
            Surface::RestorePrompt => self.backup.opened = None,
            Surface::RunPrompt => {
                if let Some(pending) = self.prompt_service.pending() {
                    self.prompt_service.cancel(pending.id);
                }
            }
        }
    }
}
