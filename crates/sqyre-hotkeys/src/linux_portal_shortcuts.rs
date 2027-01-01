//! Desktop shortcuts through `org.freedesktop.portal.GlobalShortcuts` (Wayland).
//!
//! BindShortcuts makes GNOME / KDE show their own "add shortcuts" dialog; the
//! compositor then owns those keys (the user can rebind them) and reports
//! Activated / Deactivated. ConfigureShortcuts (portal v2) reopens that editor.
//! Chords the desktop did not accept stay with the hook. What is offered, and
//! what a delivered shortcut does, is `sqyre_bridges`' to decide.

use crate::system_shortcuts::SystemShortcutsStatus;
use ashpd::desktop::global_shortcuts::{
    BindShortcutsOptions, ConfigureShortcutsOptions, GlobalShortcuts, NewShortcut,
};
use ashpd::desktop::{ResponseError, Session};
use futures_util::{stream, StreamExt};
use parking_lot::Mutex;
use sqyre_bridges::{
    is_macro_offer, shortcut_offers, Bridges, Chord, DesktopShortcuts, Fired, ShortcutEdge,
    ShortcutOffer,
};
use sqyre_domain::{Key, LogTag, LogType, APP_ID};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(250);
/// The offers must stay unchanged this long before the desktop is asked, so
/// an edit, or the app still loading, does not show its dialog twice.
const REBIND_QUIET: Duration = Duration::from_millis(750);

static STATUS: Mutex<SystemShortcutsStatus> = Mutex::new(SystemShortcutsStatus::Unavailable);
static CONFIGURABLE: AtomicBool = AtomicBool::new(false);
static OPEN_REQUESTED: AtomicBool = AtomicBool::new(false);
/// Current backend run; older threads stop writing once this moves on.
static RUN: AtomicU64 = AtomicU64::new(0);

pub fn system_shortcuts_status() -> SystemShortcutsStatus {
    STATUS.lock().clone()
}

pub fn system_shortcuts_configurable() -> bool {
    CONFIGURABLE.load(Ordering::SeqCst)
}

pub fn open_system_shortcuts() {
    OPEN_REQUESTED.store(true, Ordering::SeqCst);
}

/// `Ok` when this connection is associated with [`APP_ID`].
///
/// "Already associated" means an earlier call (startup) won. Any other failure
/// must not be followed by `GlobalShortcuts::new` — that call would cache an
/// empty host id for every later portal request, including macro permissions.
async fn register_host_app() -> Result<(), crate::HotkeyError> {
    const ATTEMPTS: u32 = 8;
    for attempt in 0..ATTEMPTS {
        let app_id = APP_ID
            .parse::<ashpd::AppID>()
            .map_err(|e| crate::HotkeyError::Install(e.to_string()))?;
        match ashpd::register_host_app(app_id).await {
            Ok(()) => return Ok(()),
            Err(e) => {
                let msg = e.to_string();
                let lower = msg.to_ascii_lowercase();
                if lower.contains("already associated") {
                    return Ok(());
                }
                let missing = lower.contains("not found") || lower.contains("could not find");
                if missing && attempt + 1 < ATTEMPTS {
                    async_io::Timer::after(Duration::from_millis(50)).await;
                    continue;
                }
                return Err(crate::HotkeyError::Install(msg));
            }
        }
    }
    Err(crate::HotkeyError::Install(
        "portal register gave up".into(),
    ))
}

/// The running portal backend; dropping it hands every chord back to the hook.
pub(crate) struct PortalShortcuts {
    bridges: Bridges,
}

impl PortalShortcuts {
    /// Start the backend (replaces any previous run). `on_fire` gets what
    /// each delivered shortcut did, and `on_note` lines for the log.
    pub(crate) fn spawn(
        bridges: Bridges,
        on_fire: Arc<dyn Fn(Fired) + Send + Sync>,
        on_note: Arc<dyn Fn(LogTag, String) + Send + Sync>,
    ) -> Self {
        let note = Arc::clone(&on_note);
        let run = Run(RUN.fetch_add(1, Ordering::SeqCst) + 1);
        let shared = bridges.clone();
        let spawned = std::thread::Builder::new()
            .name("sqyre-shortcuts".into())
            .spawn(move || pollster::block_on(run.main(&shared, &*on_fire, &*note)));
        if let Err(e) = spawned {
            on_note(
                LogType::Hotkeys.failed(),
                format!("shortcuts: portal thread: {e}"),
            );
        }
        Self { bridges }
    }
}

impl Drop for PortalShortcuts {
    fn drop(&mut self) {
        RUN.fetch_add(1, Ordering::SeqCst);
        DesktopShortcuts::new(self.bridges.clone()).set_owned([]);
        *STATUS.lock() = SystemShortcutsStatus::Unavailable;
        CONFIGURABLE.store(false, Ordering::SeqCst);
    }
}

