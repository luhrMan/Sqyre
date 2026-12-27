//! `make windows`: `bin/sqyre.exe`, cross-compiled in the MinGW image, or built
//! directly on Windows.

use std::path::Path;

use super::{bin_dir, ocr_models, BuildError};

#[cfg(not(windows))]
mod cross;
#[cfg(windows)]
mod native;

#[cfg(not(windows))]
use cross::build;
#[cfg(windows)]
use native::build;

const CARGO_BUILD: [&str; 7] = [
    "build",
    "-p",
    "sqyre-app",
    "--bin",
    "sqyre",
    "--profile",
    "dist",
];

pub(crate) fn run(root: &Path) -> Result<(), BuildError> {
    ocr_models::ensure(root)?;
    let exe = bin_dir(root)?.join("sqyre.exe");
    build(root, &exe)?;
    println!("Windows binary: {}", exe.display());
    Ok(())
}
