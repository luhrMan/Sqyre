//! Portal session tokens helpers.

use super::*;
use sqyre_domain::LogType;
use std::path::PathBuf;

/// Best-effort: drop persist entries keyed by restore token and `com.sqyre.app`.
pub(super) fn wipe_portal_permission_store(tokens: &[String]) {
    let Ok(conn) = zbus::blocking::Connection::session() else {
        cap_log(
            LogType::DesktopPortal.failed(),
            "PORTAL",
            "revoke",
            "permission-store: no session bus",
        );
        return;
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.impl.portal.PermissionStore",
        "/org/freedesktop/impl/portal/PermissionStore",
        "org.freedesktop.impl.portal.PermissionStore",
    ) else {
        cap_log(
            LogType::DesktopPortal.failed(),
            "PORTAL",
            "revoke",
            "permission-store: proxy failed",
        );
        return;
    };
    const TABLES: &[&str] = &["remote-desktop", "screencast"];
    for table in TABLES {
        for token in tokens {
            // Not-found is the usual case after a local token clear.
            let _ = proxy.call::<_, _, ()>("Delete", &(table, token.as_str()));
        }
        let Ok(ids) = proxy.call::<_, _, Vec<String>>("List", &(table,)) else {
            continue;
        };
        for id in ids {
            let _ =
                proxy.call::<_, _, ()>("DeletePermission", &(table, id.as_str(), PORTAL_APP_ID));
        }
    }
}

/// Where the restore token is kept, once the app has said.
static TOKEN_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Keep the restore token in `file`. Until this is called none is read or
/// saved, so the desktop asks what to share every time.
pub fn set_portal_token_file(file: PathBuf) {
    *TOKEN_FILE.lock() = Some(file);
}

/// The token saved by an earlier grant.
pub(super) fn stored_restore_token() -> Option<String> {
    read_restore_token_at(TOKEN_FILE.lock().as_deref()?)
}

/// Save `token`, or forget the saved one with `None`.
pub(super) fn store_restore_token(token: Option<&str>) {
    match TOKEN_FILE.lock().as_deref() {
        Some(file) => write_restore_token_at(file, token),
        None if token.is_some() => cap_log(
            LogType::DesktopPortal.failed(),
            "PORTAL",
            "token",
            "not saved: no token file is set",
        ),
        None => {}
    }
}

pub(super) fn read_restore_token_at(path: &std::path::Path) -> Option<String> {
    let raw = std::fs::read_to_string(path).ok()?;
    let token = raw.trim();
    if token.is_empty() || token.bytes().any(|b| b.is_ascii_whitespace()) {
        return None;
    }
    Some(token.to_string())
}

/// The folder is not made: a missing data folder is not this file's to bring
/// back.
pub(super) fn write_restore_token_at(path: &std::path::Path, token: Option<&str>) {
    match token.map(str::trim).filter(|t| !t.is_empty()) {
        Some(token) => {
            if let Err(e) = std::fs::write(path, token) {
                cap_log(
                    LogType::DesktopPortal.failed(),
                    "PORTAL",
                    "token",
                    &format!("save failed: {e}"),
                );
            } else {
                cap_log(LogType::DesktopPortal, "PORTAL", "token", "saved");
            }
        }
        None => {
            if path.exists() {
                let _ = std::fs::remove_file(path);
                cap_log(LogType::DesktopPortal, "PORTAL", "token", "cleared");
            }
        }
    }
}