enum Outcome {
    Rebind,
    Declined,
}

enum Event {
    Edge(String, ShortcutEdge),
    Tick,
}

#[derive(Clone, Copy)]
struct Run(u64);

impl Run {
    fn alive(self) -> bool {
        RUN.load(Ordering::SeqCst) == self.0
    }

    fn set_status(self, status: SystemShortcutsStatus) {
        if self.alive() {
            *STATUS.lock() = status;
        }
    }

    fn set_owned<'a>(self, desktop: &DesktopShortcuts, ids: impl IntoIterator<Item = &'a str>) {
        if self.alive() {
            desktop.set_owned(ids);
        }
    }

    async fn main(self, bridges: &Bridges, on_fire: &dyn Fn(Fired), note: &dyn Fn(LogTag, String)) {
        // Register must be the first method on the shared portal connection.
        // A failed register does not cache an id; the next method (here,
        // GlobalShortcuts) would cache an empty one and the macro permission
        // dialog stays "unknown application".
        if let Err(e) = register_host_app().await {
            note(
                LogType::Hotkeys.failed(),
                format!("shortcuts: portal app id not registered ({e})"),
            );
            return;
        }
        let proxy = match GlobalShortcuts::new().await {
            Ok(proxy) => proxy,
            Err(e) => {
                note(
                    LogType::Hotkeys.failed(),
                    format!("shortcuts: GlobalShortcuts unavailable ({e})"),
                );
                return;
            }
        };
        let version = proxy.get_property::<u32>("version").await.unwrap_or(1);
        if self.alive() {
            CONFIGURABLE.store(version >= 2, Ordering::SeqCst);
        }
        note(
            LogType::Hotkeys.into(),
            format!("shortcuts: GlobalShortcuts version {version}"),
        );

        let mut desktop = DesktopShortcuts::new(bridges.clone());
        let mut asked = false;
        let mut declined: Option<Vec<ShortcutOffer>> = None;
        while self.alive() {
            let offers = settled_offers(bridges).await;
            let reask = OPEN_REQUESTED.swap(false, Ordering::SeqCst);
            asked |= reask;
            // The desktop may show a dialog, so wait for a reason to ask.
            if !asked && !offers.iter().any(is_macro_offer) {
                self.set_status(SystemShortcutsStatus::Idle);
                async_io::Timer::after(TICK).await;
                continue;
            }
            // From here on stop and record stay offered, macros or not.
            asked = true;
            if declined.as_ref() == Some(&offers) && !reask {
                async_io::Timer::after(TICK).await;
                continue;
            }
            let outcome = self
                .bind_and_listen(&proxy, bridges, &mut desktop, on_fire, note, &offers)
                .await;
            // No session delivers anything now: the hook takes the chords
            // back while the desktop asks again.
            self.set_owned(&desktop, []);
            match outcome {
                Ok(Outcome::Rebind) => declined = None,
                Ok(Outcome::Declined) => {
                    note(
                        LogType::Hotkeys.into(),
                        "shortcuts: the desktop's dialog was dismissed".into(),
                    );
                    self.set_status(SystemShortcutsStatus::Declined);
                    declined = Some(offers);
                }
                Err(e) => {
                    note(
                        LogType::Hotkeys.failed(),
                        format!("shortcuts: GlobalShortcuts failed ({e})"),
                    );
                    self.set_status(SystemShortcutsStatus::Failed(e.to_string()));
                    return;
                }
            }
        }
    }

    async fn bind_and_listen(
        self,
        proxy: &GlobalShortcuts,
        bridges: &Bridges,
        desktop: &mut DesktopShortcuts,
        on_fire: &dyn Fn(Fired),
        note: &dyn Fn(LogTag, String),
        offers: &[ShortcutOffer],
    ) -> Result<Outcome, ashpd::Error> {
        let activated = proxy.receive_activated().await?;
        let deactivated = proxy.receive_deactivated().await?;
        let session = proxy
            .create_session(ashpd::desktop::CreateSessionOptions::default())
            .await?;
        let shortcuts: Vec<NewShortcut> = offers
            .iter()
            .map(|o| {
                NewShortcut::new(&o.id, &o.description)
                    .preferred_trigger(o.chord.as_ref().and_then(xdg_trigger).as_deref())
            })
            .collect();
        self.set_status(SystemShortcutsStatus::Waiting);
        let response = proxy
            .bind_shortcuts(&session, &shortcuts, None, BindShortcutsOptions::default())
            .await?
            .response();
        let bound = match response {
            Ok(bound) => bound,
            Err(ashpd::Error::Response(ResponseError::Cancelled)) => {
                let _ = session.close().await;
                return Ok(Outcome::Declined);
            }
            Err(e) => {
                let _ = session.close().await;
                return Err(e);
            }
        };
        // One listed with no keys was not given any, so it stays with the hook.
        let owned: Vec<&str> = bound
            .shortcuts()
            .iter()
            .filter(|s| !s.trigger_description().is_empty())
            .map(|s| s.id())
            .collect();
        note(
            LogType::Hotkeys.into(),
            format!(
                "shortcuts: the desktop delivers {} of {}",
                owned.len(),
                offers.len()
            ),
        );
        self.set_status(SystemShortcutsStatus::Active { bound: owned.len() });
        self.set_owned(desktop, owned);

        let events = stream::select(
            stream::select(
                activated
                    .map(|a| Event::Edge(a.shortcut_id().to_string(), ShortcutEdge::Activated)),
                deactivated
                    .map(|d| Event::Edge(d.shortcut_id().to_string(), ShortcutEdge::Deactivated)),
            ),
            async_io::Timer::interval(TICK).map(|_| Event::Tick),
        );
        let mut events = std::pin::pin!(events);
        let mut changed_since: Option<Instant> = None;
        let outcome = loop {
            let Some(event) = events.next().await else {
                break Outcome::Rebind;
            };
            match event {
                Event::Edge(id, edge) => on_fire(desktop.on_shortcut(&id, edge)),
                Event::Tick => {
                    if !self.alive() {
                        break Outcome::Rebind;
                    }
                    if OPEN_REQUESTED.swap(false, Ordering::SeqCst) {
                        if !system_shortcuts_configurable() {
                            break Outcome::Rebind;
                        }
                        if let Err(e) = configure(proxy, &session).await {
                            note(
                                LogType::Hotkeys.failed(),
                                format!("shortcuts: ConfigureShortcuts failed ({e})"),
                            );
                        }
                    }
                    if shortcut_offers(bridges) == offers {
                        changed_since = None;
                    } else if changed_since.get_or_insert_with(Instant::now).elapsed()
                        >= REBIND_QUIET
                    {
                        break Outcome::Rebind;
                    }
                }
            }
        };
        let _ = session.close().await;
        Ok(outcome)
    }
}

