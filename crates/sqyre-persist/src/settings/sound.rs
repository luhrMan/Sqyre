//! Audible cue preferences.

use super::bounds;
use serde::{Deserialize, Serialize};

/// Cue sounds for runs and for adding or deleting things.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct SoundSettings {
    /// Play a cue when a top-level macro run finishes.
    #[field(section = "Cues")]
    pub play_finish_sound: bool,
    /// Play a cue when macros, actions or catalog entities are added.
    pub play_add_sound: bool,
    /// Play a cue when macros, actions or catalog entities are deleted.
    pub play_delete_sound: bool,
    /// Playback volume, from 0.0 to 1.0.
    #[field(kind = Bounded(bounds::SOUND_VOLUME))]
    pub sound_volume: f64,
    /// Custom finished-run cue file (empty = built-in).
    #[field(skip)]
    pub finish_sound_file: String,
    /// Custom add cue file (empty = built-in).
    #[field(skip)]
    pub add_sound_file: String,
    /// Custom delete cue file (empty = built-in).
    #[field(skip)]
    pub delete_sound_file: String,
}

impl Default for SoundSettings {
    fn default() -> Self {
        Self {
            play_finish_sound: true,
            play_add_sound: true,
            play_delete_sound: true,
            sound_volume: 0.25,
            finish_sound_file: String::new(),
            add_sound_file: String::new(),
            delete_sound_file: String::new(),
        }
    }
}

impl sqyre_domain::Unused for SoundSettings {}
