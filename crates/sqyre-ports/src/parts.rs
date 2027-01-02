//! Optional parts: what Sqyre can do without, installed when the user asks.

use std::path::Path;

use crate::BackendCause;

/// One optional part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionalPart {
    /// The models OCR reads text with.
    TextRecognition,
    /// The font that draws emojis in colour.
    ColourEmojis,
}

impl OptionalPart {
    pub const ALL: &'static [Self] = &[Self::TextRecognition, Self::ColourEmojis];
}

/// The optional parts on this computer. All but `is_installed` may take long.
pub trait OptionalParts: Send + Sync {
    fn is_installed(&self, part: OptionalPart) -> bool;

    /// Download what `part` needs, check it and put it in place.
    fn install(&self, part: OptionalPart) -> Result<(), BackendCause>;

    /// Put `file`, which the user downloaded, in place: one of the files of
    /// a part, told by what it holds.
    fn add_file(&self, file: &Path) -> Result<(), BackendCause>;

    fn remove(&self, part: OptionalPart) -> Result<(), BackendCause>;

    /// The font of the colour emojis, when it is installed and sound.
    fn emoji_font(&self) -> Option<Vec<u8>>;
}