/// The offers, once unchanged for [`REBIND_QUIET`].
async fn settled_offers(bridges: &Bridges) -> Vec<ShortcutOffer> {
    let mut offers = shortcut_offers(bridges);
    loop {
        async_io::Timer::after(REBIND_QUIET).await;
        let now = shortcut_offers(bridges);
        if now == offers {
            return offers;
        }
        offers = now;
    }
}

async fn configure(
    proxy: &GlobalShortcuts,
    session: &Session<GlobalShortcuts>,
) -> Result<(), ashpd::Error> {
    proxy
        .configure_shortcuts(session, None, ConfigureShortcutsOptions::default())
        .await
}

/// Sqyre chord → XDG "shortcuts" trigger (`CTRL+SHIFT+a`). `None` when the
/// chord has no single non-modifier key; the desktop then asks the user for one.
fn xdg_trigger(chord: &Chord) -> Option<String> {
    let mut mods: Vec<&str> = Vec::new();
    let mut key: Option<&str> = None;
    for &k in chord.keys() {
        let modifier = match k {
            Key::Ctrl | Key::RCtrl => Some("CTRL"),
            Key::Alt | Key::RAlt => Some("ALT"),
            Key::Shift | Key::RShift => Some("SHIFT"),
            Key::Cmd | Key::RCmd => Some("LOGO"),
            _ => None,
        };
        if let Some(m) = modifier {
            if !mods.contains(&m) {
                mods.push(m);
            }
            continue;
        }
        if key.replace(xkb_keysym(k)?).is_some() {
            return None;
        }
    }
    mods.sort_by_key(|m| ["CTRL", "ALT", "SHIFT", "LOGO"].iter().position(|o| o == m));
    mods.push(key?);
    Some(mods.join("+"))
}

