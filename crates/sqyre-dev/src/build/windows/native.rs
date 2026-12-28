use std::path::Path;

use super::super::{copy, target_dir, tool, BuildError};
use super::CARGO_BUILD;

pub(super) fn build(root: &Path, exe: &Path) -> Result<(), BuildError> {
    tool::run(
        tool::cargo(root)
            .args(CARGO_BUILD)
            .args(tool::cargo_flags()),
    )?;
    Ok(copy(&target_dir(root).join("dist/sqyre.exe"), exe)?)
}
