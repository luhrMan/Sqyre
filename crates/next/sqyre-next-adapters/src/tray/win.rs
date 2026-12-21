//! Windows tray: a notification-area icon (`tray-icon`).

use std::sync::Arc;

use sqyre_next_ports::{TrayCommand, TrayError, TRAY_MENU};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::{load_tray_rgba, BackendLink};

fn backend(op: &'static str, source: impl std::error::Error + Send + Sync + 'static) -> TrayError {
    TrayError::Backend {
        op,
        source: Arc::new(source),
    }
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
        let (rgba, width, height) = load_tray_rgba(32)?;
        let icon =
            Icon::from_rgba(rgba, width, height).map_err(|e| backend("create the tray icon", e))?;

        let menu = Menu::new();
        let hide_item =
            CheckMenuItem::new(TrayCommand::ToggleHidden.label(), true, link.hidden(), None);
        let mut items = Vec::new();
        let mut ids: Vec<(MenuId, TrayCommand)> = Vec::new();
        for entry in TRAY_MENU {
            match entry {
                None => menu.append(&PredefinedMenuItem::separator()),
                Some(command @ TrayCommand::ToggleHidden) => {
                    ids.push((hide_item.id().clone(), command));
                    menu.append(&hide_item)
                }
                Some(command @ (TrayCommand::Focus | TrayCommand::Quit)) => {
                    let item = MenuItem::new(command.label(), true, None);
                    ids.push((item.id().clone(), command));
                    let appended = menu.append(&item);
                    items.push(item);
                    appended
                }
            }
            .map_err(|e| backend("build the tray menu", e))?;
        }

        let tray_icon = TrayIconBuilder::new()
            .with_id(link.id.clone())
            .with_menu(Box::new(menu))
            .with_tooltip(link.title.clone())
            .with_icon(icon)
            .build()
            .map_err(|e| backend("create the tray icon", e))?;

        std::thread::Builder::new()
            .name("sqyre-next-tray-menu".into())
            .spawn(move || {
                let rx = MenuEvent::receiver();
                while let Ok(event) = rx.recv() {
                    if let Some((_, command)) = ids.iter().find(|(id, _)| *id == event.id) {
                        link.send(*command);
                    }
                }
            })
            .map_err(|e| backend("start the tray menu listener", e))?;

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