/// The xkb keysym name of `key`. Side buttons have none: the desktop
/// cannot deliver them, so the hook keeps those hotkeys.
fn xkb_keysym(key: Key) -> Option<&'static str> {
    Some(match key {
        Key::Esc => "Escape",
        Key::Ctrl => "Control_L",
        Key::RCtrl => "Control_R",
        Key::Shift => "Shift_L",
        Key::RShift => "Shift_R",
        Key::Alt => "Alt_L",
        Key::RAlt => "Alt_R",
        Key::Cmd => "Super_L",
        Key::RCmd => "Super_R",
        Key::Space => "space",
        Key::Enter => "Return",
        Key::Tab => "Tab",
        Key::Backspace => "BackSpace",
        Key::Delete => "Delete",
        Key::Up => "Up",
        Key::Down => "Down",
        Key::Left => "Left",
        Key::Right => "Right",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "Page_Up",
        Key::PageDown => "Page_Down",
        Key::Insert => "Insert",
        Key::CapsLock => "Caps_Lock",
        Key::NumLock => "Num_Lock",
        Key::ScrollLock => "Scroll_Lock",
        Key::PrintScreen => "Print",
        Key::Pause => "Pause",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::A
        | Key::B
        | Key::C
        | Key::D
        | Key::E
        | Key::F
        | Key::G
        | Key::H
        | Key::I
        | Key::J
        | Key::K
        | Key::L
        | Key::M
        | Key::N
        | Key::O
        | Key::P
        | Key::Q
        | Key::R
        | Key::S
        | Key::T
        | Key::U
        | Key::V
        | Key::W
        | Key::X
        | Key::Y
        | Key::Z
        | Key::D0
        | Key::D1
        | Key::D2
        | Key::D3
        | Key::D4
        | Key::D5
        | Key::D6
        | Key::D7
        | Key::D8
        | Key::D9 => key.as_str(),
        Key::Minus => "minus",
        Key::Equal => "equal",
        Key::LeftBracket => "bracketleft",
        Key::RightBracket => "bracketright",
        Key::Semicolon => "semicolon",
        Key::Quote => "apostrophe",
        Key::Grave => "grave",
        Key::Backslash => "backslash",
        Key::IntlBackslash => "less",
        Key::Comma => "comma",
        Key::Period => "period",
        Key::Slash => "slash",
        Key::Num0 => "KP_0",
        Key::Num1 => "KP_1",
        Key::Num2 => "KP_2",
        Key::Num3 => "KP_3",
        Key::Num4 => "KP_4",
        Key::Num5 => "KP_5",
        Key::Num6 => "KP_6",
        Key::Num7 => "KP_7",
        Key::Num8 => "KP_8",
        Key::Num9 => "KP_9",
        Key::NumEnter => "KP_Enter",
        Key::NumPlus => "KP_Add",
        Key::NumMinus => "KP_Subtract",
        Key::NumAsterisk => "KP_Multiply",
        Key::NumSlash => "KP_Divide",
        Key::NumPeriod => "KP_Decimal",
        Key::Mouse4 | Key::Mouse5 => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(keys: &[&str]) -> Chord {
        let keys: Vec<Key> = keys
            .iter()
            .map(|k| Key::try_parse(k).expect("known key"))
            .collect();
        Chord::new(&keys)
    }

    #[test]
    fn trigger_orders_modifiers_and_maps_keysyms() {
        assert_eq!(
            xdg_trigger(&chord(&["a", "ctrl", "shift"])).as_deref(),
            Some("CTRL+SHIFT+a")
        );
        assert_eq!(
            xdg_trigger(&chord(&["cmd", "f9"])).as_deref(),
            Some("LOGO+F9")
        );
        assert_eq!(
            xdg_trigger(&chord(&["rshift", "shift", "num_plus"])).as_deref(),
            Some("SHIFT+KP_Add")
        );
        assert_eq!(
            xdg_trigger(&chord(&["ctrl", "minus"])).as_deref(),
            Some("CTRL+minus")
        );
        assert_eq!(xdg_trigger(&chord(&["equal"])).as_deref(), Some("equal"));
        assert_eq!(xdg_trigger(&chord(&["grave"])).as_deref(), Some("grave"));
        assert_eq!(
            xdg_trigger(&chord(&["capslock"])).as_deref(),
            Some("Caps_Lock")
        );
        assert_eq!(
            xdg_trigger(&chord(&["backspace"])).as_deref(),
            Some("BackSpace")
        );
        assert_eq!(xdg_trigger(&chord(&["delete"])).as_deref(), Some("Delete"));
        assert_eq!(xdg_trigger(&chord(&["1"])).as_deref(), Some("1"));
        assert_eq!(xdg_trigger(&chord(&["num1"])).as_deref(), Some("KP_1"));
        assert_ne!(xdg_trigger(&chord(&["1"])), xdg_trigger(&chord(&["num1"])));
    }

    #[test]
    fn trigger_none_without_single_key() {
        assert_eq!(xdg_trigger(&chord(&["ctrl", "shift"])), None);
        assert_eq!(xdg_trigger(&chord(&["a", "b"])), None);
        assert_eq!(xdg_trigger(&chord(&["mouse4"])), None);
        assert_eq!(xdg_trigger(&chord(&["ctrl", "mouse5"])), None);
    }
}
