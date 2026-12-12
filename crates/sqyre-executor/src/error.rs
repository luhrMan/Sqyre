use sqyre_domain::ResolveError;
use sqyre_match::MatchError;
use sqyre_ports::{AutomationError, CaptureError, PortError};
use thiserror::Error;

/// Control-flow signal consumed by loop / foreach / while / imagesearch.
///
/// **Not a failure.** This deliberately does NOT implement `std::error::Error`;
/// it is transported inside [`ExecError::Flow`] only so `?` can unwind it, and
/// callers unwrap it at loop boundaries. Keep control flow out of the error
/// `source()` chain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlowSignal {
    Break,
    Continue,
    Stopped,
}

impl std::fmt::Display for FlowSignal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Break => "break",
            Self::Continue => "continue",
            Self::Stopped => "stopped",
        })
    }
}

/// Image Search per-variant failure: template load (icon cache / decode) or
/// template matching. Keeps [`MatchError`] intact instead of erasing it to a
/// `String` at the point it's produced.
#[derive(Debug, Error)]
pub enum SearchError {
    #[error("{0}")]
    Template(String),
    #[error(transparent)]
    Match(#[from] MatchError),
}

#[derive(Debug, Error)]
pub enum ExecError {
    /// Control-flow signal transported by `?`; unwrapped at loop boundaries,
    /// not a real failure (see [`FlowSignal`]). Not a `source()`.
    #[error("{0}")]
    Flow(FlowSignal),
    #[error(transparent)]
    Capture(#[from] CaptureError),
    #[error(transparent)]
    Automation(#[from] AutomationError),
    #[error(transparent)]
    Search(#[from] SearchError),
    #[error(transparent)]
    Port(#[from] PortError),
    /// `{name}`-reference resolution / scalar coercion failure.
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    /// Run Macro named a macro that does not validate; it is not run.
    #[error("run macro: macro {name:?} is invalid")]
    InvalidMacro {
        name: String,
        #[source]
        source: sqyre_validate::ValidateError,
    },
    /// Domain / macro-configuration failure with no typed port error behind it.
    #[error("{0}")]
    Message(String),
}

/// `?`-transport for [`FlowSignal`]; intentionally not `#[from]` so it is not
/// exposed as an error `source`.
impl From<FlowSignal> for ExecError {
    fn from(signal: FlowSignal) -> Self {
        Self::Flow(signal)
    }
}

pub type Result<T> = std::result::Result<T, ExecError>;
