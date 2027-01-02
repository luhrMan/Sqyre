//! Linux tray: a StatusNotifierItem over D-Bus (`ksni`).

use ksni::blocking::{Handle, TrayMethods};
use sqyre_ports::{TrayCommand, TrayError, TRAY_MENU};

use super::{backend, load_tray_rgba, BackendLink};

pub(super) const CAN_HIDE_WINDOW: bool = true;

/// Flatpak/Snap cannot own `org.kde.StatusNotifierItem-PID-ID`; those
/// install under the connection's unique name instead (Chromium-style).
/// Host installs keep the well-known name.
fn sandboxed() -> bool {
    crate::env::in_flatpak() || crate::env::var_os("SNAP").is_some()
}

/// RGBA to the ARGB ksni's pixmap carries.
fn argb(mut rgba: Vec<u8>) -> Vec<u8> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.rotate_right(1);
    }
    rgba
}

/// The tray pixmap ksni publishes.
fn pixmap(rgba: Vec<u8>, width: u32, height: u32) -> ksni::Icon {
    ksni::Icon {
        width: width as i32,
        height: height as i32,
        data: argb(rgba),
    }
}

pub(super) struct Backend {
    handle: Option<Handle<LinuxTray>>,
}

impl Backend {
    pub(super) fn install(link: BackendLink) -> Result<Self, TrayError> {
        let (rgba, width, height) = load_tray_rgba(sqyre_theme::BRAND_GOLD)?;
        let icon = pixmap(rgba, width, height);
        let handle = LinuxTray { icon, link }
            .disable_dbus_name(sandboxed())
            .spawn()
            .map_err(|error| backend("register the StatusNotifierItem", error))?;
        Ok(Self {
            handle: Some(handle),
        })
    }

    /// `menu()` reads the shared flag; `update` re-publishes the menu.
    pub(super) fn sync_hidden(&self, _hidden: bool) {
        if let Some(handle) = &self.handle {
            let _ = handle.update(|_| {});
        }
    }

    pub(super) fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32) {
        let Some(handle) = &self.handle else {
            return;
        };
        let _ = handle.update(|tray| tray.icon = pixmap(rgba, width, height));
    }
}

impl Drop for Backend {
    fn drop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        // ksni unregister is a sync D-Bus round-trip; abandon on process
        // exit — the connection drop cleans up the StatusNotifierItem.
        if sqyre_ports::diag::process_exiting() {
            std::mem::forget(handle);
            return;
        }
        drop(handle);
    }
}

struct LinuxTray {
    icon: ksni::Icon,
    link: BackendLink,
}

impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        self.link.id.clone()
    }

    fn title(&self) -> String {
        self.link.title.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.link.title.clone(),
            ..Default::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
        TRAY_MENU
            .into_iter()
            .map(|entry| {
                let Some(command) = entry else {
                    return MenuItem::Separator;
                };
                let activate = Box::new(move |this: &mut Self, _token| this.link.send(command));
                match command {
                    TrayCommand::ToggleHidden => CheckmarkItem {
                        label: command.label().into(),
                        checked: self.link.hidden(),
                        activate,
                        ..Default::default()
                    }
                    .into(),
                    TrayCommand::Focus | TrayCommand::Quit => StandardItem {
                        label: command.label().into(),
                        icon_name: if command == TrayCommand::Quit {
                            "application-exit".into()
                        } else {
                            String::new()
                        },
                        activate,
                        ..Default::default()
                    }
                    .into(),
                }
            })
            .collect()
    }

    /// Left-click brings a hidden window back; a shown one is left alone.
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        if self.link.hidden() {
            self.link.send(TrayCommand::Focus);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rgba_becomes_argb_pixel_wise() {
        assert_eq!(
            argb(vec![1, 2, 3, 4, 5, 6, 7, 8]),
            vec![4, 1, 2, 3, 8, 5, 6, 7]
        );
    }
}
