//! OS input: native key codes and native mouse and text input, arboard on desktop,
//! accessibility gestures on Android.

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod desktop;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod held;
#[cfg(target_os = "linux")]
mod linux;
mod os;
mod plan;
#[cfg(target_os = "windows")]
mod win;

#[cfg(target_os = "linux")]
use linux as platform;
#[cfg(target_os = "windows")]
use win as platform;

#[cfg(target_os = "android")]
pub use android::{
    prepare_for_automation, release_held_inputs, settle_for_automation, OsAutomation,
};
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use desktop::release_held_inputs;
pub use os::{OsHeldInputs, OsInput};
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use platform::{prepare_for_automation, settle_for_automation, OsAutomation};
