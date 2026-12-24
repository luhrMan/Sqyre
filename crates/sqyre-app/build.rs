//! Embed Windows PE icon / version resources for `sqyre.exe`, and stamp
//! `SQYRE_VERSION`, which the updater compares with the newest release.
//!
//! Explorer and shortcuts use the RT_GROUP_ICON in the executable, not the
//! runtime egui window icon from the SVG. The build script cannot call the
//! crate env module, so the target OS is read here.

fn main() {
    stamp_version();

    #[expect(
        clippy::disallowed_methods,
        reason = "the build script cannot call the crate env module"
    )]
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    if target_os != "windows" {
        return;
    }

    println!("cargo:rerun-if-changed=assets/icons/sqyre.ico");

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/icons/sqyre.ico");
    res.set("ProductName", "Sqyre");
    res.set("FileDescription", "Sqyre");
    res.set("OriginalFilename", "sqyre.exe");
    if let Err(err) = res.compile() {
        panic!("embed Windows icon resource: {err}");
    }
}

/// The `RELEASE_VERSION` variable, else the repo root's `VERSION` file,
/// else a development build, which never updates itself.
fn stamp_version() {
    println!("cargo:rerun-if-env-changed=RELEASE_VERSION");
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../VERSION");
    // Named only when there: a missing file would rebuild every time.
    if file.exists() {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    #[expect(
        clippy::disallowed_methods,
        reason = "the build script cannot call the crate env module"
    )]
    let given = std::env::var("RELEASE_VERSION").ok();
    let version = [given, std::fs::read_to_string(file).ok()]
        .into_iter()
        .flatten()
        .map(|version| version.trim().to_string())
        .find(|version| !version.is_empty())
        .unwrap_or_else(|| "0.0.0-dev".to_string());
    println!("cargo:rustc-env=SQYRE_VERSION={version}");
}
