//! GNOME (and other ATK/AT-SPI) window list + focus.
//!
//! Mutter does not advertise `ext-foreign-toplevel-list` or wlr-foreign-toplevel to
//! normal clients. AT-SPI is the session API that still exposes native Wayland apps.

use super::app_resolve::process_from_pid;
use crate::window_match::titles_equal;
use crate::AutomationError;
use crate::{window_matches_process, CaptureError, WindowInfo};
use parking_lot::Mutex;
use sqyre_domain::LogType;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

const A11Y_BUS: &str = "org.a11y.Bus";
/// at-spi-bus-launcher exports this path (lowercase `bus`). D-Bus paths are case-sensitive.
const A11Y_BUS_PATH: &str = "/org/a11y/bus";
const A11Y_BUS_IFACE: &str = "org.a11y.Bus";
const A11Y_STATUS_IFACE: &str = "org.a11y.Status";
const REGISTRY: &str = "org.a11y.atspi.Registry";
const ROOT_PATH: &str = "/org/a11y/atspi/accessible/root";
const REGISTRY_PATH: &str = "/org/a11y/atspi/registry";
const REGISTRY_IFACE: &str = "org.a11y.atspi.Registry";
const ACCESSIBLE: &str = "org.a11y.atspi.Accessible";
const COMPONENT: &str = "org.a11y.atspi.Component";
const DBUS: &str = "org.freedesktop.DBus";
const DBUS_PATH: &str = "/org/freedesktop/DBus";

const STATE_ACTIVE: u32 = 1;
const STATE_DEFUNCT: u32 = 6;
const STATE_FOCUSED: u32 = 12;

// AtspiRole values from atspi-constants.h (stable; GetRoleName is optional).
const ROLE_ALERT: u32 = 2;
const ROLE_DIALOG: u32 = 16;
const ROLE_FILE_CHOOSER: u32 = 19;
const ROLE_FRAME: u32 = 23;
const ROLE_TERMINAL: u32 = 60;
const ROLE_WINDOW: u32 = 69;
const ROLE_APPLICATION: u32 = 75;

struct AtspiRef {
    dest: String,
    path: OwnedObjectPath,
}

pub(crate) fn list_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    let conn = a11y_connection()?;
    register_event_listener(&conn);
    let root = root_ref()?;
    wait_for_children(&conn, &root);
    let kids = children(&conn, &root)?;
    let root_n = kids.len();
    let mut out = Vec::new();
    for app in walk_applications_from(&conn, kids)? {
        out.extend(app);
    }
    sqyre_ports::diag::cap_log(
        LogType::OpenWindows,
        "FOCUS",
        if out.is_empty() { "atspi" } else { "ok" },
        &format!("atspi root_children={root_n} windows={}", out.len()),
    );
    if out.is_empty() && root_n > 0 {
        // Re-fetch for diag only — cheap vs a silent empty list.
        if let Ok(kids) = children(&conn, &root) {
            log_empty_walk(&conn, &kids);
        }
    }
    Ok(out)
}

/// The connection the active-window read is repeated on; opening one is most
/// of what a read costs. The list opens its own, since it registers for events
/// and every app sends those for as long as that connection lives.
static ACTIVE_CONN: Mutex<Option<Connection>> = Mutex::new(None);

pub(crate) fn active_window() -> Result<Option<WindowInfo>, CaptureError> {
    let kept = ACTIVE_CONN.lock().take().filter(|c| !c.is_closed());
    let conn = match kept {
        Some(conn) => conn,
        None => a11y_connection()?,
    };
    let focused = active_on(&conn)?;
    *ACTIVE_CONN.lock() = Some(conn);
    Ok(focused)
}

fn active_on(conn: &Connection) -> Result<Option<WindowInfo>, CaptureError> {
    let mut focused = None;
    for app in children(conn, &root_ref()?)? {
        if !is_application(conn, &app) {
            continue;
        }
        for frame in children(conn, &app)? {
            if !is_window(conn, &frame) {
                continue;
            }
            let states = states_of(conn, &frame);
            if state_bit(&states, STATE_DEFUNCT) {
                continue;
            }
            if state_bit(&states, STATE_FOCUSED) || state_bit(&states, STATE_ACTIVE) {
                focused = window_info(conn, &app, &frame);
                break;
            }
        }
        if focused.is_some() {
            break;
        }
    }
    Ok(focused)
}

