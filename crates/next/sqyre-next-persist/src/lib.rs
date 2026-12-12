//! The Sqyre library: where its data folder is, and what it stores there.
//!
//! Paths are values. A [`Home`] gives the [`ConfigDir`] that holds the
//! data-folder pointer and the default [`DataDir`]; whatever reads or
//! writes data is handed the `DataDir`, so nothing in the process decides
//! the folder behind its back.

#![forbid(unsafe_code)]

mod dirs;
mod env;
mod error;
mod fs;

pub use dirs::{ConfigDir, DataDir, Home, APP_DIR_NAME, APP_ID, DB_FILE, POINTER_FILE};
pub use error::{PersistError, Result};
