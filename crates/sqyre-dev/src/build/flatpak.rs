//! `make flatpak`: flatpak-builder in Flathub's own CI image. It needs user
//! namespaces, which devcontainers block, so it always gets a privileged container.

use std::path::Path;
use std::process::Command;

use serde_json::{json, Value};

use super::desktop_entry::APP_ID;
use super::release::{build_version, notes};
use super::{bin_dir, create_dir, docker, ocr_models, tool, write, BuildError};
use crate::files::{read, FileContext};

const IMAGE: &str = "ghcr.io/flathub-infra/flatpak-github-actions:freedesktop-25.08";
const FLATHUB: &str = "https://flathub.org/repo/flathub.flatpakrepo";
const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const DIR: &str = "scripts/linux/packaging/flatpak";
/// The container's home, kept: the runtimes it installs take gigabytes.
const HOME: &str = ".flatpak-builder/docker-home";

const VENDORED: &str = r#"[source.vendored-sources]
directory = "cargo/vendor"

[source.crates-io]
replace-with = "vendored-sources"
"#;

pub(crate) fn run(root: &Path) -> Result<(), BuildError> {
    ocr_models::ensure(root)?;
    let version = build_version();
    let dir = root.join(DIR);
    let sources = cargo_sources(&read(&root.join("Cargo.lock"))?)?;
    write(&dir.join("cargo-sources.json"), sources.to_string())?;

    // The manifest names files relative to its own directory.
    let named = |suffix: &str| {
        tempfile::Builder::new()
            .prefix(&format!(".{APP_ID}."))
            .suffix(suffix)
            .tempfile_in(&dir)
            .during("create a file in", &dir)
    };
    let metainfo = named(".metainfo.xml")?;
    let manifest = named(".yml")?;
    let today = tool::text(Command::new("date").args(["-u", "+%F"]))?;
    let release = appstream_release(&version, &today, &notes(root, &version)?);
    let text = read(&dir.join(format!("{APP_ID}.metainfo.xml")))?;
    write(metainfo.path(), text.replace("__RELEASE__", &release))?;
    let text = read(&dir.join(format!("{APP_ID}.yml")))?;
    write(
        manifest.path(),
        text.replace("__APP_VERSION__", &version)
            .replace("__METAINFO__", &file_name(metainfo.path())),
    )?;

    let home = dir.join(HOME);
    create_dir(&home)?;
    let bin = bin_dir(root)?;
    let bundle = format!("{APP_ID}.flatpak");
    // Half the processors, so the machine stays usable.
    let jobs = std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).max(1));

    let container = |program: &str| -> Result<Command, BuildError> {
        let mut command = docker::run_in_checkout(root)?;
        command
            .arg("--privileged")
            .args(docker::mount(&home, "/flatpak-home"))
            .args(["-e", "HOME=/flatpak-home"])
            .args([IMAGE, program]);
        Ok(command)
    };
    tool::run(container("flatpak")?.args([
        "remote-add",
        "--user",
        "--if-not-exists",
        "flathub",
        FLATHUB,
    ]))?;
    println!("Building the Flatpak {version}");
    tool::run(
        container("flatpak-builder")?
            .args(["--user", "--force-clean", "--ccache"])
            // The container has no /dev/fuse.
            .args(["--disable-rofiles-fuse", "--install-deps-from=flathub"])
            .arg(format!("--jobs={jobs}"))
            .arg(format!("--state-dir={DIR}/.flatpak-builder"))
            .arg(format!("--repo={DIR}/repo"))
            .arg(format!("{DIR}/build-dir"))
            .arg(format!("{DIR}/{}", file_name(manifest.path()))),
    )?;
    tool::run(container("flatpak")?.args([
        "build-bundle",
        &format!("{DIR}/repo"),
        &format!("bin/{bundle}"),
        APP_ID,
        &format!("--runtime-repo={FLATHUB}"),
    ]))?;
    println!("Flatpak: {}", bin.join(bundle).display());
    Ok(())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

