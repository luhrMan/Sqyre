//! Linux window list / focus: Wayland (foreign-toplevel + AT-SPI) merged with X11.

use super::{atspi_windows, clients, foreign_toplevel};
use crate::linux::x11::focus as x11_focus;
use crate::window_match::{paths_equal, titles_equal};
use crate::{CaptureError, WindowInfo};
use sqyre_ports::{AutomationError, FocusedWindow, WindowFocuser};

/// Bring a window to the front by executable path + window title.
#[derive(Debug, Default, Clone, Copy)]
pub struct OsWindowFocuser;

impl WindowFocuser for OsWindowFocuser {
    fn focus(&self, process_path: &str, window_title: &str) -> Result<(), AutomationError> {
        activate_window(process_path, window_title)
    }

    fn focused(&self) -> Result<Option<FocusedWindow>, AutomationError> {
        crate::focused_window_target()
    }
}

pub(crate) fn list_open_windows() -> Result<Vec<WindowInfo>, CaptureError> {
    let wayland = wayland_list();
    let atspi = atspi_list();
    let clients = wayland_clients_list();
    let x11 = x11_focus::list_open_windows();
    let merged = merge_window_lists([
        wayland.as_deref().unwrap_or(&[]),
        atspi.as_deref().unwrap_or(&[]),
        clients.as_deref().unwrap_or(&[]),
        x11.as_deref().unwrap_or(&[]),
    ]);
    sqyre_ports::cap_log(
        "FOCUS",
        if merged.is_empty() { "fail" } else { "ok" },
        &format!(
            "list wayland={} atspi={} clients={} x11={} merged={} wayland_err={} atspi_err={}",
            wayland.as_ref().map(Vec::len).unwrap_or(0),
            atspi.as_ref().map(Vec::len).unwrap_or(0),
            clients.as_ref().map(Vec::len).unwrap_or(0),
            x11.as_ref().map(Vec::len).unwrap_or(0),
            merged.len(),
            wayland
                .as_ref()
                .err()
                .map(ToString::to_string)
                .unwrap_or_else(|| "-".into()),
            atspi
                .as_ref()
                .err()
                .map(ToString::to_string)
                .unwrap_or_else(|| "-".into()),
        ),
    );
    if merged.is_empty() {
        return x11.map_err(|e| {
            let extra = [wayland.err(), atspi.err()]
                .into_iter()
                .flatten()
                .map(|err| err.to_string())
                .collect::<Vec<_>>()
                .join("; ");
            if extra.is_empty() {
                e
            } else {
                CaptureError::Message(format!("{e}; {extra}"))
            }
        });
    }
    Ok(merged)
}

pub(crate) fn get_active_window() -> Result<Option<WindowInfo>, CaptureError> {
    // Hybrid GNOME/etc.: X11 `_NET_ACTIVE_WINDOW` is cheap and correct for XWayland
    // games. foreign-toplevel + AT-SPI each open a new connection and round-trip the
    // session; doing that every overlay focus poll makes gated buttons laggy whenever
    // an X11 window holds focus.
    if std::env::var_os("DISPLAY").is_some() {
        if let Ok(Some(w)) = x11_focus::get_active_window() {
            return Ok(Some(w));
        }
    }
    if let Ok(Some(w)) = foreign_toplevel::active_window() {
        return Ok(Some(w));
    }
    if let Ok(Some(w)) = atspi_windows::active_window() {
        return Ok(Some(w));
    }
    x11_focus::get_active_window()
}

pub(crate) fn activate_window(
    process_path: &str,
    window_title: &str,
) -> Result<(), AutomationError> {
    let path = process_path.trim();
    let title = window_title.trim();
    if path.is_empty() || title.is_empty() {
        return Err(AutomationError::InvalidArg(
            "focus window: path and title required".into(),
        ));
    }
    if let Ok(true) = foreign_toplevel::activate(path, title) {
        return Ok(());
    }
    if let Ok(true) = atspi_windows::activate(path, title) {
        return Ok(());
    }
    if let Ok(true) = clients::activate(path, title) {
        return Ok(());
    }
    x11_focus::activate_window(path, title)
}

pub(crate) fn toplevel_focus_available() -> Result<(), CaptureError> {
    let wayland = foreign_toplevel::list_windows();
    let atspi = atspi_windows::list_windows();
    match (&wayland, &atspi) {
        (Ok(w), _) if !w.is_empty() => Ok(()),
        (_, Ok(a)) if !a.is_empty() => Ok(()),
        _ if wayland_clients_list().ok().is_some_and(|c| !c.is_empty()) => Ok(()),
        (Err(w), Err(a)) => Err(CaptureError::Message(format!(
            "Wayland window list unavailable ({w}); AT-SPI unavailable ({a})"
        ))),
        _ => Err(CaptureError::Message(format!(
            "Wayland compositor has no foreign-toplevel ({}); AT-SPI listed no windows ({})",
            wayland
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "empty".into()),
            atspi
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "empty".into()),
        ))),
    }
}

