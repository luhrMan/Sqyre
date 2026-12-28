//! `make release-bundle` and `make dev`: a portable Linux directory, the binary
//! beside a `lib/` with the libraries it links.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::{bin_dir, copy, create_dir, fresh_dir, target_dir, tool, BuildError};

/// Bundles the `profile` build of sqyre into `bin/<name>/`.
pub(crate) fn run(root: &Path, profile: &str, name: &str) -> Result<(), BuildError> {
    let bundle = bin_dir(root)?.join(name);
    let binary = bundle.join("sqyre");
    let lib = bundle.join("lib");
    fresh_dir(&bundle)?;
    create_dir(&lib)?;
    copy(&target_dir(root).join(profile).join("sqyre"), &binary)?;
    tool::strip(&binary)?;

    let libraries = linked(&binary)?;
    for (name, path) in &libraries {
        let copied = lib.join(name);
        copy(path, &copied)?;
        // The binary's search path does not reach the libraries' own libraries.
        set_search_path(&copied, "$ORIGIN")?;
    }
    set_search_path(&binary, "$ORIGIN/lib")?;
    linked(&binary)?;
    println!(
        "Bundled {} with {} libraries",
        bundle.display(),
        libraries.len()
    );
    Ok(())
}

fn set_search_path(elf: &Path, path: &str) -> Result<(), BuildError> {
    tool::run(
        Command::new("patchelf")
            .args(["--force-rpath", "--set-rpath", path])
            .arg(elf),
    )
}

/// The libraries `elf` loads, directly or through another, that ship with it.
fn linked(elf: &Path) -> Result<Vec<(String, PathBuf)>, BuildError> {
    // `cargo run` points this at the toolchain's own libraries.
    let ldd = tool::text(Command::new("ldd").arg(elf).env_remove("LD_LIBRARY_PATH"))?;
    shipped(&ldd).map_err(|missing| {
        BuildError::Unusable(format!("{} needs {missing}, not found", elf.display()))
    })
}

/// The libraries to ship from what ldd prints, or the first one it cannot find.
fn shipped(ldd: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let mut libraries = Vec::new();
    for line in ldd.lines() {
        let Some((name, found)) = line.trim().split_once(" => ") else {
            continue; // the loader and the kernel's own library
        };
        if found == "not found" {
            return Err(name.to_owned());
        }
        if let (false, Some(path)) = (is_host_library(name), found.split(" (").next()) {
            libraries.push((name.to_owned(), PathBuf::from(path)));
        }
    }
    Ok(libraries)
}

/// Whether the host must provide the library: glibc, and the PipeWire and ALSA
/// clients, which load plugins that have to match them.
fn is_host_library(name: &str) -> bool {
    let stem = name.split(".so").next().unwrap_or(name);
    [
        "libc",
        "libm",
        "libpthread",
        "libdl",
        "librt",
        "libresolv",
        "libutil",
    ]
    .contains(&stem)
        || ["libpipewire", "libspa-", "libasound"]
            .iter()
            .any(|prefix| stem.starts_with(prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glibc_and_the_audio_stack_stay_with_the_host() {
        let ldd = "\tlinux-vdso.so.1 (0x00007ffd)\n\
            \tlibX11.so.6 => /lib/x86_64-linux-gnu/libX11.so.6 (0x00007f1)\n\
            \tlibpipewire-0.3.so.0 => /lib/x86_64-linux-gnu/libpipewire-0.3.so.0 (0x00007f2)\n\
            \tlibc.so.6 => /lib/x86_64-linux-gnu/libc.so.6 (0x00007f3)\n\
            \tlibmd.so.0 => /lib/x86_64-linux-gnu/libmd.so.0 (0x00007f3)\n\
            \t/lib64/ld-linux-x86-64.so.2 (0x00007f4)";
        let names: Vec<String> = shipped(ldd)
            .expect("all found")
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        assert_eq!(names, ["libX11.so.6", "libmd.so.0"]);
    }

    #[test]
    fn a_library_nobody_has_is_an_error() {
        assert_eq!(
            shipped("\tlibgone.so.1 => not found"),
            Err("libgone.so.1".to_owned())
        );
    }
}
