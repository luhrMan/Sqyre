//! Embed Windows PE icon / version resources for `sqyre-next.exe`.
//!
//! Explorer and shortcuts use the RT_GROUP_ICON in the executable, not the
//! runtime egui window icon from the SVG. The build script cannot call the
//! crate env module, so the target OS is read here.

fn main() {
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
    res.set("OriginalFilename", "sqyre-next.exe");
    if let Err(err) = res.compile() {
        panic!("embed Windows icon resource: {err}");
    }
}