fn wayland_list() -> Result<Vec<WindowInfo>, CaptureError> {
    if !crate::linux::LinuxSessionInfo::detect().has_wayland {
        return Ok(Vec::new());
    }
    foreign_toplevel::list_windows()
}

fn atspi_list() -> Result<Vec<WindowInfo>, CaptureError> {
    if !crate::linux::LinuxSessionInfo::detect().has_wayland {
        return Ok(Vec::new());
    }
    atspi_windows::list_windows()
}

fn wayland_clients_list() -> Result<Vec<WindowInfo>, CaptureError> {
    if !crate::linux::LinuxSessionInfo::detect().has_wayland {
        return Ok(Vec::new());
    }
    clients::list_windows()
}

fn merge_window_lists(
    lists: impl IntoIterator<Item = impl AsRef<[WindowInfo]>>,
) -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    for list in lists {
        for w in list.as_ref() {
            if w.title.trim() == x11_focus::OVERLAY_WM_TITLE
                || w.title.trim() == x11_focus::OVERLAY_TIP_WM_TITLE
            {
                continue;
            }
            if let Some(existing) = out.iter_mut().find(|e| same_window(e, w)) {
                enrich(existing, w);
            } else {
                out.push(w.clone());
            }
        }
    }
    out
}

fn same_window(a: &WindowInfo, b: &WindowInfo) -> bool {
    if !titles_equal(&a.title, &b.title) {
        return false;
    }
    let path_a = a.process_path.trim();
    let path_b = b.process_path.trim();
    if !path_a.is_empty() && !path_b.is_empty() && paths_equal(&a.process_path, &b.process_path) {
        return true;
    }
    let name_a = a.process_name.trim();
    let name_b = b.process_name.trim();
    if !name_a.is_empty() && !name_b.is_empty() && name_a.eq_ignore_ascii_case(name_b) {
        return true;
    }
    // One side may be a freedesktop app id while the other has a real exe path.
    path_a.is_empty() || path_b.is_empty()
}

fn enrich(dst: &mut WindowInfo, src: &WindowInfo) {
    if !src.process_path.trim().is_empty() {
        let d = dst.process_path.trim();
        let s = src.process_path.trim();
        let take = d.is_empty()
            // Prefer host exe over desktop app-id for AT-SPI/X11 activate matching.
            || (is_app_id_key(d) && s.contains('/') && !s.starts_with("/app/"))
            // Prefer Flatpak app id over sandbox-local `/app/…` paths.
            || (s.contains('.') && !s.contains('/') && d.starts_with("/app/"));
        if take {
            dst.process_path = src.process_path.clone();
        }
    }
    if dst.process_name.trim().is_empty() && !src.process_name.trim().is_empty() {
        dst.process_name = src.process_name.clone();
    }
    if dst.icon.is_none() {
        dst.icon = src.icon.clone();
    }
}

fn is_app_id_key(s: &str) -> bool {
    s.contains('.') && !s.contains('/')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(title: &str, name: &str, path: &str) -> WindowInfo {
        WindowInfo {
            title: title.into(),
            process_name: name.into(),
            process_path: path.into(),
            icon: None,
        }
    }

    /// Merging two backends' lists: one entry per app window, keeping the
    /// most useful process path.
    #[test]
    fn merge_window_lists_dedupes_and_picks_the_best_path() {
        let cases = [
            (
                "same title and path dedupe",
                win("Terminal", "gnome-terminal", "/usr/bin/gnome-terminal"),
                win(
                    "Terminal",
                    "gnome-terminal-server",
                    "/usr/bin/gnome-terminal",
                ),
                &["/usr/bin/gnome-terminal"][..],
            ),
            (
                "distinct apps with one title stay apart",
                win(
                    "Settings",
                    "gnome-control-center",
                    "/usr/bin/gnome-control-center",
                ),
                win("Settings", "steam", "/usr/bin/steam"),
                &["/usr/bin/gnome-control-center", "/usr/bin/steam"],
            ),
            (
                "empty path filled from the other list",
                win("Firefox", "firefox", ""),
                win("Firefox", "firefox", "/usr/lib/firefox/firefox"),
                &["/usr/lib/firefox/firefox"],
            ),
            (
                "host exe beats app id",
                win("Files", "nautilus", "org.gnome.Nautilus"),
                win("Files", "nautilus", "/usr/bin/nautilus"),
                &["/usr/bin/nautilus"],
            ),
            (
                "flatpak id beats /app prefix",
                win("Firefox", "firefox", "/app/bin/firefox"),
                win("Firefox", "firefox", "org.mozilla.firefox"),
                &["org.mozilla.firefox"],
            ),
        ];
        for (case, a, b, paths) in cases {
            let merged = merge_window_lists([vec![a], vec![b]]);
            let got: Vec<_> = merged.iter().map(|w| w.process_path.as_str()).collect();
            assert_eq!(got, paths, "{case}");
        }
    }
}
