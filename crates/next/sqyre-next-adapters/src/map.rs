//! A kept crate's error, as a port error's source.

use sqyre_next_ports::BackendCause;
use std::sync::Arc;

/// A kept crate's error, as a port error's source.
pub(crate) fn cause(e: impl std::error::Error + Send + Sync + 'static) -> BackendCause {
    Arc::new(e)
}

#[cfg(test)]
mod tests;
