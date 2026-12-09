//! First-start popup: explains each permission this platform needs, then requests them
//! all once the user clicks Continue. Nothing prompts while it is showing.

use eframe::egui;
use sqyre_ui::permissions::IntroItem as Item;

pub(crate) struct PermissionsIntro {
    items: Vec<Item>,
    note: Option<&'static str>,
    state: State,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Showing,
    #[cfg(target_os = "android")]
    Requesting(android::Step),
    Finished,
}

impl PermissionsIntro {
    pub(crate) fn new() -> Self {
        let (items, note) = platform::items();
        Self {
            items,
            note,
            state: State::Showing,
        }
    }

    /// True while the popup still waits for Continue; startup prompts stay deferred.
    pub(crate) fn showing(&self) -> bool {
        self.state == State::Showing
    }

    pub(crate) fn finished(&self) -> bool {
        self.state == State::Finished
    }

    /// Paint the popup and advance any OS requests. Returns `true` on the frame the user
    /// clicked Continue.
    pub(crate) fn show(&mut self, ctx: &egui::Context) -> bool {
        #[cfg(target_os = "android")]
        if let State::Requesting(step) = self.state {
            self.state = match android::advance(step) {
                Some(next) => State::Requesting(next),
                None => State::Finished,
            };
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if self.finished() {
            return false;
        }

        let confirmed =
            sqyre_ui::permissions::show_intro(ctx, &self.items, self.note, !self.showing());
        if confirmed {
            self.state = platform::start();
        }
        confirmed
    }
}

#[cfg(not(target_os = "android"))]
const HOTKEYS_WHY: &str =
    "Sqyre listens for your macro hotkeys and the Esc stop key while other apps are in front.";
#[cfg(any(target_os = "linux", target_os = "windows"))]
const CAPTURE_WHY: &str = "Image search, OCR, and Find Pixel look at the screen to find things.";

#[cfg(target_os = "linux")]
mod platform {
    use super::{Item, State, CAPTURE_WHY, HOTKEYS_WHY};

    pub(super) fn items() -> (Vec<Item>, Option<&'static str>) {
        if !sqyre_ports::shared_capturer_open_may_block() {
            return (
                vec![
                    Item {
                        title: "Global hotkeys",
                        why: HOTKEYS_WHY,
                        copy_command: None,
                    },
                    Item {
                        title: "Screen capture",
                        why: CAPTURE_WHY,
                        copy_command: None,
                    },
                ],
                Some("Your desktop does not ask for these, so no prompts will appear."),
            );
        }
        let mut items = vec![
            Item {
                title: "Screen sharing",
                why: "Your desktop asks which screens Sqyre may see. Image search, OCR, and Find Pixel need every screen.",
                copy_command: None,
            },
            Item {
                title: "Remote interaction",
                why: "In the same dialog, turn on Allow Remote Interaction so macros can click and type.",
                copy_command: None,
            },
            Item {
                title: "Global shortcuts",
                why: "Your desktop may ask to register the keys that start macros.",
                copy_command: None,
            },
        ];
        if !sqyre_hotkeys::linux_can_open_evdev() {
            items.push(Item {
                title: "Input devices",
                why: "Hotkeys while other apps are focused need read access to keyboards. Run this, then log out and back in:",
                copy_command: Some("sudo usermod -aG input $USER"),
            });
        }
        (items, None)
    }

    /// The deferred portal probe and hotkey start resume once the popup is gone.
    pub(super) fn start() -> State {
        State::Finished
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::{Item, State, CAPTURE_WHY, HOTKEYS_WHY};

    pub(super) fn items() -> (Vec<Item>, Option<&'static str>) {
        (
            vec![
                Item {
                    title: "Global hotkeys",
                    why: HOTKEYS_WHY,
                    copy_command: None,
                },
                Item {
                    title: "Screen capture",
                    why: CAPTURE_WHY,
                    copy_command: None,
                },
            ],
            Some(
                "Windows does not ask for these. Apps running as administrator only receive Sqyre's clicks and hotkeys when Sqyre runs as administrator too.",
            ),
        )
    }

    pub(super) fn start() -> State {
        State::Finished
    }
}

#[cfg(target_os = "android")]
mod platform {
    use super::{android, Item, State};

    pub(super) fn items() -> (Vec<Item>, Option<&'static str>) {
        (
            vec![
                Item {
                    title: "Notifications",
                    why: "Shows Stop and Continue for a running macro.",
                    copy_command: None,
                },
                Item {
                    title: "Screen recording",
                    why: "Lets image search, OCR, Find Pixel, and previews see the screen. Android asks again each time Sqyre starts.",
                    copy_command: None,
                },
                Item {
                    title: "Accessibility service",
                    why: "Lets macros tap, swipe, and type. Turn on Sqyre in the settings page that opens.",
                    copy_command: None,
                },
            ],
            None,
        )
    }

    pub(super) fn start() -> State {
        android::start()
    }
}

#[cfg(target_os = "android")]
mod android {
    use super::State;
    use sqyre_android::{bridge, frames, Projection};

    /// Prompts run one at a time; each waits for the previous dialog to close.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) enum Step {
        Notifications,
        Projection,
    }

    pub(super) fn start() -> State {
        if let Err(e) = bridge::request_notifications() {
            sqyre_ui::host::log::warn(format_args!("permissions intro: notifications: {e}"));
        }
        State::Requesting(Step::Notifications)
    }

    /// Next step once `step`'s dialog closed, `None` when every prompt has been shown.
    pub(super) fn advance(step: Step) -> Option<Step> {
        match step {
            Step::Notifications => {
                if bridge::notifications_prompt_open() {
                    return Some(step);
                }
                frames().rearm();
                match bridge::request_projection() {
                    Ok(()) => Some(Step::Projection),
                    Err(e) => {
                        sqyre_ui::host::log::warn(format_args!(
                            "permissions intro: screen recording: {e}"
                        ));
                        open_accessibility();
                        None
                    }
                }
            }
            Step::Projection => {
                if frames().projection() == Projection::NotStarted {
                    return Some(step);
                }
                open_accessibility();
                None
            }
        }
    }

    fn open_accessibility() {
        let result = match bridge::accessibility_enabled() {
            Ok(true) => Ok(()),
            Ok(false) | Err(_) => bridge::open_accessibility_settings(),
        };
        if let Err(e) = result {
            sqyre_ui::host::log::warn(format_args!("permissions intro: accessibility: {e}"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starts_showing_with_items() {
        let intro = PermissionsIntro::new();
        assert!(intro.showing());
        assert!(!intro.finished());
        assert!(!intro.items.is_empty());
    }

    #[test]
    fn continue_leaves_showing_state() {
        use egui::{Key, Modifiers};
        let ctx = egui::Context::default();
        let mut intro = PermissionsIntro::new();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let mut confirmed = false;
        ctx.run_ui(input, |ui| confirmed = intro.show(ui.ctx()))
            .drop_without_applying_deltas();
        assert!(confirmed);
        assert!(!intro.showing());
        #[cfg(not(target_os = "android"))]
        assert!(intro.finished());
    }
}
