//! Cue sounds: short sounds that say something happened.

/// What a cue sound says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cue {
    /// A macro ran to its end.
    Finish,
    /// Something was added.
    Add,
    /// Something was deleted.
    Delete,
}

/// Plays cue sounds.
pub trait CuePlayer: Send + Sync {
    /// Play `cue` at `volume` (0 to 1) to its end: from `file`, or the
    /// built-in sound when that is blank. A cue that cannot play is
    /// logged and nothing else: no work waits on a sound.
    fn play(&self, cue: Cue, volume: f32, file: &str);
}
