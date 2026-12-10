//! Every place an action is edited in a tip is one [`ActionEditSession`]:
//! the tree's edit tip, the Add Action defaults tip and the record review
//! tip. The shell asks this module which session owns the right panel's
//! picker, and hands a recorded chord or color to the session that started
//! the recording.

use sqyre_ui::action_tooltip::{ActionEditSession, Recording, TooltipState};
use sqyre_ui::add_action::AddActionPicker;
use sqyre_ui::record::macro_record::MacroRecordUi;
use sqyre_ui::record::target::ChordRecordTarget;

use super::Page;
use crate::app::SqyreApp;

/// Where an action edit session is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditHost {
    /// The macro tree's edit tip.
    TreeTip,
    /// The Add Action picker's defaults edit tip.
    ActionDefaults,
    /// The record review's edit tip (a dialog over any page).
    RecordTip,
}

impl EditHost {
    const ALL: [Self; 3] = [Self::TreeTip, Self::ActionDefaults, Self::RecordTip];

    /// Whether this host's tip shows over `page`.
    fn shows_on(self, page: Page) -> bool {
        match self {
            Self::TreeTip | Self::ActionDefaults => page == Page::MacroPage,
            Self::RecordTip => true,
        }
    }
}

/// The hosts' state, borrowed apart from the rest of the app so a session
/// can be edited while the app's catalog and caches paint it.
pub struct Hosts<'a> {
    pub tree: &'a mut TooltipState,
    pub defaults: &'a mut AddActionPicker,
    pub record: &'a mut MacroRecordUi,
}

/// [`Hosts`] of `app`, as disjoint field borrows.
macro_rules! hosts {
    ($app:expr) => {
        $crate::shell::action_sessions::Hosts {
            tree: &mut $app.tree.tooltip,
            defaults: &mut $app.add_action_picker,
            record: &mut $app.macro_record,
        }
    };
}
pub(crate) use hosts;

impl Hosts<'_> {
    /// The session `host` has open, if any.
    pub fn session(&mut self, host: EditHost) -> Option<&mut ActionEditSession> {
        match host {
            EditHost::TreeTip => self.tree.session_mut(),
            EditHost::ActionDefaults => self.defaults.session_mut(),
            EditHost::RecordTip => self.record.session_mut(),
        }
    }

    /// The session that started `recording` last; the others stop waiting.
    fn take_awaiting(&mut self, recording: Recording) -> Option<&mut ActionEditSession> {
        let latest = EditHost::ALL
            .into_iter()
            .filter_map(|h| Some((h, self.session(h)?.awaits(recording)?)))
            .max_by_key(|&(_, pass)| pass)
            .map(|(h, _)| h)?;
        for host in EditHost::ALL {
            if host != latest {
                if let Some(s) = self.session(host) {
                    s.forget(recording);
                }
            }
        }
        self.session(latest)
    }
}

/// The session whose open field picker takes over `page`'s right panel.
pub fn active_action_session(app: &mut SqyreApp, page: Page) -> Option<EditHost> {
    let mut hosts = hosts!(app);
    EditHost::ALL
        .into_iter()
        .find(|&h| h.shows_on(page) && hosts.session(h).is_some_and(|s| s.picker.is_open()))
}

/// Hand a recorded chord to the session that started the recording. False
/// when no session was waiting for it or its draft did not take it.
pub fn deliver_chord(
    app: &mut SqyreApp,
    chord: Vec<sqyre_domain::Key>,
    target: ChordRecordTarget,
) -> bool {
    hosts!(app)
        .take_awaiting(Recording::Chord)
        .is_some_and(|s| s.take_recorded_chord(chord, target))
}

