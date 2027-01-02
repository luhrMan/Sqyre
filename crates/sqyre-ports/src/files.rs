//! Filesystem dialogs and folder reveal: the ports behind picking an
//! image or folder, and behind opening a program's folder. The window
//! list needs no port of its own: [`crate::WindowFocuser::list`] is the
//! one list every picker reads (I7's cousin on the desktop side).
//!
//! A pick blocks until the user answers or cancels, like a continue
//! wait: callers run it off the UI thread (a Job), never in a frame.

use crate::BackendCause;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// What a pick offers, as the dialog filters it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileFilter {
    /// Image files (an icon variant's image).
    Images,
    /// A `.zip` backup archive.
    Zip,
    /// An audio cue file.
    Audio,
    /// A file of an optional part.
    PartFiles,
}

impl FileFilter {
    /// The extensions the filter offers, lower-case without dots.
    pub fn extensions(self) -> &'static [&'static str] {
        match self {
            Self::Images => &["png", "jpg", "jpeg", "bmp"],
            Self::Zip => &["zip"],
            Self::Audio => &["mp3"],
            Self::PartFiles => &["onnx", "ttf"],
        }
    }

    /// The MIME types the filter offers (the Android document picker).
    pub fn mime_types(self) -> &'static [&'static str] {
        match self {
            Self::Images => &["image/png", "image/jpeg", "image/bmp"],
            Self::Zip => &["application/zip"],
            Self::Audio => &["audio/mpeg"],
            // Android knows no type for a model.
            Self::PartFiles => &["*/*"],
        }
    }
}

/// One pick as the caller words it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePickRequest {
    /// The dialog's title, as the asking surface words it.
    pub title: String,
    /// Where the dialog starts, where the platform honours one.
    pub start_dir: Option<PathBuf>,
    /// What the dialog offers.
    pub filter: FileFilter,
}

/// How a pick ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickOutcome {
    /// The chosen path.
    Picked(PathBuf),
    /// The user cancelled.
    Cancelled,
}

/// Why a pick did not answer.
#[derive(Debug, Error)]
pub enum FilePickError {
    /// This platform has no picker for the ask (a folder pick on
    /// Android, whose document trees `std::fs` cannot open).
    #[error("file picking is not available here")]
    Unsupported,
    /// The platform picker failed; the cause travels typed (I12).
    #[error("file picker failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Native file and folder pickers, blocking. A caller runs a pick on a
/// background job and adopts the answer on a later frame. A new pick
/// supersedes one still open, where the platform allows it.
pub trait FilePicker: Send + Sync {
    /// Pick one file the filter offers.
    fn pick_file(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError>;

    /// Pick one folder.
    fn pick_folder(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError>;
}

/// Delete `file`; one that is not there is no error.
pub fn remove_if_there(file: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(file) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        Ok(()) | Err(_) => Ok(()),
    }
}

/// Why a folder did not open.
#[derive(Debug, Error)]
pub enum RevealError {
    /// Nothing to reveal: the path was empty.
    #[error("nothing to open: the path is empty")]
    EmptyPath,
    /// The path does not exist.
    #[error("path does not exist: {path}")]
    NotFound { path: PathBuf },
    /// A file with no parent directory to show.
    #[error("path has no parent folder: {path}")]
    NoParent { path: PathBuf },
    /// This platform has no file manager to reveal in.
    #[error("opening folders is not available here")]
    Unsupported,
    /// The file manager failed to start; the cause travels typed (I12).
    #[error("opening the folder failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Opens a program's folder in the platform file manager: a directory
/// opens itself, a file opens the folder containing it (Windows
/// Explorer selects the file). On Android the path is a package name
/// and the target is its system App info screen
/// (`data-editor-forms.md`, Running program).
pub trait PathRevealer: Send + Sync {
    fn reveal(&self, path: &Path) -> Result<(), RevealError>;
}

/// Whether the desktop starts Sqyre when the user logs in.
pub trait LoginItem: Send + Sync {
    fn set(&self, on: bool) -> std::io::Result<()>;
}
