use std::path::Path;

use super::super::docker::{self, Image};
use super::super::{create_dir, tool, BuildError};
use super::CARGO_BUILD;

const IMAGE: Image = Image {
    name: "sqyre-windows-cross",
    context: "scripts/windows",
    stage: None,
};
const TARGET: &str = "x86_64-pc-windows-gnu";
/// The crates the container downloads; a devcontainer's own are out of its reach.
const CARGO_HOME: &str = ".cache/cargo";

pub(super) fn build(root: &Path, exe: &Path) -> Result<(), BuildError> {
    IMAGE.ensure(root)?;
    create_dir(&root.join(CARGO_HOME))?;
    create_dir(&root.join("target"))?;
    let workspace = docker::WORKSPACE;
    let stripped = exe.strip_prefix(root).unwrap_or(exe);
    tool::run(
        docker::run_in_checkout(root)?
            .args(["-e", "HOME=/tmp"])
            .args(["-e", &format!("CARGO_HOME={workspace}/{CARGO_HOME}")])
            .args(["-e", &format!("CARGO_TARGET_DIR={workspace}/target")])
            .args(["-e", "CARGO_INCREMENTAL=1", "-e", "RELEASE_VERSION"])
            .args([IMAGE.name, "cargo"])
            .args(CARGO_BUILD)
            .args(["--target", TARGET])
            .args(tool::cargo_flags()),
    )?;
    tool::run(
        docker::run_in_checkout(root)?
            .args([IMAGE.name, "x86_64-w64-mingw32-strip", "--strip-unneeded"])
            .arg("-o")
            .arg(stripped)
            .arg(format!("target/{TARGET}/dist/sqyre.exe")),
    )
}
