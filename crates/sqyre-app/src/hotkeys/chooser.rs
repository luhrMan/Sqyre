//! Near-cursor menu when multiple macros share a hotkey chord.

use crate::app::SqyreApp;
use eframe::egui;
use sqyre_hotkeys::{HotkeyTrigger, MacroHotkeyBinding};
use sqyre_ui::hotkey_chooser::ChooserMenu;
use std::collections::{BTreeMap, HashSet};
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

/// Macros sharing one chord: `(normalized chord, trigger, macro names)`.
pub(crate) type ChordGroup = (String, HotkeyTrigger, Vec<String>);

/// Normalized chord key (`"ctrl+f1"`) + trigger.
pub(crate) type ChordKey = (String, HotkeyTrigger);

fn macro_chord(m: &sqyre_domain::Macro) -> Option<ChordKey> {
    let trigger = HotkeyTrigger::parse(&m.hotkey_trigger);
    let chord = MacroHotkeyBinding::new(m.name.clone(), m.hotkey.clone(), trigger).chord;
    (!chord.is_empty()).then(|| (chord.join("+"), trigger))
}

/// Chord of the macro named `name`, if it has one.
pub(crate) fn chord_of(name: &str, macros: &[sqyre_domain::Macro]) -> Option<ChordKey> {
    macros.iter().find(|m| m.name == name).and_then(macro_chord)
}

/// Group pending macro names by normalized chord + trigger.
/// Returns groups of unique macro names (order preserved within each group).
pub(crate) fn group_pending_by_chord(
    pending: &[String],
    macros: &[sqyre_domain::Macro],
) -> Vec<ChordGroup> {
    let by_name: BTreeMap<&str, &sqyre_domain::Macro> =
        macros.iter().map(|m| (m.name.as_str(), m)).collect();

    // Preserve first-seen chord order from pending.
    let mut order: Vec<ChordKey> = Vec::new();
    let mut groups: BTreeMap<ChordKey, Vec<String>> = BTreeMap::new();

    for name in pending {
        let Some((chord_key, trigger)) = by_name.get(name.as_str()).and_then(|m| macro_chord(m))
        else {
            continue;
        };
        let key = (chord_key.clone(), trigger);
        let entry = groups.entry(key.clone()).or_default();
        if !entry.iter().any(|n| n == name) {
            if entry.is_empty() {
                order.push((chord_key, trigger));
            }
            entry.push(name.clone());
        }
    }

    order
        .into_iter()
        .filter_map(|(chord_key, trigger)| {
            let names = groups.remove(&(chord_key.clone(), trigger))?;
            Some((chord_key, trigger, names))
        })
        .collect()
}

/// Split pending names into hotkey-chord groups vs direct starts.
///
/// Overlay button clicks share the hotkey queue. [`group_pending_by_chord`]
/// skips macros with no chord, so those names (and unknown/case-mismatched
/// names) must still be started by exact name.
pub(crate) fn partition_pending(
    pending: &[String],
    macros: &[sqyre_domain::Macro],
) -> (Vec<ChordGroup>, Vec<String>) {
    let groups = group_pending_by_chord(pending, macros);
    let in_group: HashSet<&str> = groups
        .iter()
        .flat_map(|(_, _, names)| names.iter().map(String::as_str))
        .collect();
    let mut seen = HashSet::new();
    let mut direct = Vec::new();
    for name in pending {
        let n = name.as_str();
        if n.trim().is_empty() || in_group.contains(n) || !seen.insert(n) {
            continue;
        }
        direct.push(name.clone());
    }
    (groups, direct)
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

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::Macro;

    fn m(name: &str, hotkey: &[&str], trigger: &str) -> Macro {
        let mut macro_ = Macro::new(name, 0, Vec::new());
        macro_.hotkey = hotkey.iter().map(|s| (*s).to_string()).collect();
        macro_.hotkey_trigger = trigger.into();
        macro_
    }

    #[test]
    fn groups_same_chord_together() {
        let macros = vec![
            m("A", &["ctrl", "a"], "press"),
            m("B", &["ctrl", "a"], "press"),
            m("C", &["ctrl", "b"], "press"),
        ];
        let pending = vec!["A".into(), "B".into(), "C".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 2);
        let ab = groups
            .iter()
            .find(|(_, _, names)| names.len() == 2)
            .expect("pair");
        assert_eq!(ab.2, vec!["A".to_string(), "B".to_string()]);
        let c = groups
            .iter()
            .find(|(_, _, names)| names.len() == 1)
            .unwrap();
        assert_eq!(c.2, vec!["C".to_string()]);
    }

    #[test]
    fn different_triggers_stay_separate() {
        let macros = vec![m("A", &["f1"], "press"), m("B", &["f1"], "release")];
        let pending = vec!["A".into(), "B".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 2);
    }

    #[test]
    fn dedups_repeated_pending_names() {
        let macros = vec![m("A", &["f1"], "press"), m("B", &["f1"], "press")];
        let pending = vec!["A".into(), "A".into(), "B".into()];
        let groups = group_pending_by_chord(&pending, &macros);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].2, vec!["A".to_string(), "B".to_string()]);
    }

    #[test]
    fn overlay_macros_without_hotkey_start_directly() {
        let macros = vec![
            m("Hot", &["f1"], "press"),
            Macro::new("NoKey", 0, Vec::new()),
        ];
        let pending = vec!["NoKey".into(), "Hot".into(), "NoKey".into()];
        let (groups, direct) = partition_pending(&pending, &macros);
        assert_eq!(direct, vec!["NoKey".to_string()]);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].2, vec!["Hot".to_string()]);
    }

    #[test]
    fn unknown_pending_name_is_direct() {
        let macros = vec![m("Hot", &["f1"], "press")];
        let pending = vec!["Missing".into()];
        let (groups, direct) = partition_pending(&pending, &macros);
        assert!(groups.is_empty());
        assert_eq!(direct, vec!["Missing".to_string()]);
    }
}
