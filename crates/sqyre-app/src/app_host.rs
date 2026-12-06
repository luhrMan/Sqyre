//! The app's [`Host`] for `sqyre-ui`: file pickers, feedback sounds, and
//! folder reveal in every build, plus capture-backed services
//! ([`crate::native_host`]) with the native runtime.

use std::path::Path;
use std::sync::Arc;

#[cfg(feature = "native-runtime")]
use sqyre_ports::{
    CaptureError, DesktopRect, MonitorLayout, PreviewCapturer, ScreenCapturer, WindowDirectory,
};
use sqyre_ui::file_pick::PickPurpose;
use sqyre_ui::host::{Host, RevealPathError, SoundCue};

/// Install [`AppHost`] into `sqyre_ui::host`. Call once, first thing at startup.
pub fn install() {
    sqyre_ui::host::install(Arc::new(AppHost::default()));
}

#[derive(Default)]
struct AppHost {
    #[cfg(feature = "native-runtime")]
    native: crate::native_host::NativeHost,
}

impl Host for AppHost {
    fn can_pick_file(&self, purpose: PickPurpose) -> bool {
        crate::file_dialogs::supported(purpose)
    }

    fn pick_file(&self, purpose: PickPurpose, title: &str, start: Option<&Path>) {
        crate::file_dialogs::request(purpose, title, start);
    }

    fn play_sound(&self, cue: SoundCue, volume: f32, custom_file: &str) {
        match cue {
            SoundCue::Add => crate::sound::play_add_sound(volume, custom_file),
            SoundCue::Delete => crate::sound::play_delete_sound(volume, custom_file),
        }
    }

    fn reveal_path(&self, path: &str) -> Result<&'static str, RevealPathError> {
        reveal::reveal_path(path)
    }

    #[cfg(feature = "native-runtime")]
    fn windows(&self) -> &dyn WindowDirectory {
        self.native.windows()
    }

    #[cfg(feature = "native-runtime")]
    fn open_previews(&self) -> Result<Arc<dyn PreviewCapturer>, CaptureError> {
        self.native.open_previews()
    }

    #[cfg(feature = "native-runtime")]
    fn monitors(&self) -> &dyn MonitorLayout {
        self.native.monitors()
    }

    #[cfg(feature = "native-runtime")]
    fn monitor_rects(&self) -> Vec<DesktopRect> {
        self.native.monitor_rects()
    }

    #[cfg(feature = "native-runtime")]
    fn desktop_outlines(&self) -> bool {
        self.native.desktop_outlines()
    }

    #[cfg(feature = "native-runtime")]
    fn no_saved_screen_ui(&self) -> Option<&dyn sqyre_ui::host::NoSavedScreenUi> {
        self.native.no_saved_screen_ui()
    }

    #[cfg(feature = "native-runtime")]
    fn has_capture(&self) -> bool {
        true
    }

    #[cfg(feature = "native-runtime")]
    fn match_engine(&self) -> Option<&dyn sqyre_ui::match_engine::MatchEngine> {
        Some(&crate::match_engine::OsMatchEngine)
    }

    #[cfg(feature = "native-runtime")]
    fn open_capturer(&self) -> Result<Box<dyn ScreenCapturer + Send>, CaptureError> {
        Ok(Box::new(crate::native_capture::open_shared_run()?))
    }

    #[cfg(feature = "native-runtime")]
    fn search_images_changed(&self, dir: &Path) {
        sqyre_vision::invalidate_search_templates_under(dir);
        sqyre_vision::invalidate_search_masks_under(dir);
    }
}

fn detail(e: &dyn std::fmt::Display) -> String {
    sqyre_ui::widgets::status_banner::user_error_detail(e)
}

/// Android's program "path" is a package name: open its App info screen.
#[cfg(target_os = "android")]
mod reveal {
    use super::{detail, RevealPathError};

    pub(super) fn reveal_path(path: &str) -> Result<&'static str, RevealPathError> {
        sqyre_android::bridge::open_app_info(path)
            .map(|()| "Opened app info.")
            .map_err(|e| RevealPathError(format!("Open app info failed: {}", detail(&e))))
    }
}

#[cfg(not(target_os = "android"))]
mod reveal {
    use super::{detail, RevealPathError};

    pub(super) fn reveal_path(path: &str) -> Result<&'static str, RevealPathError> {
        sqyre_persist::reveal_path_in_file_manager(path)
            .map(|()| "Opened folder.")
            .map_err(|e| RevealPathError(format!("Open folder failed: {}", detail(&e))))
    }
}
