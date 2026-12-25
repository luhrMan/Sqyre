//! Windows backends: capture, focus, selection grab, marks.

pub(crate) mod capture;
pub(crate) mod console;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod marks;

/// Each backend opens or returns an error, never panics.
#[cfg(test)]
#[test]
fn backends_open_or_fail_without_panicking() {
    let _ = capture::OsCapturer::open();
    let _ = grab::SelectionGrab::open();
    let _ = marks::OsMarkSurface::open(4);
}
