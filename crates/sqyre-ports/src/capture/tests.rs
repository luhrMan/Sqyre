use super::*;
use crate::test_support::{FixedMonitors, SolidCapturer};
use std::num::NonZeroU32;

#[test]
fn only_not_ready_is_retryable() {
    for r in [
        NotReady::AwaitingPermission,
        NotReady::AwaitingFirstFrame,
        NotReady::NoFrameYet,
        NotReady::StreamRestarting,
    ] {
        assert!(CaptureError::from(r).is_retryable(), "{r:?}");
    }
    assert!(!CaptureError::Unsupported.is_retryable());
    assert!(!CaptureError::NoSavedScreen.is_retryable());
}

#[test]
fn a_backend_error_keeps_its_cause() {
    let io = std::io::Error::other("bad match");
    let err = CaptureError::Backend {
        op: "XGetImage",
        source: std::sync::Arc::new(io),
    };
    assert_eq!(err.to_string(), "screen capture failed: XGetImage");
    let source = std::error::Error::source(&err).expect("cause");
    assert_eq!(source.to_string(), "bad match");
}

#[test]
fn an_area_is_clamped_to_the_desktop() {
    let desktop = DesktopRect::new(0, 0, 100, 100);
    assert_eq!(
        clamp_area(DesktopRect::new(90, 90, 20, 20), Some(desktop)).ok(),
        Some(DesktopRect::new(90, 90, 10, 10))
    );
    assert!(matches!(
        clamp_area(DesktopRect::new(200, 200, 5, 5), Some(desktop)),
        Err(CaptureError::OutsideDesktop { .. })
    ));
    assert!(matches!(
        clamp_area(DesktopRect::new(5, 5, 0, 5), Some(desktop)),
        Err(CaptureError::EmptyArea { .. })
    ));
    assert_eq!(
        clamp_area(DesktopRect::new(200, 200, 5, 5), None).ok(),
        Some(DesktopRect::new(200, 200, 5, 5))
    );
}

#[test]
fn capture_area_clamps_then_captures() {
    let capturer = SolidCapturer::new(DesktopRect::new(0, 0, 50, 40), [9, 8, 7]);
    let cap = capture_area(
        &capturer,
        DesktopRect::new(40, 30, 20, 20),
        Freshness::Latest,
    )
    .expect("capture");
    assert_eq!(cap.rect, DesktopRect::new(40, 30, 10, 10));
    assert_eq!((cap.image.width(), cap.image.height()), (10, 10));
    assert_eq!(cap.image.pixel(3, 3), Some([9, 8, 7]));
    let again = capture_area(
        &capturer,
        DesktopRect::new(40, 30, 20, 20),
        Freshness::Fresh,
    )
    .expect("capture");
    assert_ne!(cap.frame, again.frame, "a fresh capture is a new frame");
}

#[test]
fn a_solid_desktop_refuses_a_capture_outside_it() {
    let capturer = SolidCapturer::new(DesktopRect::new(0, 0, 50, 40), [9, 8, 7]);
    assert!(matches!(
        capturer.capture(DesktopRect::new(60, 0, 1, 1), Freshness::Latest),
        Err(CaptureError::OutsideDesktop { .. })
    ));
    assert!(matches!(
        capturer.capture(DesktopRect::new(10, 10, 0, 5), Freshness::Latest),
        Err(CaptureError::EmptyArea { .. })
    ));
}

#[test]
fn a_layout_offers_at_least_one_monitor() {
    let none = FixedMonitors::new(Vec::new());
    assert_eq!(none.count(), 1);
    assert_eq!(none.primary_resolution(), None);
    let one = FixedMonitors::new(vec![DesktopRect::new(0, 0, 1920, 1080)]);
    assert_eq!(one.count(), 1);
    assert_eq!(
        one.primary_resolution(),
        Some(Resolution::new(
            NonZeroU32::new(1920).expect("w"),
            NonZeroU32::new(1080).expect("h")
        ))
    );
}

#[test]
fn session_warnings_say_what_capture_needs() {
    assert!(SessionWarning::PortalOnly.to_string().contains("portal"));
    assert!(SessionWarning::NoBackend.to_string().contains("XWayland"));
}
