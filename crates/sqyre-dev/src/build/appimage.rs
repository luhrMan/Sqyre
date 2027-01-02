//! `make appimage`: appimage-builder collects the libraries, then the image is
//! packed here. Its own packing (xz and the old runtime, which needs the system's
//! libfuse2) takes seconds to start.

use std::fs::File;
use std::io;
use std::path::Path;
use std::process::Command;

use sqyre_update::Pinned;

use super::desktop_entry::{self, APP_ID, ICON};
use super::release::build_version;
use super::{bin_dir, copy, fresh_dir, remove_dir, target_dir, tool, write, BuildError};
use crate::files::{read, FileContext};

/// A dated release: `continuous` is rebuilt in place.
const RUNTIME: Pinned = Pinned {
    url: "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64",
    sha256: "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
};

/// Packages the `dist` build of sqyre.
pub(crate) fn run(root: &Path) -> Result<(), BuildError> {
    let version = build_version();
    let dir = root.join("scripts/linux/packaging/appimage");
    let app_dir = dir.join("sqyre.AppDir");
    let build_dir = dir.join("appimage-build");
    fresh_dir(&app_dir)?;
    remove_dir(&build_dir)?;
    stage(root, &app_dir)?;

    // appimage-builder takes the recipe's directory as its source directory.
    let recipe = tempfile::Builder::new()
        .prefix(".AppImageBuilder.")
        .suffix(".yml")
        .tempfile_in(&dir)
        .during("create a file in", &dir)?;
    let text = read(&dir.join("AppImageBuilder.yml"))?;
    write(recipe.path(), text.replace("__APP_VERSION__", &version))?;
    tool::run(
        Command::new("appimage-builder")
            .current_dir(&dir)
            .arg("--recipe")
            .arg(recipe.path())
            .arg("--appdir")
            .arg(&app_dir)
            .arg("--build-dir")
            .arg(&build_dir)
            .arg("--skip-appimage")
            .env_remove("LD_LIBRARY_PATH"),
    )?;
    forget_build_paths(&app_dir)?;

    let runtime = dir.join(".runtime-cache/runtime-x86_64");
    RUNTIME.ensure(&runtime)?;
    let image = bin_dir(root)?.join(format!("Sqyre-{version}-x86_64.AppImage"));
    pack(&runtime, &app_dir, &build_dir, &image)?;
    println!("AppImage: {}", image.display());
    Ok(())
}

/// Puts the binary, the icon and the launcher entry where the image has them.
fn stage(root: &Path, app_dir: &Path) -> Result<(), BuildError> {
    let binary = app_dir.join("usr/bin/sqyre");
    copy(&target_dir(root).join("dist/sqyre"), &binary)?;
    tool::strip(&binary)?;
    let share = app_dir.join("usr/share");
    let icon = root.join(ICON);
    copy(&icon, &share.join(desktop_entry::icon_path()))?;
    copy(&icon, &app_dir.join(format!("{APP_ID}.png")))?;
    let entry = desktop_entry::entry(root, "sqyre")?;
    super::create_dir(&share.join("applications"))?;
    write(
        &share.join(format!("applications/{APP_ID}.desktop")),
        &entry,
    )?;
    Ok(write(&app_dir.join(format!("{APP_ID}.desktop")), entry)?)
}

/// AppRun would redirect paths to the directory this was built in.
fn forget_build_paths(app_dir: &Path) -> Result<(), BuildError> {
    let path = app_dir.join("AppRun.env");
    let env: String = read(&path)?
        .lines()
        .map(|line| match line.split_once('=') {
            Some((name @ "APPDIR_PATH_MAPPINGS", _)) => format!("{name}=\n"),
            _ => format!("{line}\n"),
        })
        .collect();
    Ok(write(&path, env)?)
}

/// An AppImage is the runtime followed by a squashfs of the directory.
fn pack(runtime: &Path, app_dir: &Path, build_dir: &Path, to: &Path) -> Result<(), BuildError> {
    super::create_dir(build_dir)?;
    let payload = build_dir.join("payload.squashfs");
    tool::run(
        Command::new("mksquashfs")
            .arg(app_dir)
            .arg(&payload)
            .args(["-root-owned", "-noappend", "-no-xattrs", "-quiet"])
            .args(["-no-progress", "-comp", "zstd", "-Xcompression-level", "3"]),
    )?;
    let mut image = File::create(to).during("create", to)?;
    for part in [runtime, &payload] {
        let mut part_file = File::open(part).during("read", part)?;
        io::copy(&mut part_file, &mut image).during("write", to)?;
    }
    tool::make_executable(to)
}
