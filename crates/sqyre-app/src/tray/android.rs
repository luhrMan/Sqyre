//! The status bar icon: an ongoing notification, up while Sqyre and its
//! accessibility service both run. A tap opens Sqyre, which Android does
//! on its own. Quit opens it too, for the question about unsaved edits,
//! and no frame that could quit runs behind another app.

use std::sync::Arc;

use sqyre_ports::{TrayCommand, TrayError};

use super::{backend, BackendLink};

/// Home hides an app, and its icon on the home screen brings it back.
pub(super) const CAN_HIDE_WINDOW: bool = false;

pub(super) struct Backend;

impl Backend {
    pub(super) fn install(link: BackendLink) -> Result<Self, TrayError> {
        let title = link.title.clone();
        sqyre_android::set_quit_handler(Arc::new(move || link.send(TrayCommand::Quit)));
        sqyre_android::bridge::show_status_icon(&title, TrayCommand::Quit.label())
            .map_err(|error| backend("show the notification", error))?;
        Ok(Self)
    }

    /// Nothing in the notification says whether the window shows.
    pub(super) fn sync_hidden(&self, _hidden: bool) {}

    /// The picture in the notification. Android draws the one in the
    /// status bar itself, in one colour.
    pub(super) fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32) {
        if let Err(error) = sqyre_android::bridge::set_status_picture(&rgba, width, height) {
            sqyre_ports::diag::note(
                sqyre_domain::LogType::SystemTray.failed(),
                &format!("notification picture not set: {error}"),
            );
        }
    }
}
