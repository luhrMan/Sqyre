//! Near-cursor menu when multiple macros share a hotkey chord.

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_hotkeys::ChordKey;
use sqyre_ui::hotkey_chooser::ChooserMenu;
use std::sync::atomic::Ordering;

#[derive(Debug, Clone)]
pub(crate) struct HotkeyChooserState {
    /// Chord being chosen; repeat fires of it are dropped while the menu is open.
    pub chord: ChordKey,
    /// Rows, title and placement (painted by egui unless `native`).
    pub menu: ChooserMenu,
    /// True when the native X11 host owns the menu (no egui viewport).
    pub native: bool,
}

impl SqyreApp {
    pub(crate) fn open_hotkey_chooser(
        &mut self,
        names: Vec<String>,
        chord: ChordKey,
        ctx: &egui::Context,
    ) {
        let menu = ChooserMenu::near_cursor(ctx, names, chord.0.replace('+', " + "));

        #[cfg(all(
            feature = "native-runtime",
            feature = "overlay-buttons",
            target_os = "linux"
        ))]
        let native = {
            use sqyre_ui::hotkey_chooser::{chooser_title, MENU_OFFSET};
            let ppp = ctx.pixels_per_point().max(0.01);
            let anchor = menu.anchor();
            let phys = sqyre_ports::desktop_cursor_position().unwrap_or_else(|| {
                (
                    (anchor.x * ppp).round() as i32,
                    (anchor.y * ppp).round() as i32,
                )
            });
            let phys = (
                phys.0 + (MENU_OFFSET.x * ppp).round() as i32,
                phys.1 + (MENU_OFFSET.y * ppp).round() as i32,
            );
            self.overlay.macro_overlay.show_hotkey_chooser(
                ctx,
                &self.hotkey.pending_hotkey_macros,
                chooser_title(&menu.chord_label),
                menu.names.clone(),
                phys.0,
                phys.1,
            )
        };
        #[cfg(not(all(
            feature = "native-runtime",
            feature = "overlay-buttons",
            target_os = "linux"
        )))]
        let native = false;

        self.hotkey.hotkey_chooser = Some(HotkeyChooserState {
            chord,
            menu,
            native,
        });
        ctx.request_repaint();
    }

    /// Poll the native X11 chooser host. Returns a macro name to start.
    ///
    /// Called from `App::logic` so a pick lands while the main window is minimized.
    pub(crate) fn poll_native_hotkey_chooser(&mut self, ctx: &egui::Context) -> Option<String> {
        if !self.hotkey.hotkey_chooser.as_ref()?.native {
            return None;
        }
        #[cfg(all(
            feature = "native-runtime",
            feature = "overlay-buttons",
            target_os = "linux"
        ))]
        {
            match self.overlay.macro_overlay.take_hotkey_chooser_result() {
                Some(sqyre_overlay::HotkeyChooserResult::Picked(name)) => {
                    self.hotkey.hotkey_chooser = None;
                    Some(name)
                }
                Some(sqyre_overlay::HotkeyChooserResult::Dismissed) => {
                    self.hotkey.hotkey_chooser = None;
                    None
                }
                None => {
                    // Native host owns input; light wake so we keep polling the result.
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    None
                }
            }
        }
        #[cfg(not(all(
            feature = "native-runtime",
            feature = "overlay-buttons",
            target_os = "linux"
        )))]
        {
            let _ = ctx;
            self.hotkey.hotkey_chooser = None;
            None
        }
    }

    /// Dismiss the chooser on a global Esc from the hotkey hook.
    ///
    /// The native chooser never has keyboard focus over native Wayland apps, and
    /// claiming Esc keeps the hook from also stopping macros.
    pub(crate) fn poll_hotkey_chooser_escape(&mut self, ctx: &egui::Context) {
        let open = self.hotkey.hotkey_chooser.is_some();
        sqyre_hotkeys::claim_popup_escape(open);
        if !open {
            return;
        }
        if !sqyre_hotkeys::take_popup_escape() {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
            return;
        }
        #[cfg(all(
            feature = "native-runtime",
            feature = "overlay-buttons",
            target_os = "linux"
        ))]
        if self
            .hotkey
            .hotkey_chooser
            .as_ref()
            .is_some_and(|c| c.native)
        {
            self.overlay.macro_overlay.hide_hotkey_chooser();
            let _ = self.overlay.macro_overlay.take_hotkey_chooser_result();
        }
        self.hotkey.hotkey_chooser = None;
    }

    /// Start a macro picked in the chooser, stopping the current run first.
    pub(crate) fn start_chosen_macro(&mut self, name: String, ctx: &egui::Context) {
        #[cfg(feature = "native-runtime")]
        sqyre_ports::event_log(
            "SQYRE_HOTKEY",
            &[("fire", "chosen"), ("name", name.as_str())],
        );
        // Explicit pick: if a macro is already running, stop it and start this
        // one when the worker clears (silent already-running skips felt broken).
        if self.run_session.state.running.load(Ordering::SeqCst) {
            self.request_stop();
            self.hotkey.start_when_idle = Some(name);
            self.run_session.state.status.set_ok("Stopping…");
        } else {
            self.hotkey.start_when_idle = None;
            self.start_macro_by_name(&name, ctx);
        }
    }

    /// Start a chooser pick deferred by [`Self::start_chosen_macro`] once the run clears.
    pub(crate) fn start_deferred_pick(&mut self, ctx: &egui::Context) {
        if self.run_session.state.running.load(Ordering::SeqCst) {
            return;
        }
        if let Some(name) = self.hotkey.start_when_idle.take() {
            self.start_macro_by_name(&name, ctx);
        }
    }

    /// Paint the egui conflict chooser when open. Returns a macro name to start.
    pub(crate) fn paint_hotkey_chooser(&mut self, ctx: &egui::Context) -> Option<String> {
        let chooser = self.hotkey.hotkey_chooser.as_mut()?;
        if chooser.native {
            return None;
        }
        let out = chooser.menu.show(ctx);
        if out.picked.is_some() || out.dismissed {
            self.hotkey.hotkey_chooser = None;
        }
        out.picked
    }
}