/// The crates `Cargo.lock` names, as sources flatpak-builder downloads before its
/// offline build.
fn cargo_sources(lock: &str) -> Result<Value, BuildError> {
    let mut sources = Vec::new();
    for package in lock.split("[[package]]").skip(1) {
        let field = |name: &str| {
            package.lines().find_map(|line| {
                let value = line.strip_prefix(name)?.strip_prefix(" = \"")?;
                value.strip_suffix('"')
            })
        };
        let (Some(name), Some(version)) = (field("name"), field("version")) else {
            continue;
        };
        let Some(origin) = field("source") else {
            continue; // one of our own crates
        };
        let (CRATES_IO, Some(checksum)) = (origin, field("checksum")) else {
            return Err(BuildError::ForeignCrate {
                name: name.to_owned(),
                version: version.to_owned(),
                origin: origin.to_owned(),
            });
        };
        let dest = format!("cargo/vendor/{name}-{version}");
        sources.push(json!({
            "type": "archive",
            "archive-type": "tar-gzip",
            "url": format!("https://static.crates.io/crates/{name}/{name}-{version}.crate"),
            "sha256": checksum,
            "dest": dest,
        }));
        sources.push(json!({
            "type": "inline",
            "contents": json!({ "package": checksum, "files": {} }).to_string(),
            "dest": dest,
            "dest-filename": ".cargo-checksum.json",
        }));
    }
    sources.push(json!({
        "type": "inline",
        "contents": VENDORED,
        "dest": "cargo",
        "dest-filename": "config.toml",
    }));
    Ok(Value::Array(sources))
}

/// A version's changelog notes as an AppStream `<release>`.
fn appstream_release(version: &str, date: &str, notes: &str) -> String {
    let mut description = String::new();
    let mut in_list = false;
    for line in notes.lines().filter(|line| !line.trim().is_empty()) {
        let item = line.strip_prefix("- ");
        if item.is_some() != in_list {
            description.push_str(if in_list { "</ul>\n" } else { "<ul>\n" });
            in_list = !in_list;
        }
        let (tag, text) = match item {
            Some(item) => ("li", item),
            None => ("p", line.trim_start_matches('#').trim_start()),
        };
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('`', "");
        description.push_str(&format!("<{tag}>{text}</{tag}>\n"));
    }
    if in_list {
        description.push_str("</ul>\n");
    }
    format!(
        "<release version=\"{version}\" date=\"{date}\">\n<description>\n{description}</description>\n</release>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CI runs this for every change, long before a release builds the Flatpak.
    #[test]
    fn the_flatpak_can_download_every_crate() {
        let sources = cargo_sources(include_str!("../../../../Cargo.lock")).expect("sources");
        assert!(sources
            .as_array()
            .is_some_and(|sources| sources.len() > 100));
    }

    #[test]
    fn a_crate_becomes_an_archive_and_its_checksum() {
        let lock = format!(
            "version = 4\n\n[[package]]\nname = \"sqyre-dev\"\nversion = \"3.0.0\"\n\n\
             [[package]]\nname = \"a\"\nversion = \"1.0.0\"\nsource = \"{CRATES_IO}\"\nchecksum = \"ff\"\n"
        );
        let sources = cargo_sources(&lock).expect("sources");
        assert_eq!(sources.as_array().map(Vec::len), Some(3));
        assert_eq!(
            sources[0]["url"],
            "https://static.crates.io/crates/a/a-1.0.0.crate"
        );
        assert_eq!(sources[1]["contents"], r#"{"files":{},"package":"ff"}"#);
    }

    #[test]
    fn a_git_dependency_is_an_error() {
        let lock = "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\nsource = \"git+https://x\"\n";
        assert!(matches!(
            cargo_sources(lock),
            Err(BuildError::ForeignCrate { .. })
        ));
    }

    #[test]
    fn notes_become_appstream_markup() {
        assert_eq!(
            appstream_release(
                "3.0.0",
                "2026-12-26",
                "Intro\n\n- `a` & b\n- c\n\n### Fixed\n- d"
            ),
            "<release version=\"3.0.0\" date=\"2026-12-26\">\n<description>\n<p>Intro</p>\n\
             <ul>\n<li>a &amp; b</li>\n<li>c</li>\n</ul>\n<p>Fixed</p>\n<ul>\n<li>d</li>\n</ul>\n\
             </description>\n</release>"
        );
    }
}
