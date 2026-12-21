//! Wayland macro chords through `org.freedesktop.portal.GlobalShortcuts`.
//!
//! BindShortcuts makes GNOME / KDE show their own "add shortcuts" dialog; the
//! compositor then owns those keys (the user can rebind them) and reports
//! Activated / Deactivated. ConfigureShortcuts (portal v2) reopens that editor.
//! Chords the desktop did not accept stay on the evdev matcher.

use crate::macro_hotkeys::{MacroHotkeyBinding, MacroHotkeyBridge, ShortcutEdge};
use crate::system_shortcuts::SystemShortcutsStatus;
use ashpd::desktop::global_shortcuts::{
    BindShortcutsOptions, ConfigureShortcutsOptions, GlobalShortcuts, NewShortcut,
};
use ashpd::desktop::{ResponseError, Session};
use futures_util::{stream, StreamExt};
use parking_lot::Mutex;
use sqyre_next_domain::Key;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Same id as `sqyre-app` / `sqyre-capture` (`com.sqyre.app.desktop`).
const PORTAL_APP_ID: &str = "com.sqyre.app";
const TICK: Duration = Duration::from_millis(250);
/// Bindings must stay unchanged this long before the session is rebound.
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

/// `Ok` when this connection is associated with [`PORTAL_APP_ID`].
///
/// "Already associated" means an earlier call (startup) won. Any other failure
/// must not be followed by `GlobalShortcuts::new` — that call would cache an
/// empty host id for every later portal request, including macro permissions.
async fn register_host_app() -> Result<(), crate::HotkeyError> {
    const ATTEMPTS: u32 = 8;
    for attempt in 0..ATTEMPTS {
        let app_id = PORTAL_APP_ID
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

/// Start the portal backend (replaces any previous run).
pub(crate) fn spawn(
    bridge: MacroHotkeyBridge,
    on_fire: Arc<dyn Fn(String) + Send + Sync>,
    on_warn: Arc<dyn Fn(String) + Send + Sync>,
) {
    let run = Run(RUN.fetch_add(1, Ordering::SeqCst) + 1);
    let on_warn_spawn = Arc::clone(&on_warn);
    let spawned = std::thread::Builder::new()
        .name("sqyre-shortcuts".into())
        .spawn(move || pollster::block_on(run.main(&bridge, &*on_fire, &*on_warn_spawn)));
    if let Err(e) = spawned {
        (on_warn)(format!("sqyre-hotkeys: portal shortcuts thread: {e}"));
    }
}

/// Stop the backend and hand every chord back to the evdev matcher.
pub(crate) fn stop(bridge: &MacroHotkeyBridge) {
    RUN.fetch_add(1, Ordering::SeqCst);
    bridge.set_system_owned(HashSet::new());
    *STATUS.lock() = SystemShortcutsStatus::Unavailable;
    CONFIGURABLE.store(false, Ordering::SeqCst);
}

/// What the portal sees of a binding; trigger mode only matters when firing.
type BindKey = Vec<(String, Vec<Key>)>;

fn bind_key(bindings: &[MacroHotkeyBinding]) -> BindKey {
    bindings
        .iter()
        .map(|b| (b.macro_name.clone(), b.chord.clone()))
        .collect()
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

    fn set_owned(self, bridge: &MacroHotkeyBridge, owned: HashSet<String>) {
        if self.alive() {
            bridge.set_system_owned(owned);
        }
    }

    async fn main(
        self,
        bridge: &MacroHotkeyBridge,
        on_fire: &dyn Fn(String),
        on_warn: &dyn Fn(String),
    ) {
        // Register must be the first method on the shared portal connection.
        // A failed register does not cache an id; the next method (here,
        // GlobalShortcuts) would cache an empty one and the macro permission
        // dialog stays "unknown application".
        if let Err(e) = register_host_app().await {
            on_warn(format!(
                "sqyre-hotkeys: portal app id not registered ({e}); using evdev"
            ));
            return;
        }
        let proxy = match GlobalShortcuts::new().await {
            Ok(proxy) => proxy,
            Err(e) => {
                on_warn(format!(
                    "sqyre-hotkeys: GlobalShortcuts portal unavailable ({e}); using evdev"
                ));
                return;
            }
        };
        let version = proxy.get_property::<u32>("version").await.unwrap_or(1);
        if self.alive() {
            CONFIGURABLE.store(version >= 2, Ordering::SeqCst);
        }

        let mut declined: Option<BindKey> = None;
        while self.alive() {
            let bindings = bridge.bindings();
            let key = bind_key(&bindings);
            let reask = OPEN_REQUESTED.swap(false, Ordering::SeqCst);
            if bindings.is_empty() || (declined.as_ref() == Some(&key) && !reask) {
                if bindings.is_empty() {
                    self.set_owned(bridge, HashSet::new());
                    self.set_status(SystemShortcutsStatus::Active { bound: 0 });
                }
                async_io::Timer::after(TICK).await;
                continue;
            }
            match self
                .bind_and_listen(&proxy, bridge, on_fire, on_warn, &bindings)
                .await
            {
                Ok(Outcome::Rebind) => declined = None,
                Ok(Outcome::Declined) => {
                    self.set_owned(bridge, HashSet::new());
                    self.set_status(SystemShortcutsStatus::Declined);
                    declined = Some(key);
                }
                Err(e) => {
                    on_warn(format!(
                        "sqyre-hotkeys: GlobalShortcuts failed ({e}); using evdev"
                    ));
                    self.set_owned(bridge, HashSet::new());
                    self.set_status(SystemShortcutsStatus::Failed(e.to_string()));
                    return;
                }
            }
        }
    }

    async fn bind_and_listen(
        self,
        proxy: &GlobalShortcuts,
        bridge: &MacroHotkeyBridge,
        on_fire: &dyn Fn(String),
        on_warn: &dyn Fn(String),
        bindings: &[MacroHotkeyBinding],
    ) -> Result<Outcome, ashpd::Error> {
        let activated = proxy.receive_activated().await?;
        let deactivated = proxy.receive_deactivated().await?;
        let session = proxy
            .create_session(ashpd::desktop::CreateSessionOptions::default())
            .await?;
        let shortcuts: Vec<NewShortcut> = bindings
            .iter()
            .map(|b| {
                NewShortcut::new(&b.macro_name, format!("Run macro “{}”", b.macro_name))
                    .preferred_trigger(xdg_trigger(&b.chord).as_deref())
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
        let owned: HashSet<String> = bound
            .shortcuts()
            .iter()
            .map(|s| s.id().to_string())
            .collect();
        on_warn(format!(
            "sqyre-hotkeys: GlobalShortcuts bound {}/{} macro hotkeys",
            owned.len(),
            bindings.len()
        ));
        self.set_status(SystemShortcutsStatus::Active { bound: owned.len() });
        self.set_owned(bridge, owned);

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
        let bound_key = bind_key(bindings);
        let mut changed_since: Option<Instant> = None;
        let outcome = loop {
            let Some(event) = events.next().await else {
                break Outcome::Rebind;
            };
            match event {
                Event::Edge(id, edge) => bridge.on_system_shortcut(&id, edge, on_fire),
                Event::Tick => {
                    if !self.alive() {
                        break Outcome::Rebind;
                    }
                    if OPEN_REQUESTED.swap(false, Ordering::SeqCst) {
                        if !system_shortcuts_configurable() {
                            break Outcome::Rebind;
                        }
                        if let Err(e) = configure(proxy, &session).await {
                            on_warn(format!("sqyre-hotkeys: ConfigureShortcuts failed ({e})"));
                        }
                    }
                    if bind_key(&bridge.bindings()) == bound_key {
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
fn xdg_trigger(chord: &[Key]) -> Option<String> {
    let mut mods: Vec<&str> = Vec::new();
    let mut key: Option<&str> = None;
    for &k in chord {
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
        if key.replace(xkb_keysym(k)).is_some() {
            return None;
        }
    }
    mods.sort_by_key(|m| ["CTRL", "ALT", "SHIFT", "LOGO"].iter().position(|o| o == m));
    mods.push(key?);
    Some(mods.join("+"))
}

/// The xkb keysym name of `key`.
fn xkb_keysym(key: Key) -> &'static str {
    match key {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chord(keys: &[&str]) -> Vec<Key> {
        keys.iter()
            .map(|k| Key::try_parse(k).expect("known key"))
            .collect()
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
    }
}
