//! X11 backends: capture, focus, selection grab, marks, XTest input, RECORD input watch.
//!
//! [`display`] and [`window`] are public so `sqyre-overlay` builds its button
//! windows on the same connection and window helpers.

pub(crate) mod capture;
pub mod display;
pub(crate) mod errors;
pub(crate) mod focus;
pub(crate) mod grab;
pub(crate) mod input;
pub(crate) mod marks;
pub mod record;
pub(crate) mod secondary;
pub(crate) mod selection_cover;
pub mod window;

/// Each backend opens or returns an error, never panics, with or without an
/// X server (headless CI has none).
#[cfg(test)]
#[test]
fn backends_open_or_fail_without_panicking() {
    use crate::marks::Marks as _;
    use sqyre_ports::outline_geometry::MarkFill;
    let _ = capture::X11Capturer::open();
    let _ = grab::X11SelectionGrab::open();
    for fill in [MarkFill::Solid, MarkFill::Wash] {
        let _ = marks::X11Marks::open(fill, sqyre_domain::Rgb::new(255, 200, 0))
            .and_then(|mut marks| marks.add());
    }
}
