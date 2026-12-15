//! Waits a run blocks on: a continue chord and a Prompt's answers.
//!
//! Every wait returns promptly when the run is stopped
//! (`docs/examples/runtime/waiting-actions.md`). A stop is how a wait ends,
//! not an error, so it is an outcome.

use crate::{BackendCause, StopSignal};
use sqyre_next_domain::{Key, KeyError, PromptQuestion};
use thiserror::Error;

/// How a wait ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WaitOutcome<T> {
    /// It got what it waited for.
    Done(T),
    /// The run was stopped first.
    Stopped,
}

/// One chord a wait listens for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChordWait {
    pub keys: Vec<Key>,
    /// Held down, the chord fires again and again (Navigate Key).
    pub hold_repeat: bool,
}

/// Why a chord wait could not run.
#[derive(Debug, Clone, Error)]
pub enum WaitError {
    #[error("key wait: no chord to wait for")]
    NoChords,
    /// A chord is one the wait may not take (the failsafe).
    #[error("key wait: a chord is not allowed")]
    Chord(#[source] KeyError),
    /// Nothing here can end this wait: no global keys, or several chords
    /// where only a single continue signal reaches Sqyre.
    #[error("key wait: global keys are not available here")]
    Unavailable,
    /// The hook backend failed; `op` names the step.
    #[error("key wait failed: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Blocks until one of a set of chords is pressed.
pub trait ContinueWaiter: Send + Sync {
    /// The index of the chord pressed. The keys themselves always
    /// reach the focused app too: the hooks are passive, so no
    /// wait can hold a chord back.
    fn wait_for_chord(
        &self,
        chords: &[ChordWait],
        stop: &StopSignal,
    ) -> Result<WaitOutcome<usize>, WaitError>;
}

/// How a Prompt ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptOutcome {
    /// One answer per question, in order.
    Answered(Vec<String>),
    /// The user cancelled: the run stops.
    Cancelled,
    /// The run was stopped first.
    Stopped,
}

/// Why a Prompt could not be shown.
#[derive(Debug, Clone, Error)]
pub enum PromptError {
    #[error("prompts are not available here")]
    Unsupported,
    #[error("the prompt could not be shown: {op}")]
    Backend {
        op: &'static str,
        #[source]
        source: BackendCause,
    },
}

/// Asks the user a Prompt's questions and blocks for the answers.
pub trait RunPrompt: Send + Sync {
    fn ask(
        &self,
        message: &str,
        questions: &[PromptQuestion],
        stop: &StopSignal,
    ) -> Result<PromptOutcome, PromptError>;
}
