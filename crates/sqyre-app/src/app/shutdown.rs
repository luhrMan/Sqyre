//! Teardown on exit: save window geometry, stop hotkeys, and drop the slow
//! native hosts one by one with timed diagnostic sites.

use super::SqyreApp;
#[cfg(feature = "native-runtime")]
use crate::{overlay, services};

impl SqyreApp {
    /// Persist the last window size/position/maximized state; `native_options`
    /// restores it on the next launch. While maximized the normal geometry is
    /// left untouched so un-maximizing restores the remembered window.
    #[cfg(feature = "native-runtime")]
    fn save_window_geometry(&mut self) {
        let Some(window) = self.tray.root_window().cloned() else {
            return;
        };
        let settings = self.settings_ui.settings_mut();
        let maximized = window.is_maximized();
        settings.ui.window_maximized = maximized;
        if !maximized {
            let ppp = (window.scale_factor() as f32).max(0.01);
            let size = window.inner_size();
            settings.ui.window_width = size.width as f32 / ppp;
            settings.ui.window_height = size.height as f32 / ppp;
            if let Ok(pos) = window.outer_position() {
                settings.ui.window_pos_x = Some(pos.x as f32 / ppp);
                settings.ui.window_pos_y = Some(pos.y as f32 / ppp);
            }
        }
        self.settings_ui.save_or_warn("window geometry");
    }
}

impl Drop for SqyreApp {
    fn drop(&mut self) {
        #[cfg(feature = "native-runtime")]
        self.save_window_geometry();
        #[cfg(feature = "native-runtime")]
        {
            sqyre_ports::set_process_exiting();
            sqyre_ports::mark_site("app:drop:start");
            // Belt-and-suspenders if close_requested was missed (e.g. tray Quit).
            if let Some(win) = self.tray.root_window() {
                win.set_visible(false);
            }
        }

        sqyre_input::release_held_inputs();
        #[cfg(feature = "native-runtime")]
        let t_hk = web_time::Instant::now();
        self.hotkey.hotkeys.stop();
        #[cfg(feature = "native-runtime")]
        {
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("hotkeys_ms={}", t_hk.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_hotkeys");
        }

        // Tear down known-slow fields before automatic drop order so we get
        // timed sites if quit hangs (tray dbus, X11 outline under XWayland games,
        // portal kick/PipeWire join).
        #[cfg(feature = "native-runtime")]
        {
            let t = web_time::Instant::now();
            self.tray = services::tray::SystemTray::default();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("tray_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_tray");

            let t = web_time::Instant::now();
            self.overlay.macro_overlay = sqyre_overlay::MacroOverlay::new();
            #[cfg(feature = "overlay-buttons")]
            {
                self.overlay.overlay_visibility = sqyre_overlay::OverlayVisibilityPoller::new(
                    crate::overlay::gate_match::match_gate,
                );
            }
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("macro_overlay_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_macro_overlay");

            let t = web_time::Instant::now();
            self.overlay.recording_overlay = sqyre_overlay::RecordingOverlay::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("recording_overlay_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_recording_overlay");

            let t = web_time::Instant::now();
            self.overlay.click_fx_overlay = overlay::click_fx::ClickFxOverlay::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("click_fx_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_click_fx");

            let t = web_time::Instant::now();
            self.assets.preview_tooltips = sqyre_ui::preview_tooltip::PreviewTooltipCache::new();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("preview_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:after_preview");

            let t = web_time::Instant::now();
            sqyre_capture::reset_shared_capturer();
            sqyre_ports::cap_log(
                "APP",
                "drop",
                &format!("capturer_ms={}", t.elapsed().as_millis()),
            );
            sqyre_ports::mark_site("app:drop:done");
        }
    }
}
