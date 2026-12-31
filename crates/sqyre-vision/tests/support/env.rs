//! Environment reads for these tests: only here.

/// Whether `switch` asks a golden test to rewrite its files instead of comparing.
#[expect(
    clippy::disallowed_methods,
    reason = "the tests' env module is the one place that reads the environment"
)]
pub fn update_goldens(switch: &str) -> bool {
    std::env::var_os(switch).is_some()
}
