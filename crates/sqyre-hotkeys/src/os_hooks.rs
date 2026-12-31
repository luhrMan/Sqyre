//! The OS hooks feeding the one router.

#[cfg(target_os = "linux")]
use crate::hooks::{session_backend, start_tap, TapHandle};
use crate::tap::HookTap;
#[cfg(target_os = "windows")]
use crate::win_hooks::{session_backend, start_tap, TapHandle};
use crate::TapError;
use parking_lot::Mutex;
use sqyre_bridges::{Bridges, ContinueSource, Fired, HookEvent, Router};
use std::sync::Arc;

/// Which global hook a session uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyBackend {
    /// Windows `WH_KEYBOARD_LL` / `WH_MOUSE_LL`.
    Win32LlHook,
    /// Wayland: `/dev/input` read without a grab.
    Evdev,
    /// X11: the RECORD extension.
    X11Record,
}

impl HotkeyBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Win32LlHook => "win32-llhook",
            Self::Evdev => "evdev",
            Self::X11Record => "x11-record",
        }
    }
}

/// Why the OS hooks did not start, or stopped on their own.
#[derive(Debug, thiserror::Error)]
pub enum HooksError {
    #[error("cannot start the global key hooks")]
    Start(#[source] TapError),
    #[error("the global key hooks stopped")]
    Ended(#[source] TapError),
}

impl HooksError {
    /// This error and every cause under it, on one line.
    pub fn with_causes(&self) -> String {
        let mut message = self.to_string();
        let mut cause = std::error::Error::source(self);
        while let Some(source) = cause {
            message.push_str(&format!(": {source}"));
            cause = source.source();
        }
        message
    }
}

/// What the app does with what the hooks report.
pub struct HookSink {
    /// Runs after every key has reached the bridges, with the stop and macro
    /// chords it fired (often none), and for each shortcut the desktop
    /// delivers.
    pub on_key: Arc<dyn Fn(Fired) + Send + Sync>,
    /// Gets why the watch ended early.
    pub on_end: Arc<dyn Fn(HooksError) + Send + Sync>,
    /// Gets lines for the app's log.
    pub on_note: Arc<dyn Fn(sqyre_domain::LogTag, String) + Send + Sync>,
}

/// The running OS hooks; dropping it stops them.
pub struct OsHooks {
    _tap: TapHandle,
    /// Wayland's desktop shortcuts, over the same bridges.
    #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
    _shortcuts: Option<crate::linux_portal_shortcuts::PortalShortcuts>,
}

/// Where a hook event goes: the router, then whoever acts on a key.
struct Feed {
    router: Mutex<Router>,
    on_key: Arc<dyn Fn(Fired) + Send + Sync>,
}

impl OsHooks {
    /// Route the OS hooks' events over `bridges`, reporting to `sink`.
    pub fn start(bridges: Bridges, sink: HookSink) -> Result<Self, HooksError> {
        let tap = Self::watch(bridges.clone(), Arc::clone(&sink.on_key), sink.on_end)?;
        #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
        let shortcuts = (session_backend() == HotkeyBackend::Evdev).then(|| {
            crate::linux_portal_shortcuts::PortalShortcuts::spawn(
                bridges,
                sink.on_key,
                sink.on_note,
            )
        });
        Ok(Self {
            _tap: tap,
            #[cfg(all(feature = "portal-shortcuts", target_os = "linux"))]
            _shortcuts: shortcuts,
        })
    }

    /// The key and button watch alone.
    fn watch(
        bridges: Bridges,
        on_key: Arc<dyn Fn(Fired) + Send + Sync>,
        on_end: Arc<dyn Fn(HooksError) + Send + Sync>,
    ) -> Result<TapHandle, HooksError> {
        let moves = bridges.clone();
        let pointer = bridges.pointer.clone();
        let feed = Arc::new(Feed {
            router: Mutex::new(Router::new(bridges)),
            on_key,
        });
        let tap = HookTap {
            on_event: Arc::new(move |event| deliver(&feed, event)),
            wants_moves: Arc::new(move || moves.wants_moves()),
            on_end: Arc::new(move |e| {
                pointer.release_all();
                on_end(HooksError::Ended(e));
            }),
        };
        start_tap(tap).map_err(HooksError::Start)
    }

    /// The OS hook [`start`](Self::start) watches in this session.
    pub fn backend() -> HotkeyBackend {
        session_backend()
    }

    /// Start the watch, stop it, and report why they could not watch.
    ///
    /// On Linux the watch opens its devices on its own thread, so starting
    /// alone says nothing about them. It opens them before it first looks
    /// for a stop, and dropping it waits for that thread, so a
    /// failure to open is always in by then.
    pub fn check() -> Result<(), HooksError> {
        let ended = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&ended);
        let tap = Self::watch(
            Bridges::new(ContinueSource::Keys),
            Arc::new(|_| {}),
            Arc::new(move |e| *slot.lock() = Some(e)),
        )?;
        drop(tap);
        let ended = ended.lock().take();
        ended.map_or(Ok(()), Err)
    }
}

/// Route one hook event, then run what it fired with the router released.
fn deliver(feed: &Feed, event: HookEvent) {
    let is_key = matches!(event, HookEvent::Key { .. });
    let effects = feed.router.lock().route(event);
    let fired = effects.run();
    if is_key {
        (feed.on_key)(fired);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_bridges::{Chord, ChordBinding, Stop};
    use sqyre_domain::{EntityName, HotkeyTrigger, Key, MouseButton};

    fn feed(panic_key: Option<Key>) -> (Arc<Feed>, Bridges, Arc<Mutex<Vec<Fired>>>) {
        let bridges = Bridges::new(ContinueSource::Keys);
        bridges.panic_key.set(panic_key);
        let fired = Arc::new(Mutex::new(Vec::new()));
        let sink = Arc::clone(&fired);
        let feed = Arc::new(Feed {
            router: Mutex::new(Router::new(bridges.clone())),
            on_key: Arc::new(move |f| sink.lock().push(f)),
        });
        (feed, bridges, fired)
    }

    fn key(feed: &Feed, key: Key, pressed: bool) {
        deliver(feed, HookEvent::Key { key, pressed });
    }

    #[test]
    fn a_hook_event_fires_a_chord_and_the_panic_key_through_the_router() {
        let (feed, bridges, fired) = feed(Some(Key::F12));
        bridges.chords.set_bindings(vec![ChordBinding {
            macro_: EntityName::new("Farm"),
            chord: Chord::new(&[Key::Ctrl, Key::F1]),
            trigger: HotkeyTrigger::Press,
        }]);
        key(&feed, Key::Ctrl, true);
        key(&feed, Key::F1, true);
        key(&feed, Key::F1, false);
        key(&feed, Key::Ctrl, false);
        key(&feed, Key::F12, true);
        key(&feed, Key::F12, false);
        let fired = fired.lock();
        assert_eq!(fired.len(), 6, "every key is reported: {fired:?}");
        assert_eq!(fired[1].macros, vec![EntityName::new("Farm")]);
        assert_eq!(fired[4].stop, Some(Stop::PanicKey));
        for quiet in [0, 2, 3, 5] {
            assert_eq!(fired[quiet], Fired::default(), "key {quiet}");
        }
        assert!(bridges.stop.is_raised());
    }

    #[test]
    fn a_hooks_error_names_every_cause() {
        let install = crate::HotkeyError::Install("denied".into());
        #[cfg(target_os = "linux")]
        let (tap, cause) = (TapError::Evdev(install), "the evdev input watch failed");
        #[cfg(target_os = "windows")]
        let (tap, cause) = (TapError::Install(install), "cannot install the hooks");
        assert_eq!(
            HooksError::Ended(tap).with_causes(),
            format!("the global key hooks stopped: {cause}: denied")
        );
    }

    #[test]
    fn a_held_ctrl_alt_shift_esc_is_the_failsafe() {
        let (feed, bridges, fired) = feed(None);
        for k in [Key::Ctrl, Key::Alt, Key::Shift, Key::Esc] {
            key(&feed, k, true);
        }
        assert_eq!(
            fired.lock().last().and_then(|f| f.stop),
            Some(Stop::Failsafe)
        );
        assert!(bridges.stop.is_raised());
    }

    #[test]
    fn buttons_and_moves_fire_nothing_and_moves_are_unwanted_until_a_bridge_asks() {
        let (feed, bridges, fired) = feed(Some(Key::F12));
        deliver(
            &feed,
            HookEvent::Button {
                button: MouseButton::Left,
                pressed: true,
                at: Some((3, 4)),
            },
        );
        deliver(&feed, HookEvent::Move { x: 1, y: 2 });
        assert!(fired.lock().is_empty());
        assert!(!bridges.wants_moves());
    }
}