pub(crate) fn activate(process_path: &str, window_title: &str) -> Result<bool, AutomationError> {
    let conn = a11y_connection().map_err(|e| AutomationError::Message(e.to_string()))?;
    let root = AtspiRef {
        dest: REGISTRY.into(),
        path: ROOT_PATH
            .try_into()
            .map_err(|e: zbus::zvariant::Error| AutomationError::Message(e.to_string()))?,
    };
    for app in children(&conn, &root).map_err(|e| AutomationError::Message(e.to_string()))? {
        if !is_application(&conn, &app) {
            continue;
        }
        let pid = unix_pid(&conn, &app).unwrap_or(0);
        let app_label = name_of(&conn, &app).unwrap_or_default();
        let (name, path) = identity_with_fallback(pid, &app_label);
        let frames = children(&conn, &app).map_err(|e| AutomationError::Message(e.to_string()))?;
        let targets: Vec<AtspiRef> = if frames.is_empty() {
            vec![app]
        } else {
            frames
                .into_iter()
                .filter(|f| is_window(&conn, f) && !has_state(&conn, f, STATE_DEFUNCT))
                .collect()
        };
        for frame in targets {
            let title = name_of(&conn, &frame).unwrap_or_default();
            let info = WindowInfo {
                title,
                process_name: name.clone(),
                process_path: path.clone(),
                icon: None,
            };
            if !titles_equal(&info.title, window_title) {
                continue;
            }
            if !process_binding_matches(pid, &info, process_path)
                && !app_label.trim().eq_ignore_ascii_case(process_path.trim())
            {
                continue;
            }
            if grab_focus(&conn, &frame).unwrap_or(false) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn process_binding_matches(pid: u32, info: &WindowInfo, process_path: &str) -> bool {
    if window_matches_process(info, process_path) {
        return true;
    }
    let want = process_path.trim();
    if want.is_empty() {
        return true;
    }
    if info.title.trim().eq_ignore_ascii_case(want) {
        return true;
    }
    super::app_resolve::desktop_app_id_for_pid(pid, &info.process_path)
        .is_some_and(|id| id.eq_ignore_ascii_case(want))
}

fn root_ref() -> Result<AtspiRef, CaptureError> {
    Ok(AtspiRef {
        dest: REGISTRY.into(),
        path: ROOT_PATH
            .try_into()
            .map_err(|e: zbus::zvariant::Error| CaptureError::Message(e.to_string()))?,
    })
}

fn walk_applications_from(
    conn: &Connection,
    apps: Vec<AtspiRef>,
) -> Result<Vec<Vec<WindowInfo>>, CaptureError> {
    let mut groups = Vec::new();
    for app in apps {
        if !is_application(conn, &app) || has_state(conn, &app, STATE_DEFUNCT) {
            continue;
        }
        let pid = unix_pid(conn, &app).unwrap_or(0);
        let app_label = name_of(conn, &app).unwrap_or_default();
        let (process_name, process_path) = identity_with_fallback(pid, &app_label);
        let mut windows = Vec::new();
        let frames = children(conn, &app)?;
        for frame in &frames {
            if !is_window(conn, frame) || has_state(conn, frame, STATE_DEFUNCT) {
                continue;
            }
            if let Some(info) =
                window_info_from(pid, process_name.clone(), process_path.clone(), conn, frame)
            {
                windows.push(info);
            }
        }
        if windows.is_empty() {
            if let Some(info) = window_info_from(pid, process_name, process_path, conn, &app) {
                windows.push(info);
            }
        }
        if !windows.is_empty() {
            groups.push(windows);
        }
    }
    Ok(groups)
}

/// When the tree is non-empty but we listed nothing, log a few nodes for diag.
fn log_empty_walk(conn: &Connection, kids: &[AtspiRef]) {
    for (i, app) in kids.iter().take(5).enumerate() {
        let role = role_id(conn, app)
            .map(|r| r.to_string())
            .unwrap_or_else(|e| format!("err:{e}"));
        let name = name_of(conn, app).unwrap_or_else(|e| format!("err:{e}"));
        let frames = children(conn, app).map(|c| c.len()).unwrap_or(0);
        sqyre_ports::diag::note(
            LogType::OpenWindows,
            &format!(
                "atspi: empty walk[{i}] dest={} role={role} name={name:?} frames={frames}",
                app.dest
            ),
        );
    }
}

fn window_info(conn: &Connection, app: &AtspiRef, frame: &AtspiRef) -> Option<WindowInfo> {
    let pid = unix_pid(conn, app).unwrap_or(0);
    let app_label = name_of(conn, app).unwrap_or_default();
    let (process_name, process_path) = identity_with_fallback(pid, &app_label);
    window_info_from(pid, process_name, process_path, conn, frame)
}

/// Prefer `/proc` identity; when Flatpak blocks it, use the AT-SPI application name.
fn identity_with_fallback(pid: u32, app_label: &str) -> (String, String) {
    let (name, path) = process_from_pid(pid);
    if !path.is_empty() {
        return (name, path);
    }
    let label = app_label.trim();
    if label.is_empty() {
        return (name, path);
    }
    // `net.lutris.Lutris`-style labels are already stable app ids.
    let name = if name.is_empty() {
        label.to_string()
    } else {
        name
    };
    (name, label.to_string())
}

fn window_info_from(
    pid: u32,
    process_name: String,
    process_path: String,
    conn: &Connection,
    node: &AtspiRef,
) -> Option<WindowInfo> {
    let title = name_of(conn, node).unwrap_or_default();
    if title.trim().is_empty() {
        return None;
    }
    let icon = super::app_resolve::desktop_icon_for_pid(pid, &process_path)
        .or_else(|| super::app_resolve::desktop_icon_for_app_id(&process_path));
    Some(WindowInfo {
        title,
        process_name,
        process_path,
        icon,
    })
}

fn is_application(conn: &Connection, node: &AtspiRef) -> bool {
    match role_id(conn, node) {
        Ok(role) => role == ROLE_APPLICATION,
        Err(_) => is_application_role_name(&role_name(conn, node).unwrap_or_default()),
    }
}

fn is_window(conn: &Connection, node: &AtspiRef) -> bool {
    match role_id(conn, node) {
        Ok(role) => is_window_role_id(role),
        Err(_) => is_window_role_name(&role_name(conn, node).unwrap_or_default()),
    }
}

fn is_window_role_id(role: u32) -> bool {
    matches!(
        role,
        ROLE_FRAME | ROLE_WINDOW | ROLE_DIALOG | ROLE_TERMINAL | ROLE_ALERT | ROLE_FILE_CHOOSER
    )
}

fn is_window_role_name(role: &str) -> bool {
    matches!(
        role.to_ascii_lowercase().as_str(),
        "frame" | "window" | "terminal" | "dialog" | "file chooser" | "alert"
    )
}

fn is_application_role_name(role: &str) -> bool {
    role.eq_ignore_ascii_case("application")
}

fn a11y_connection() -> Result<Connection, CaptureError> {
    let session =
        Connection::session().map_err(|e| CaptureError::Message(format!("session bus: {e}")))?;
    enable_toolkit_a11y(&session);
    let address = resolve_a11y_address(&session)?;
    zbus::blocking::connection::Builder::address(address.as_str())
        .map_err(|e| CaptureError::Message(format!("a11y address: {e}")))?
        .build()
        .map_err(|e| CaptureError::Message(format!("a11y connect: {e}")))
}

/// Resolve the AT-SPI bus the same way libatspi does, with a Flatpak caveat.
///
/// Flatpak always injects a **filtered** a11y proxy via `AT_SPI_BUS_ADDRESS`
/// (`unix:path=/run/flatpak/at-spi-bus`). That proxy is enough for an app to
/// *export* its own tree, but it blocks browsing other apps — which GNOME
/// Wayland needs because Mutter does not advertise foreign-toplevel.
/// Prefer the host `$XDG_RUNTIME_DIR/at-spi/bus` when visible (Flatpak:
/// `--filesystem=xdg-run/at-spi`).
fn resolve_a11y_address(session: &Connection) -> Result<String, CaptureError> {
    let env_addr = std::env::var("AT_SPI_BUS_ADDRESS")
        .ok()
        .filter(|a| !a.is_empty());
    if let Some(addr) = env_addr
        .as_ref()
        .filter(|a| !is_flatpak_filtered_a11y_bus(a))
    {
        return Ok(addr.clone());
    }
    if let Some(addr) = host_a11y_bus_address() {
        return Ok(addr);
    }
    if let Some(addr) = env_addr {
        return Ok(addr);
    }
    let proxy = Proxy::new(session, A11Y_BUS, A11Y_BUS_PATH, A11Y_BUS_IFACE)
        .map_err(|e| CaptureError::Message(format!("a11y bus proxy: {e}")))?;
    proxy
        .call("GetAddress", &())
        .map_err(|e| CaptureError::Message(format!("GetAddress: {e}")))
}

fn is_flatpak_filtered_a11y_bus(addr: &str) -> bool {
    addr.contains("/run/flatpak/at-spi-bus")
}

fn host_a11y_bus_address() -> Option<String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    let path = std::path::Path::new(&runtime).join("at-spi/bus");
    path.exists()
        .then(|| format!("unix:path={}", path.display()))
}

/// GTK/Qt only export AT-SPI when this is true. Already-running apps may still need a restart.
fn enable_toolkit_a11y(session: &Connection) {
    let Ok(status) = Proxy::new(session, A11Y_BUS, A11Y_BUS_PATH, A11Y_STATUS_IFACE) else {
        return;
    };
    let enabled = status.get_property::<bool>("IsEnabled").unwrap_or(false);
    if enabled {
        return;
    }
    if let Err(e) = status.set_property("IsEnabled", true) {
        sqyre_ports::diag::note(
            LogType::OpenWindows.failed(),
            &format!("atspi: enable IsEnabled: {e}"),
        );
    }
}

/// Recent at-spi-bus-launcher treats event registration as "an AT is present".
fn register_event_listener(conn: &Connection) {
    let Ok(proxy) = Proxy::new(conn, REGISTRY, REGISTRY_PATH, REGISTRY_IFACE) else {
        return;
    };
    for ev in [
        "window:activate",
        "window:create",
        "object:children-changed",
    ] {
        if let Err(e) = proxy.call::<_, _, ()>("RegisterEvent", &ev) {
            sqyre_ports::diag::note(
                LogType::OpenWindows.failed(),
                &format!("atspi: RegisterEvent {ev}: {e}"),
            );
        }
    }
}

fn wait_for_children(conn: &Connection, root: &AtspiRef) {
    for i in 0..6 {
        match children(conn, root) {
            Ok(kids) if !kids.is_empty() => return,
            Ok(_) if i < 5 => std::thread::sleep(std::time::Duration::from_millis(50)),
            _ => return,
        }
    }
}

fn children(conn: &Connection, node: &AtspiRef) -> Result<Vec<AtspiRef>, CaptureError> {
    let proxy = accessible(conn, node)?;
    let kids: Vec<(String, OwnedObjectPath)> = proxy
        .call("GetChildren", &())
        .map_err(|e| CaptureError::Message(format!("GetChildren: {e}")))?;
    Ok(kids
        .into_iter()
        .map(|(dest, path)| child_ref(node, dest, path))
        .collect())
}

/// Empty bus name in `(so)` means the child lives on the same unique name as `parent`.
fn child_ref(parent: &AtspiRef, dest: String, path: OwnedObjectPath) -> AtspiRef {
    AtspiRef {
        dest: if dest.is_empty() {
            parent.dest.clone()
        } else {
            dest
        },
        path,
    }
}

/// libatspi reads the `Name` property; `GetName` is not part of modern Accessible.xml.
fn name_of(conn: &Connection, node: &AtspiRef) -> Result<String, CaptureError> {
    let proxy = accessible(conn, node)?;
    match proxy.get_property::<String>("Name") {
        Ok(name) => Ok(name),
        Err(_) => proxy
            .call("GetName", &())
            .map_err(|e| CaptureError::Message(format!("Name: {e}"))),
    }
}

fn role_id(conn: &Connection, node: &AtspiRef) -> Result<u32, CaptureError> {
    let proxy = accessible(conn, node)?;
    proxy
        .call("GetRole", &())
        .map_err(|e| CaptureError::Message(format!("GetRole: {e}")))
}

fn role_name(conn: &Connection, node: &AtspiRef) -> Result<String, CaptureError> {
    let proxy = accessible(conn, node)?;
    proxy
        .call("GetRoleName", &())
        .map_err(|e| CaptureError::Message(format!("GetRoleName: {e}")))
}

fn has_state(conn: &Connection, node: &AtspiRef, bit: u32) -> bool {
    state_bit(&states_of(conn, node), bit)
}

/// The node's state bits; none when it does not answer.
fn states_of(conn: &Connection, node: &AtspiRef) -> Vec<u32> {
    accessible(conn, node)
        .and_then(|proxy| {
            proxy
                .call("GetState", &())
                .map_err(|e| CaptureError::Message(format!("GetState: {e}")))
        })
        .unwrap_or_default()
}

fn state_bit(states: &[u32], bit: u32) -> bool {
    let idx = (bit / 32) as usize;
    let mask = 1u32 << (bit % 32);
    states.get(idx).copied().unwrap_or(0) & mask != 0
}

fn unix_pid(conn: &Connection, node: &AtspiRef) -> Option<u32> {
    let proxy = Proxy::new(conn, DBUS, DBUS_PATH, DBUS).ok()?;
    proxy.call("GetConnectionUnixProcessID", &node.dest).ok()
}

fn grab_focus(conn: &Connection, node: &AtspiRef) -> Result<bool, AutomationError> {
    let proxy = Proxy::new(conn, node.dest.as_str(), node.path.as_str(), COMPONENT)
        .map_err(|e| AutomationError::Message(format!("Component proxy: {e}")))?;
    proxy
        .call("GrabFocus", &())
        .map_err(|e| AutomationError::Message(format!("GrabFocus: {e}")))
}

fn accessible<'a>(conn: &'a Connection, node: &'a AtspiRef) -> Result<Proxy<'a>, CaptureError> {
    Proxy::new(conn, node.dest.as_str(), node.path.as_str(), ACCESSIBLE)
        .map_err(|e| CaptureError::Message(format!("Accessible proxy: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_bit_focused() {
        let mut states = vec![0u32, 0];
        states[0] |= 1 << STATE_FOCUSED;
        assert!(state_bit(&states, STATE_FOCUSED));
        assert!(!state_bit(&states, STATE_DEFUNCT));
    }

    #[test]
    fn a11y_bus_path_matches_at_spi_launcher() {
        assert_eq!(A11Y_BUS_PATH, "/org/a11y/bus");
    }

    #[test]
    fn flatpak_filtered_a11y_bus_detected() {
        assert!(is_flatpak_filtered_a11y_bus(
            "unix:path=/run/flatpak/at-spi-bus"
        ));
        assert!(!is_flatpak_filtered_a11y_bus(
            "unix:path=/run/user/1000/at-spi/bus"
        ));
    }

    #[test]
    fn role_ids_match_atspi_constants() {
        assert!(is_window_role_id(ROLE_FRAME));
        assert!(is_window_role_id(ROLE_WINDOW));
        assert!(!is_window_role_id(ROLE_APPLICATION));
        assert_eq!(ROLE_APPLICATION, 75);
        assert_eq!(ROLE_FRAME, 23);
    }

    #[test]
    fn empty_child_dest_inherits_parent() {
        let parent = AtspiRef {
            dest: ":1.42".into(),
            path: ROOT_PATH.try_into().unwrap(),
        };
        let path: OwnedObjectPath = "/org/a11y/atspi/accessible/1".try_into().unwrap();
        let child = child_ref(&parent, String::new(), path.clone());
        assert_eq!(child.dest, ":1.42");
        let other = child_ref(&parent, ":1.99".into(), path);
        assert_eq!(other.dest, ":1.99");
    }
}
