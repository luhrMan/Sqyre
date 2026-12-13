//! Runs a checked macro over the run's ports (`structure/README.md`,
//! `next-run` steps 3 and 4).
//!
//! The executor runs only a [`RunnableMacro`](sqyre_next_validate::RunnableMacro),
//! the one the library checked. A run's state (its variables, the Run Macro
//! stack, the window it focused last) is the executor's own: the macro is
//! never written. Every service arrives in the [`RunKit`] as a ports value,
//! so the executor names no OS and no kept crate.

#![forbid(unsafe_code)]

mod clock;
mod coords;
mod detect;
mod error;
mod files;
mod flow;
mod input;
mod kit;
mod navigate;
mod run;
mod text;

#[cfg(test)]
mod test_support;

pub use clock::{Clock, SystemClock};
pub use coords::CoordError;
pub use error::{ActionError, RunError};
pub use files::FileError;
pub use kit::{Launch, RunKit, RunServices};
pub use run::run;
