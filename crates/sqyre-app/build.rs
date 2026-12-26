//! Embed Windows PE icon / version resources for `sqyre.exe`, and stamp
//! `SQYRE_VERSION`, which the updater compares with the newest release.
//!
//! Explorer and shortcuts use the RT_GROUP_ICON in the executable, not the
//! runtime egui window icon from the SVG. The build script cannot call the
//! crate env module, so the target OS is read here.

fn main() {
    let version = stamp_version();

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
    res.set("FileVersion", &version);
    res.set("ProductVersion", &version);
    let number = windows_version(&version);
    res.set_version_info(winresource::VersionInfo::FILEVERSION, number);
    res.set_version_info(winresource::VersionInfo::PRODUCTVERSION, number);
    if let Err(err) = res.compile() {
        panic!("embed Windows icon resource: {err}");
    }
}

/// The `RELEASE_VERSION` variable, else the workspace version marked `-dev`: a
/// development build, which never updates itself.
fn stamp_version() -> String {
    println!("cargo:rerun-if-env-changed=RELEASE_VERSION");
    #[expect(
        clippy::disallowed_methods,
        reason = "the build script cannot call the crate env module"
    )]
    let given = std::env::var("RELEASE_VERSION").ok();
    let version = given
        .map(|version| version.trim().to_string())
        .filter(|version| !version.is_empty())
        .unwrap_or_else(|| concat!(env!("CARGO_PKG_VERSION"), "-dev").to_string());
    println!("cargo:rustc-env=SQYRE_VERSION={version}");
    version
}

/// `MAJOR.MINOR.PATCH` as Windows packs it: 16 bits each, then a zero build number.
fn windows_version(version: &str) -> u64 {
    let numbers = version.trim_end_matches("-dev").split('.');
    numbers
        .map(|number| {
            number
                .parse::<u16>()
                .unwrap_or_else(|err| panic!("version {version}: {err}"))
        })
        .chain(std::iter::repeat(0))
        .take(4)
        .fold(0, |packed, number| packed << 16 | u64::from(number))
}
