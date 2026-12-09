//! Linux tray: a StatusNotifierItem over D-Bus (`ksni`).

use super::{load_tray_rgba, BackendLink, TrayCommand, TrayError, MENU};
use ksni::blocking::{Handle, TrayMethods};

/// Why the StatusNotifierItem could not be registered.
#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    /// No StatusNotifierItem host / watcher, or D-Bus failed.
    #[error("StatusNotifierItem: {0}")]
    StatusNotifier(#[source] ksni::Error),
}

pub(super) struct Backend {
    handle: Option<Handle<LinuxTray>>,
}

impl Backend {
    pub(super) fn install(link: BackendLink) -> Result<Self, TrayError> {
        let (rgba, w, h) = load_tray_rgba(32)?;
        let mut argb = rgba;
        for pixel in argb.as_chunks_mut::<4>().0 {
            pixel.rotate_right(1); // RGBA → ARGB
        }
        let icon = ksni::Icon {
            width: w as i32,
            height: h as i32,
            data: argb,
        };
        // Flatpak/Snap cannot own org.kde.StatusNotifierItem-PID-ID; use the
        // connection's unique name instead (Chromium-style). Host installs keep
        // the well-known name. Flatpak also needs talk-name=StatusNotifierWatcher.
        let sandboxed = sqyre_update::is_flatpak_install()
            || std::path::Path::new("/.flatpak-info").exists()
            || std::env::var_os("SNAP").is_some();
        let handle = LinuxTray { icon, link }
            .disable_dbus_name(sandboxed)
            .spawn()
            .map_err(BackendError::StatusNotifier)?;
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
}

impl Drop for Backend {
    fn drop(&mut self) {
        let Some(handle) = self.handle.take() else {
            return;
        };
        // ksni unregister is a sync D-Bus round-trip; abandon on process
        // exit — the connection drop cleans up the StatusNotifierItem.
        #[cfg(feature = "native-runtime")]
        {
            if sqyre_ports::process_exiting() {
                sqyre_ports::cap_log("TRAY", "drop", "handle=abandon");
                std::mem::forget(handle);
                return;
            }
            let t0 = std::time::Instant::now();
            drop(handle);
            sqyre_ports::cap_log(
                "TRAY",
                "drop",
                &format!("handle_ms={}", t0.elapsed().as_millis()),
            );
        }
        #[cfg(not(feature = "native-runtime"))]
        drop(handle);
    }
}

struct LinuxTray {
    icon: ksni::Icon,
    link: BackendLink,
}

impl ksni::Tray for LinuxTray {
    fn id(&self) -> String {
        sqyre_ports::APP_ID.into()
    }

    fn title(&self) -> String {
        sqyre_ports::APP_NAME.into()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: sqyre_ports::APP_NAME.into(),
            ..Default::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::{CheckmarkItem, MenuItem, StandardItem};
        MENU.into_iter()
            .map(|entry| {
                let Some(cmd) = entry else {
                    return MenuItem::Separator;
                };
                let activate = Box::new(move |this: &mut Self| this.link.send(cmd));
                match cmd {
                    TrayCommand::ToggleHidden => CheckmarkItem {
                        label: cmd.label().into(),
                        checked: self.link.hidden(),
                        activate,
                        ..Default::default()
                    }
                    .into(),
                    TrayCommand::Focus | TrayCommand::Quit => StandardItem {
                        label: cmd.label().into(),
                        icon_name: if cmd == TrayCommand::Quit {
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
    fn activate(&mut self, _x: i32, _y: i32) {
        if self.link.hidden() {
            self.link.send(TrayCommand::Focus);
        }
    }
}
