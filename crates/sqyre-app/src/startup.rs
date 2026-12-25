//! How Sqyre starts and closes (`shell.md`, Starting): the first-start
//! permissions prompt, the tray, and starting at login.

use sqyre_ui::Path;

use crate::SqyreApp;

/// One thing the first start says Sqyre needs.
pub struct IntroItem {
    pub title: &'static str,
    pub why: &'static str,
    /// A command only the user can run.
    pub command: Option<&'static str>,
}

const fn item(title: &'static str, why: &'static str) -> IntroItem {
    IntroItem {
        title,
        why,
        command: None,
    }
}

#[cfg(not(target_os = "android"))]
const HOTKEYS_WHY: &str =
    "Sqyre listens for your macros' hotkeys and the stop key while other apps are in front.";
const CAPTURE_WHY: &str = "Image search, text reading and Find Pixel look at the screen.";

/// What a phone asks for.
#[cfg(target_os = "android")]
fn intro_items() -> Vec<IntroItem> {
    vec![
        item("Screen recording", CAPTURE_WHY),
        item("Accessibility service", "Lets macros tap, swipe and type."),
    ]
}

/// What this desktop needs: a portal session asks for each, others do not.
#[cfg(not(target_os = "android"))]
fn intro_items() -> Vec<IntroItem> {
    if !sqyre_probe::portal_session() {
        return vec![
            item("Global hotkeys", HOTKEYS_WHY),
            item("Screen capture", CAPTURE_WHY),
        ];
    }
    let mut items = vec![
        item(
            "Screen sharing",
            "Your desktop asks which screens Sqyre may see. Choose every one: image search, text \
             reading and Find Pixel need them.",
        ),
        item(
            "Remote interaction",
            "In the same dialog, turn on Allow Remote Interaction so that macros can click and type.",
        ),
        item(
            "Global shortcuts",
            "Your desktop may ask to register the keys that start your macros.",
        ),
    ];
    if !sqyre_probe::user_can_open_evdev() {
        items.push(IntroItem {
            title: "Input devices",
            why:
                "Hotkeys need to read your keyboard while other apps are in front. Run this, then \
                  log out and in again:",
            command: Some("sudo usermod -aG input $USER"),
        });
    }
    items
}

/// Starts Sqyre at login (`sqyre_ui::set_autostart`).
pub(crate) struct OsLoginItem;

impl sqyre_ports::LoginItem for OsLoginItem {
    fn set(&self, on: bool) -> std::io::Result<()> {
        sqyre_ui::set_autostart(crate::APP_ID, "Sqyre", on)
    }
}

impl SqyreApp {
    /// The last of starting, once the app is built. Until the first-start
    /// prompt is answered nothing that makes the desktop ask starts.
    pub(crate) fn start(&mut self) {
        // Sets starting at login again: Sqyre may have moved since.
        self.sync_startup();
        if !self.core.settings.value.runtime.permissions_intro_done {
            self.intro = Some(intro_items());
            return;
        }
        self.start_hooks();
        if self.core.settings.value.data.start_minimized && self.tray.is_some() {
            self.set_tray_visible(false);
        }
    }

    /// The first-start prompt was answered.
    pub(crate) fn finish_intro(&mut self) {
        if self.intro.take().is_some() {
            self.core.settings.value.runtime.permissions_intro_done = true;
            self.start_hooks();
        }
    }

    /// Whether closing the window hides it in the tray.
    pub(crate) fn closes_to_tray(&self) -> bool {
        self.core.settings.value.data.close_to_tray && self.tray.is_some()
    }

    /// Follow the settings that say how Sqyre starts and closes.
    pub(crate) fn sync_startup(&mut self) {
        self.core.cx.set_close_to_tray(self.closes_to_tray());
        let on = self.core.settings.value.data.launch_on_login;
        if on != self.login_item {
            self.set_login_item(on);
        }
    }

    fn set_login_item(&mut self, on: bool) {
        self.login_item = on;
        if let Err(error) = self.core.platform.adapters.login_item.set(on) {
            // The setting says what is so.
            self.core.settings.value.data.launch_on_login = !on;
            self.login_item = !on;
            let what = if on { "start" } else { "stop starting" };
            let problem = format!("Sqyre could not {what} at login: {error}");
            sqyre_ports::diag::note(&problem);
            self.core.report.error(Path::root(), problem);
        }
    }

    /// Remember the selected macro for the next start.
    pub(crate) fn sync_last_macro(&mut self) {
        let library = self.core.library.handle.library();
        let selected = self
            .macros
            .selected()
            .and_then(|id| library.macros().by_id(id));
        if let Some((name, _)) = selected {
            let last = &mut self.core.settings.value.runtime.last_selected_macro;
            if last.as_str() != name.as_str() {
                *last = name.as_str().to_string();
            }
        }
    }

    /// Select the macro that was selected last time, when that is wanted
    /// and it is still there.
    pub(crate) fn restore_last_macro(&mut self) {
        let runtime = &self.core.settings.value.runtime;
        if !runtime.restore_last_macro {
            return;
        }
        let last = sqyre_domain::NameKey::of(&runtime.last_selected_macro);
        if let Some(id) = self.core.library.handle.library().macros().id(&last) {
            self.macros.select_macro(&self.core, id);
        }
    }
}

#[cfg(test)]
mod tests;
