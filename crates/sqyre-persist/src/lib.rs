//! The Sqyre library: where its data folder is, and the macros and programs
//! it stores there.
//!
//! Paths are values. A [`Home`] gives the [`ConfigDir`] that holds the
//! data-folder pointer and the default [`DataDir`]; whatever reads or
//! writes data is handed the `DataDir`, so nothing in the process decides
//! the folder behind its back.

#![forbid(unsafe_code)]

mod backup;
mod broken;
mod db;
mod dirs;
mod env;
mod error;
mod files;
mod fs;
mod handle;
mod history;
mod library;
mod op;
pub mod settings;

pub use backup::{BackupError, Backups, OpenedBackup, RestoreMode};
pub use broken::{BrokenEntry, EntryError};
pub use db::{DbError, EncodeError, MAX_DB_YAML_BYTES};
pub use dirs::{
    ConfigDir, DataDir, Home, InstanceLock, APP_DIR_NAME, APP_ID, DB_FILE, POINTER_FILE,
};
pub use error::{PersistError, Result};
pub use files::{prune_trash, FileAction, FileError, TRASH_KEEP_DAYS};
pub use handle::{
    Checked, LibraryHandle, LiveHolders, SaveError, Saves, SeedHubError, SeedTemporaryError, Writer,
};
pub use history::{UndoState, UNDO_LIMIT};
pub use library::{Library, MacroCheck};
pub use op::{
    ChangeReport, CommitError, Draft, Entity, Held, InItem, InMacro, InProgram, InTree, Made,
    MaskImage, OfProgram, Op, PicturedItem, ProgramIconImage, Replace, Target, VariantImage,
};
pub use settings::{
    default_quick_access_hub_button, repair_quick_access_hub, ActionColorPrefs, DataSettings,
    HotkeyWhileRunning, ListSort, OverlaySettings, PanicKey, Retained, RetainedChoice,
    RuntimeSettings, Settings, SettingsError, SoundSettings, UiDensity, UiFontFamily, UiSettings,
    UnusableRow, DEFAULT_PANIC_KEY, SETTINGS_FILE,
};
