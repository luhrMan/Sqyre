//! What starting Sqyre asks and sets (`shell.md`, Starting): the
//! first-start permissions prompt, and starting at login.

use sqyre_domain::LogType;
use sqyre_persist::Settings;

use crate::core::Core;
use crate::settings::basic_path;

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
        #[cfg(target_os = "linux")]
        let appimage = sqyre_update::appimage_path();
        #[cfg(not(target_os = "linux"))]
        let appimage = None;
        sqyre_ui::set_autostart(sqyre_domain::APP_ID, "Sqyre", appimage, on)
    }
}

/// The first-start prompt, and starting at login.
#[derive(Default)]
pub(crate) struct Startup {
    /// What the first-start prompt says, until it is answered.
    intro: Option<Vec<IntroItem>>,
    /// What starting at login was last set to.
    login_item: bool,
}

impl Startup {
    /// Say what Sqyre needs, unless an earlier start did. Whether that
    /// prompt opens.
    pub(crate) fn ask_intro(&mut self, settings: &Settings) -> bool {
        let asks = !settings.runtime.permissions_intro_done;
        if asks {
            self.intro = Some(intro_items());
        }
        asks
    }

    /// The first-start prompt, while it is open.
    pub(crate) fn intro(&self) -> Option<&[IntroItem]> {
        self.intro.as_deref()
    }

    /// The first-start prompt was answered. Whether it was open.
    pub(crate) fn finish_intro(&mut self, settings: &mut Settings) -> bool {
        let answered = self.intro.take().is_some();
        if answered {
            settings.runtime.permissions_intro_done = true;
        }
        answered
    }

    /// Follow the setting that says whether Sqyre starts at login.
    pub(crate) fn follow_settings(&mut self, core: &mut Core) {
        let on = core.settings.value.data.launch_on_login;
        if on != self.login_item {
            self.set_login_item(core, on);
        }
    }

    fn set_login_item(&mut self, core: &mut Core, on: bool) {
        self.login_item = on;
        let scope = basic_path("launch_on_login");
        core.report.forget(&scope);
        if let Err(error) = core.platform.adapters.login_item.set(on) {
            // The setting says what is so.
            core.settings.value.data.launch_on_login = !on;
            self.login_item = !on;
            let what = if on { "start" } else { "stop starting" };
            let problem = format!("Sqyre could not {what} at login: {error}");
            sqyre_ports::diag::note(LogType::Application.failed(), &problem);
            core.report.error(scope, problem);
        }
    }
}

#[cfg(test)]
mod tests;
