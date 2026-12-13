//! The environment this crate reads: only here.

/// Whether `SQYRE_DIAG` asks for diag files (`1`, `true` or `yes`).
pub(crate) fn diag_files_requested() -> bool {
    #[expect(
        clippy::disallowed_methods,
        reason = "the crate's env module is the one place that reads the environment"
    )]
    let value = std::env::var("SQYRE_DIAG");
    matches!(value.as_deref(), Ok("1" | "true" | "yes"))
}
