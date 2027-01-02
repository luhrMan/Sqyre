//! Why a run failed. Break, Continue and a stop are not errors: they are how
//! a run's flow goes, and never leave it as an `Err`.

use crate::{CoordError, FileError};
use sqyre_domain::{
    kind, ActionType, AtlasMemberFault, CountError, EntityId, EntityName, KeyError, ResolveError,
};
use sqyre_ports::{FocusError, InputError, LookupError, OcrError, PromptError, WaitError};
use sqyre_validate::ValidateError;
use std::num::NonZeroU32;
use std::sync::Arc;
use thiserror::Error;

/// Why a run failed.
#[derive(Debug, Error)]
pub enum RunError {
    #[error("no macro named {name}")]
    MissingMacro { name: EntityName<kind::Macro> },
    /// The library checked the macro and it cannot run.
    #[error("macro {name} cannot run")]
    InvalidMacro {
        name: EntityName<kind::Macro>,
        #[source]
        source: Arc<ValidateError>,
    },
    #[error("macro {name} has no root loop")]
    NoRoot { name: EntityName<kind::Macro> },
    /// Run Macro would run a macro already running: the stack, outermost
    /// first, ending with the macro it would run again.
    #[error("Run Macro would run {} again", stack.last().map(EntityName::as_str).unwrap_or_default())]
    Cycle { stack: Vec<EntityName<kind::Macro>> },
    /// Run Macro would nest deeper than the run options allow.
    #[error("Run Macro nests deeper than {max} macros")]
    DepthExceeded { max: NonZeroU32 },
    /// A defect in Sqyre ended the run, not the macro.
    #[error("Sqyre failed while running {name}: {message}")]
    Panicked {
        name: EntityName<kind::Macro>,
        message: String,
    },
    /// One action failed.
    #[error("{} in {macro_} failed", kind.label())]
    Action {
        macro_: EntityName<kind::Macro>,
        action: EntityId<kind::Action>,
        kind: ActionType,
        #[source]
        source: Box<ActionError>,
    },
}

impl RunError {
    /// The error a launch or a Run Macro gives when `name` cannot be looked
    /// up: every origin gives the same one.
    pub(crate) fn lookup(name: EntityName<kind::Macro>, error: LookupError) -> Self {
        match error {
            LookupError::Missing => Self::MissingMacro { name },
            LookupError::Invalid { name, source } => Self::InvalidMacro { name, source },
        }
    }
}

/// Why one action failed.
#[derive(Debug, Error)]
pub enum ActionError {
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    #[error(transparent)]
    Count(#[from] CountError),
    #[error(transparent)]
    Coord(#[from] CoordError),
    #[error(transparent)]
    File(#[from] FileError),
    #[error(transparent)]
    Key(#[from] KeyError),
    #[error(transparent)]
    Input(#[from] InputError),
    #[error(transparent)]
    Focus(#[from] FocusError),
    #[error(transparent)]
    Wait(#[from] WaitError),
    #[error(transparent)]
    Prompt(#[from] PromptError),
    #[error(transparent)]
    Ocr(#[from] OcrError),
    #[error(transparent)]
    Atlas(#[from] AtlasMemberFault<CoordError>),
    #[error("the Prompt asks no question")]
    NoQuestions,
    #[error("the Prompt got {got} answers to {asked} questions")]
    PromptAnswers { asked: usize, got: usize },
    #[error("the path has no start point, and the system can't tell where the mouse is")]
    NoCursor,
    #[error("no window was focused before this one")]
    NoPreviousWindow,
    #[error("the variable {name} is not set")]
    Unset { name: EntityName<kind::Variable> },
    #[error("the variable {name} does not hold a colour")]
    NotAColour { name: EntityName<kind::Variable> },
    #[error("the colour is not set")]
    NoColour,
    #[error("For Each Row needs a source")]
    NoRowSource,
    #[error("source {index} has {lines} lines, fewer than the first source's {need}")]
    ShortRowSource {
        index: usize,
        lines: usize,
        need: usize,
    },
    #[error("For Each Cell needs a range of search-area cells")]
    NoCells,
    #[error("Navigate Key runs only inside Navigate Select")]
    NavigateKeyOutside,
    #[error("Navigate Select has no chord to wait for")]
    NoNavChords,
    #[error("atlas {atlas} has no member to walk")]
    EmptyAtlas { atlas: EntityName<kind::Atlas> },
    /// The member a Navigate Select starts at is not in its atlas.
    #[error("the start is not a member of atlas {atlas}")]
    NotInAtlas { atlas: EntityName<kind::Atlas> },
}

/// How an action failed: in itself, or in a macro it ran (which already
/// names its own action).
#[derive(Debug)]
pub(crate) enum Failure {
    Action(Box<ActionError>),
    Run(RunError),
}

impl<E: Into<ActionError>> From<E> for Failure {
    fn from(e: E) -> Self {
        Self::Action(Box::new(e.into()))
    }
}
