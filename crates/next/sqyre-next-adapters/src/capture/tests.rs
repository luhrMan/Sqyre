use super::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// The kept status hooks the new tree still routes through the old
/// ports global: the probe's grant revoke and the overlay
/// buttons-in-detection publishing land on the installed hooks (the
/// session's other actions go to the kept capture crate directly).
/// Hooks are restored to the defaults afterwards, as the old tree's
/// own status tests do.
#[test]
fn routed_status_actions_reach_the_kept_hooks() {
    let revoked = Arc::new(AtomicBool::new(false));
    let overlay_in_detection = Arc::new(AtomicBool::new(false));
    sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks {
        revoke_grants: Some({
            let hits = Arc::clone(&revoked);
            Arc::new(move || hits.store(true, Ordering::SeqCst))
        }),
        set_overlay_in_detection: Some({
            let hits = Arc::clone(&overlay_in_detection);
            Arc::new(move |on| hits.store(on, Ordering::SeqCst))
        }),
        ..sqyre_ports::CaptureStatusHooks::default()
    });

    assert!(
        crate::revoke_portal_grants(),
        "revoke runs on this platform"
    );
    sqyre_ports::set_overlay_buttons_in_detection(true);
    // The session port over the same kept crate: every method runs.
    let capture = OsCapture::new();
    capture.revoke_grants();
    capture.nudge_after_ui_hide();
    capture.release_frame_cache();
    capture.set_suspend_on_idle(true);
    capture.request_screen_picker();
    let _ = capture.status();
    let _ = capture.cursor(CursorSource::Session);
    let _ = capture.cursor(CursorSource::Desktop);
    let _ = capture.release_idle_frame_cache(std::time::Duration::from_secs(1));
    let _ = capture.frames_delivered();

    sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks::default());

    assert!(revoked.load(Ordering::SeqCst), "revoke reached the hooks");
    assert!(
        overlay_in_detection.load(Ordering::SeqCst),
        "overlay-in-detection reached the hooks"
    );
}

#[test]
fn monitors_keep_the_kept_crates_slots_and_rects() {
    let slot = |index, x| sqyre_ports::MonitorSlot {
        index,
        rect: sqyre_ports::DesktopRect::new(x, 0, 1920, 1080),
    };
    let got = monitors(vec![slot(1, 0), slot(2, 1920), slot(0, 9)]);
    let want: Vec<(u32, DesktopRect)> = vec![
        (1, DesktopRect::new(0, 0, 1920, 1080)),
        (2, DesktopRect::new(1920, 0, 1920, 1080)),
    ];
    let got: Vec<(u32, DesktopRect)> = got.iter().map(|m| (m.slot.get(), m.rect)).collect();
    assert_eq!(got, want, "a slot 0 is not a monitor");
}