/// Hand a sampled color (or why sampling failed) to the session that armed
/// the dropper.
#[cfg(feature = "native-runtime")]
pub fn deliver_color(app: &mut SqyreApp, color: Result<String, String>) {
    if let Some(session) = hosts!(app).take_awaiting(Recording::Color) {
        session.take_recorded_color(color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{Action, ActionKind, ActionType, Key};

    fn color(session: Option<&mut ActionEditSession>) -> String {
        match &session.expect("session").draft().kind {
            ActionKind::FindPixel(d) => d.target_color.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    fn chord(session: Option<&mut ActionEditSession>) -> Vec<Key> {
        match &session.expect("session").draft().kind {
            ActionKind::NavigateKey { chord, .. } => chord.clone(),
            other => panic!("unexpected {other:?}"),
        }
    }

    /// The tree tip and the Add Action defaults tip both edit a Find Pixel.
    fn two_find_pixel_sessions() -> SqyreApp {
        let mut app = SqyreApp::for_tests();
        let action = Action::blank(ActionType::FindPixel);
        app.tree.tooltip.open_edit(&action, egui::pos2(10.0, 10.0));
        app.add_action_picker.open();
        app.add_action_picker
            .open_edit(ActionType::FindPixel, egui::pos2(20.0, 20.0));
        app
    }

    #[test]
    fn a_sampled_color_reaches_only_the_session_that_asked() {
        let mut app = two_find_pixel_sessions();
        let before = color(app.tree.tooltip.session_mut());
        app.add_action_picker
            .session_mut()
            .unwrap()
            .start(Recording::Color, 1);

        deliver_color(&mut app, Ok("ab12cd".into()));
        assert_eq!(color(app.add_action_picker.session_mut()), "ab12cd");
        assert_eq!(color(app.tree.tooltip.session_mut()), before);
    }

    #[test]
    fn the_session_that_asked_last_gets_the_color_and_the_other_stops_waiting() {
        let mut app = two_find_pixel_sessions();
        app.add_action_picker
            .session_mut()
            .unwrap()
            .start(Recording::Color, 1);
        app.tree
            .tooltip
            .session_mut()
            .unwrap()
            .start(Recording::Color, 2);

        deliver_color(&mut app, Err("capture worker stopped".into()));
        let tree = app.tree.tooltip.session_mut().unwrap();
        assert_eq!(tree.error.as_deref(), Some("capture worker stopped"));
        let defaults = app.add_action_picker.session_mut().unwrap();
        assert_eq!(defaults.awaits(Recording::Color), None);
        assert_eq!(defaults.error, None);
    }

    #[test]
    fn the_record_review_tip_records_chords() {
        let mut app = SqyreApp::for_tests();
        let nav_key = Action::blank(ActionType::NavigateKey);
        app.tree.tooltip.open_edit(&nav_key, egui::pos2(10.0, 10.0));
        let keys = app.run_session.macro_hotkeys.clone();
        let bridge = app.hotkey.macro_record_bridge.clone();
        assert!(app
            .macro_record
            .open(&keys, &bridge, app.workspace.library.catalog_mut()));
        assert!(bridge.on_escape());
        let ctx = egui::Context::default();
        let _ = app
            .macro_record
            .show(sqyre_ui::record::macro_record::MacroRecordShow {
                ctx: &ctx,
                macro_hotkeys: &keys,
                bridge: &bridge,
                catalog: app.workspace.library.catalog_mut(),
                icons: &mut app.assets.icon_cache,
                previews: &mut app.assets.preview_tooltips,
                chord_record: &mut app.chord_record,
                screen_click: &app.hotkey.screen_click,
                macros: &[],
                thresholds: sqyre_ui::record::macro_record::RecordThresholds::from_settings(
                    app.settings_ui.settings(),
                ),
            });
        let review = app.macro_record.tooltip_mut().expect("reviewing");
        review.open_edit(&nav_key, egui::pos2(30.0, 30.0));
        app.macro_record
            .session_mut()
            .unwrap()
            .start(Recording::Chord, 1);

        assert!(deliver_chord(
            &mut app,
            vec![Key::F2],
            ChordRecordTarget::Inferred
        ));
        assert_eq!(chord(app.macro_record.session_mut()), [Key::F2]);
        assert!(chord(app.tree.tooltip.session_mut()).is_empty());
    }

    /// The toolbar's macro hotkey record is no session's: an open Nav Key
    /// draft does not take it.
    #[test]
    fn a_chord_no_session_started_is_not_applied_to_a_draft() {
        let mut app = SqyreApp::for_tests();
        let nav_key = Action::blank(ActionType::NavigateKey);
        app.tree.tooltip.open_edit(&nav_key, egui::pos2(10.0, 10.0));
        assert!(!deliver_chord(
            &mut app,
            vec![Key::F2],
            ChordRecordTarget::Inferred
        ));
        assert!(chord(app.tree.tooltip.session_mut()).is_empty());
    }
}
