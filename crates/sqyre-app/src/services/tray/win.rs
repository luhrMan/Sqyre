//! Windows tray: a notification-area icon (`tray-icon`).

use super::{load_tray_rgba, BackendLink, TrayCommand, TrayError, MENU};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

/// Why the notification-area icon could not be created.
#[derive(Debug, thiserror::Error)]
pub enum BackendError {
    /// The rasterized icon was rejected by `tray-icon`.
    #[error("tray icon: {0}")]
    Icon(#[source] tray_icon::BadIcon),
    /// Building the tray context menu failed.
    #[error("tray menu: {0}")]
    Menu(#[source] tray_icon::menu::Error),
    /// Creating the notification-area icon failed.
    #[error("tray build: {0}")]
    Build(#[source] tray_icon::Error),
    /// The menu-event listener thread could not start.
    #[error("tray menu thread: {0}")]
    Thread(#[source] std::io::Error),
}

/// Menu items are `!Send` (Rc): they stay on the UI thread here, and only
/// their [`MenuId`]s move into the listener.
pub(super) struct Backend {
    _icon: TrayIcon,
    _items: Vec<MenuItem>,
    hide_item: CheckMenuItem,
}

impl Backend {
    pub(super) fn install(link: BackendLink) -> Result<Self, TrayError> {
        let (rgba, w, h) = load_tray_rgba(32)?;
        let icon = Icon::from_rgba(rgba, w, h).map_err(BackendError::Icon)?;

        let menu = Menu::new();
        let hide_item =
            CheckMenuItem::new(TrayCommand::ToggleHidden.label(), true, link.hidden(), None);
        let mut items = Vec::new();
        let mut ids: Vec<(MenuId, TrayCommand)> = Vec::new();
        for entry in MENU {
            match entry {
                None => menu.append(&PredefinedMenuItem::separator()),
                Some(cmd @ TrayCommand::ToggleHidden) => {
                    ids.push((hide_item.id().clone(), cmd));
                    menu.append(&hide_item)
                }
                Some(cmd @ (TrayCommand::Focus | TrayCommand::Quit)) => {
                    let item = MenuItem::new(cmd.label(), true, None);
                    ids.push((item.id().clone(), cmd));
                    let appended = menu.append(&item);
                    items.push(item);
                    appended
                }
            }
            .map_err(BackendError::Menu)?;
        }

        let tray_icon = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip(sqyre_ports::APP_NAME)
            .with_icon(icon)
            .build()
            .map_err(BackendError::Build)?;

        std::thread::Builder::new()
            .name("sqyre-tray-menu".into())
            .spawn(move || {
                let rx = MenuEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if let Some((_, cmd)) = ids.iter().find(|(id, _)| *id == event.id) {
                        link.send(*cmd);
                    }
                }
            })
            .map_err(BackendError::Thread)?;

        Ok(Self {
            _icon: tray_icon,
            _items: items,
            hide_item,
        })
    }

    pub(super) fn sync_hidden(&self, hidden: bool) {
        self.hide_item.set_checked(hidden);
    }
}
