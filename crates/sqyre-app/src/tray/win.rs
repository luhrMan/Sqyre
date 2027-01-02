//! Windows tray: a notification-area icon (`tray-icon`).

use std::sync::Arc;

use sqyre_ports::{TrayCommand, TrayError, TRAY_MENU};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use super::{backend, load_tray_rgba, BackendLink};

pub(super) const CAN_HIDE_WINDOW: bool = true;

/// Menu items are `!Send` (Rc): they stay on the UI thread here.
pub(super) struct Backend {
    icon: TrayIcon,
    _items: Vec<MenuItem>,
    hide_item: CheckMenuItem,
}

impl Backend {
    pub(super) fn install(link: BackendLink) -> Result<Self, TrayError> {
        let (rgba, width, height) = load_tray_rgba(sqyre_theme::BRAND_GOLD)?;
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

        // tray-icon delivers menu picks on its own thread; the handler
        // queues the command and wakes the UI, so an idle window still
        // sees Focus / Hide / Quit. No thread is started here: the app
        // owns background work through Jobs.
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some((_, command)) = ids.iter().find(|(id, _)| *id == event.id) {
                link.send(*command);
            }
        })));

        Ok(Self {
            icon: tray_icon,
            _items: items,
            hide_item,
        })
    }

    pub(super) fn sync_hidden(&self, hidden: bool) {
        self.hide_item.set_checked(hidden);
    }

    pub(super) fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32) {
        let Ok(icon) = Icon::from_rgba(rgba, width, height) else {
            return;
        };
        let _ = self.icon.set_icon(Some(icon));
    }
}
