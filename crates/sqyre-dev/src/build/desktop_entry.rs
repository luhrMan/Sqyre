//! `make install-desktop`: the launcher entry and icon. Wayland compositors take a
//! window's icon from the entry whose name is its app id, so a dev build has none
//! without it.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{bin_dir, copy, tool, write, BuildError};
use crate::files::read;

pub(super) const APP_ID: &str = "com.sqyre.app";
pub(super) const ICON: &str = "crates/sqyre-app/assets/icons/sqyre.png";

/// Where an icon theme has the icon, below its data directory.
pub(super) fn icon_path() -> String {
    format!("icons/hicolor/256x256/apps/{APP_ID}.png")
}

/// The committed launcher entry, set to run `exec`.
pub(super) fn entry(root: &Path, exec: &str) -> Result<String, BuildError> {
    let path = root.join(format!("scripts/linux/packaging/appimage/{APP_ID}.desktop"));
    Ok(with_exec(&read(&path)?, exec))
}

fn with_exec(entry: &str, exec: &str) -> String {
    entry
        .lines()
        .map(|line| match line.strip_prefix("Exec=") {
            Some(_) => format!("Exec={exec}\n"),
            None => format!("{line}\n"),
        })
        .collect()
}

/// Installs both for the current user, to run `bin/sqyre`.
pub(crate) fn install(root: &Path) -> Result<(), BuildError> {
    let data = match crate::env::var_os("XDG_DATA_HOME") {
        Some(data) => PathBuf::from(data),
        None => std::env::home_dir()
            .ok_or(BuildError::NoVariable("HOME"))?
            .join(".local/share"),
    };
    let icon = data.join(icon_path());
    let launchers = data.join("applications");
    let launcher = launchers.join(format!("{APP_ID}.desktop"));
    super::create_dir(&launchers)?;
    copy(&root.join(ICON), &icon)?;
    let binary = bin_dir(root)?.join("sqyre");
    write(&launcher, entry(root, &binary.display().to_string())?)?;
    // Desktops without it read the directory themselves.
    tool::answer(Command::new("update-desktop-database").arg(&launchers));
    println!(
        "Installed {} and {}\nLog out and in to see the icon.",
        launcher.display(),
        icon.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_command_changes() {
        assert_eq!(
            with_exec(
                "[Desktop Entry]\nExec=sqyre %U\nTryExec=sqyre\n",
                "/a/sqyre"
            ),
            "[Desktop Entry]\nExec=/a/sqyre\nTryExec=sqyre\n"
        );
    }
}
