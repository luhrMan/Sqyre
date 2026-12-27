//! Starting the app when the user logs in.

use std::io;
use std::path::PathBuf;

/// Start the app at login, or no longer: from `appimage`, when it runs from
/// one.
#[cfg(target_os = "linux")]
pub fn set_autostart(
    app_id: &str,
    title: &str,
    appimage: Option<PathBuf>,
    on: bool,
) -> io::Result<()> {
    crate::desktop_entry::set_autostart(app_id, title, appimage, on)
}

/// Start the app at login, or no longer: a script in the user's Startup
/// folder.
#[cfg(target_os = "windows")]
pub fn set_autostart(
    _app_id: &str,
    title: &str,
    _appimage: Option<PathBuf>,
    on: bool,
) -> io::Result<()> {
    let roaming = crate::env::var_os("APPDATA").ok_or_else(|| io::Error::other("no APPDATA"))?;
    let file = PathBuf::from(roaming)
        .join(r"Microsoft\Windows\Start Menu\Programs\Startup")
        .join(format!("{title}.cmd"));
    if !on {
        return match std::fs::remove_file(&file) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    std::fs::write(&file, startup_script(&std::env::current_exe()?))
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
pub fn set_autostart(
    _app_id: &str,
    _title: &str,
    _appimage: Option<PathBuf>,
    _on: bool,
) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Start `exe` and end, so that no console stays open. The script is
/// UTF-8, and `%` would start a variable.
#[cfg(any(target_os = "windows", test))]
fn startup_script(exe: &std::path::Path) -> String {
    let exe = exe.to_string_lossy().replace('%', "%%");
    format!("@chcp 65001 >nul\r\n@start \"\" \"{exe}\"\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_startup_script_starts_the_program_as_it_is_named() {
        let script = startup_script(std::path::Path::new(r"C:\100% mine\sqyre.exe"));
        assert!(script.ends_with("@start \"\" \"C:\\100%% mine\\sqyre.exe\"\r\n"));
    }
}
