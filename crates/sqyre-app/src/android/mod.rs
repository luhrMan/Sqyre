//! Android stand-ins for desktop flows: pick another app and screenshot it
//! when no screen has been saved yet, for previews and point / area grabs.
//! `app_shot` also builds in host tests.

pub(crate) mod app_shot;
#[cfg(target_os = "android")]
pub(crate) mod preview_app_shot;
#[cfg(target_os = "android")]
pub(crate) mod screen_pick;
