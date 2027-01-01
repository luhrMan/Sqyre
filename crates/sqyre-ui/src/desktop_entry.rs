//! The Freedesktop entries of an unsandboxed Linux install: the launcher
//! and the one that starts it at login.

use sqyre_domain::LogType;
use std::path::{Path, PathBuf};

/// Freedesktop `.desktop` entry + icon for unsandboxed Linux runs:
/// GNOME/COSMIC resolve Wayland dock icons (and portal dialog
/// names) from `<app_id>.desktop` in the XDG data dirs, which no
/// window icon can supply. Written or refreshed at startup, beside
/// the old app's own entry; no-op inside Flatpak.
pub(crate) fn install(app_id: &str, title: &str, appimage: Option<PathBuf>) {
    let Some(data_home) = unsandboxed_data_home() else {
        return;
    };
    let Some(exec) = launcher_path(appimage) else {
        return;
    };
    let desktop = data_home
        .join("applications")
        .join(format!("{app_id}.desktop"));
    write_entry(
        &desktop,
        desktop_entry_text(app_id, title, &exec).as_bytes(),
    );
    refresh_icon(app_id, sqyre_theme::BRAND_GOLD);
}

/// Write the dock icon in `accent`. Wayland compositors read this file
/// for the app id; a later accent change rewrites it.
pub(crate) fn refresh_icon(app_id: &str, accent: sqyre_theme::Color) {
    let Some(data_home) = unsandboxed_data_home() else {
        return;
    };
    let Some(contents) = sqyre_theme::app_icon::app_icon_svg(accent) else {
        sqyre_ports::diag::note(
            LogType::Application.failed(),
            "desktop entry: the app icon could not take the accent",
        );
        return;
    };
    let icon = data_home
        .join("icons/hicolor/scalable/apps")
        .join(format!("{app_id}.svg"));
    write_entry(&icon, &contents);
}

/// The user data folder, unless this is a Flatpak (which ships its own entry).
fn unsandboxed_data_home() -> Option<PathBuf> {
    if crate::env::var_os("FLATPAK_ID").is_some() {
        return None;
    }
    data_home()
}

/// Write `contents` to `path` when they changed, and log a failure.
fn write_entry(path: &Path, contents: &[u8]) {
    if let Err(error) = write_if_changed(path, contents) {
        sqyre_ports::diag::note(
            LogType::Application.failed(),
            &format!("desktop entry: {}: {error}", path.display()),
        );
    }
}

/// Render the desktop entry for `app_id`/`title` launching `exec`.
fn desktop_entry_text(app_id: &str, title: &str, exec: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={title}\n\
         Comment=Desktop macro builder — screen-aware automation\n\
         Categories=Development;Utility;\n\
         Keywords={app_id};macro;automation;ocr;image-search;macro-recorder;auto-clicker;hotkey;\n\
         Icon={app_id}\n\
         Exec={exec}\n\
         Terminal=false\n\
         StartupWMClass={app_id}\n",
        exec = quote_exec_arg(&exec.to_string_lossy()),
    )
}

fn data_home() -> Option<PathBuf> {
    xdg_home("XDG_DATA_HOME", ".local/share")
}

/// The folder `variable` names, else `fallback` in the home folder.
fn xdg_home(variable: &str, fallback: &str) -> Option<PathBuf> {
    crate::env::var_os(variable)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
}

/// Start the app at login, or no longer.
pub(crate) fn set_autostart(
    app_id: &str,
    title: &str,
    appimage: Option<PathBuf>,
    on: bool,
) -> std::io::Result<()> {
    if crate::env::var_os("FLATPAK_ID").is_some() {
        let message = "a Flatpak cannot add itself; use your desktop's startup settings";
        return Err(std::io::Error::other(message));
    }
    let missing = || std::io::Error::other("no home folder");
    let file = xdg_home("XDG_CONFIG_HOME", ".config")
        .ok_or_else(missing)?
        .join("autostart")
        .join(format!("{app_id}.desktop"));
    if !on {
        return remove_if_there(&file);
    }
    let exec = launcher_path(appimage).ok_or_else(missing)?;
    write_if_changed(&file, desktop_entry_text(app_id, title, &exec).as_bytes())
}

fn remove_if_there(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The file to launch: the AppImage the app runs from, else its executable.
fn launcher_path(appimage: Option<PathBuf>) -> Option<PathBuf> {
    appimage.or_else(|| {
        let exe = std::env::current_exe().ok()?;
        // After an update Linux names the replaced file so.
        let name = exe.to_str().and_then(|exe| exe.strip_suffix(" (deleted)"));
        Some(name.map_or_else(|| exe.clone(), PathBuf::from))
    })
}

/// Quote per the Desktop Entry spec `Exec` rules (reserved chars, `%` field codes).
fn quote_exec_arg(arg: &str) -> String {
    let needs_quotes = arg.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '\\'
                    | '`'
                    | '$'
                    | '*'
                    | '?'
                    | '#'
                    | '('
                    | ')'
                    | '<'
                    | '>'
                    | '~'
                    | '|'
                    | '&'
                    | ';'
            )
    });
    let escaped = arg.replace('%', "%%");
    if !needs_quotes {
        return escaped;
    }
    let mut out = String::with_capacity(escaped.len() + 2);
    out.push('"');
    for c in escaped.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

fn write_if_changed(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|cur| cur == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, contents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_entry_points_exec_at_binary() {
        let entry = desktop_entry_text("com.sqyre.app", "Sqyre", Path::new("/opt/sqyre"));
        assert!(entry.contains("\nExec=/opt/sqyre\n"));
        assert!(entry.contains("\nName=Sqyre\n"));
        assert!(entry.contains("\nIcon=com.sqyre.app\n"));
        assert!(entry.contains("\nStartupWMClass=com.sqyre.app\n"));
        assert!(entry.contains("\nKeywords=com.sqyre.app;"));
        assert_eq!(entry.matches("Exec=").count(), 1);
    }

    #[test]
    fn exec_quotes_reserved_chars() {
        assert_eq!(quote_exec_arg("/a/b"), "/a/b");
        assert_eq!(quote_exec_arg("/my dir/sq$"), "\"/my dir/sq\\$\"");
        assert_eq!(quote_exec_arg("/100%/sqyre"), "/100%%/sqyre");
    }
}
