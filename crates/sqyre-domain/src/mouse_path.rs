//! A mouse path: a recorded movement of the mouse, as steps from where it
//! starts. The steps are kept in the path's own file, not in `db.yaml`.

use crate::{FieldId, Unused};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use thiserror::Error;

/// One step of a mouse path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathStep {
    /// The time since the step before, in milliseconds.
    pub ms: u32,
    /// How far right the mouse went since the step before, in desktop pixels.
    pub dx: i32,
    /// How far down the mouse went since the step before, in desktop pixels.
    pub dy: i32,
}

/// Why a mouse path's file gave no steps.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TrackError {
    #[error("the mouse path's file is missing")]
    Missing,
    #[error("the mouse path's file can't be read: {0}")]
    Io(std::io::ErrorKind),
    #[error("the mouse path's file is too large ({len} bytes; the most is {max})")]
    TooLarge { len: u64, max: u64 },
    #[error("the mouse path's file must begin with the line \u{201c}{expected}\u{201d}")]
    Header { expected: &'static str },
    #[error("line {line} of the mouse path's file is not three whole numbers")]
    Line { line: usize },
}

/// A mouse path's steps, or why its file gave none. Shared, as the library
/// is cloned for each preview.
pub type Track = Result<Arc<[PathStep]>, TrackError>;

fn not_loaded() -> Track {
    Err(TrackError::Missing)
}

/// A recorded movement of the mouse, followed step by step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct MousePath {
    /// Read from the path's file when the library loads.
    #[serde(skip, default = "not_loaded")]
    pub track: Track,
}

impl Default for MousePath {
    fn default() -> Self {
        Self {
            track: Ok(Arc::from([])),
        }
    }
}

impl Unused for MousePath {
    fn unused(&self, _: FieldId<Self>) -> bool {
        false
    }
}
