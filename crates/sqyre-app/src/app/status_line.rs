//! The status line under the toolbar Run button, shared with run workers.

use parking_lot::Mutex;
use sqyre_ui::widgets::status_banner::user_error_detail;
use std::borrow::Cow;
use std::sync::Arc;

/// A user operation that failed; `Display` is the status-line text,
/// `"{op} failed: {detail}"`.
#[derive(Debug, thiserror::Error)]
#[error("{op} failed: {detail}")]
pub(crate) struct OpError {
    op: Cow<'static, str>,
    detail: String,
}

impl OpError {
    /// `cause` is shortened to its first line for the status line.
    pub(crate) fn new(op: impl Into<Cow<'static, str>>, cause: impl std::fmt::Display) -> Self {
        Self {
            op: op.into(),
            detail: user_error_detail(cause),
        }
    }
}

/// Handle to the status line; clones share the same text.
#[derive(Clone, Default)]
pub(crate) struct StatusLine(Arc<Mutex<String>>);

impl StatusLine {
    /// Show a progress or success message.
    pub(crate) fn set_ok(&self, msg: impl std::fmt::Display) {
        *self.0.lock() = msg.to_string();
    }

    /// Show a failed operation.
    pub(crate) fn set_err(&self, e: &OpError) {
        *self.0.lock() = e.to_string();
    }

    pub(crate) fn text(&self) -> String {
        self.0.lock().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failures_read_op_failed_with_the_first_line_of_the_cause() {
        let line = StatusLine::default();
        line.clone()
            .set_err(&OpError::new("Save macro", "disk full\n  at db.yaml"));
        assert_eq!(line.text(), "Save macro failed: disk full");
        line.set_ok("Saved.");
        assert_eq!(line.text(), "Saved.");
    }
}
