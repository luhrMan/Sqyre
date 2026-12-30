//! Panic containment for OS FFI callbacks (Win32 wndprocs / enum procs, …).
//!
//! Unwinding across `extern "system"` is undefined and typically aborts. Call
//! [`catch_ffi`] around callback bodies so a Rust panic is logged via diag and
//! the callback returns a safe fallback instead.

/// Run `f` inside `catch_unwind`. On panic: mark the site, note it, return `fallback`.
pub fn catch_ffi<R>(site: &str, fallback: R, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(v) => v,
        Err(_) => {
            crate::diag::mark_site(site);
            crate::diag::note(
                sqyre_domain::LogType::Application.failed(),
                &format!("ffi panic at {site}"),
            );
            fallback
        }
    }
}
