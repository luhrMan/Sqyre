use super::*;
use sqyre_next_ports::{CaptureSession, CursorSource, MonitorLayout};

#[test]
fn session_actions_reach_the_capturer() {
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
    let _ = capture.monitors();
}

/// The old ports capture-status façade still answers until that crate is
/// deleted: idle defaults, then installed hooks.
#[test]
fn old_capture_status_hooks_still_answer() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks::default());
    assert!(!sqyre_ports::shared_capturer_open_may_block());
    assert!(!sqyre_ports::portal_screencast_granted());

    let revoked = Arc::new(AtomicBool::new(false));
    let overlay = Arc::new(AtomicBool::new(false));
    sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks {
        open_may_block: Some(Arc::new(|| true)),
        is_opening: Some(Arc::new(|| true)),
        capturer_ready: Some(Arc::new(|| true)),
        capturer_dead: Some(Arc::new(|| true)),
        screencast_granted: Some(Arc::new(|| true)),
        input_ready: Some(Arc::new(|| true)),
        pipewire_waking: Some(Arc::new(|| true)),
        session_warning: Some(Arc::new(|| Some("warn".into()))),
        portal_cursor: Some(Arc::new(|| Some((1, 2)))),
        desktop_cursor: Some(Arc::new(|| Some((3, 4)))),
        preferred_monitors: Some(Arc::new(|| {
            vec![sqyre_ports::DesktopRect::new(0, 0, 10, 10)]
        })),
        request_screencast_picker: Some(Arc::new(|| {})),
        revoke_grants: Some({
            let hits = Arc::clone(&revoked);
            Arc::new(move || hits.store(true, Ordering::SeqCst))
        }),
        nudge_after_ui_hide: Some(Arc::new(|| {})),
        release_frame_cache: Some(Arc::new(|| {})),
        release_idle_frame_cache: Some(Arc::new(|_| Some(std::time::Duration::from_secs(1)))),
        set_pipewire_suspend: Some(Arc::new(|_| {})),
        set_overlay_in_detection: Some({
            let hits = Arc::clone(&overlay);
            Arc::new(move |_| hits.store(true, Ordering::SeqCst))
        }),
        portal_stream_frames: Some(Arc::new(|| 7)),
    });

    assert!(sqyre_ports::shared_capturer_open_may_block());
    assert!(sqyre_ports::shared_capturer_is_opening());
    assert!(sqyre_ports::shared_capturer_ready());
    assert!(sqyre_ports::shared_capturer_dead());
    assert!(sqyre_ports::portal_screencast_granted());
    assert!(sqyre_ports::portal_input_ready());
    assert!(sqyre_ports::pipewire_stream_waking());
    assert_eq!(
        sqyre_ports::linux_session_capture_warning().as_deref(),
        Some("warn")
    );
    assert_eq!(sqyre_ports::portal_cursor_position(), Some((1, 2)));
    assert_eq!(sqyre_ports::desktop_cursor_position(), Some((3, 4)));
    assert_eq!(sqyre_ports::preferred_monitor_rects().len(), 1);
    sqyre_ports::request_portal_screencast_picker();
    sqyre_ports::revoke_portal_grants();
    sqyre_ports::nudge_portal_capture_after_ui_hide();
    sqyre_ports::release_capture_frame_cache();
    assert!(
        sqyre_ports::release_idle_capture_frame_cache(std::time::Duration::from_secs(1)).is_some()
    );
    sqyre_ports::set_pipewire_suspend_on_idle(true);
    sqyre_ports::set_overlay_buttons_in_detection(true);
    assert_eq!(sqyre_ports::portal_stream_frame_count(), 7);
    assert!(revoked.load(Ordering::SeqCst));
    assert!(overlay.load(Ordering::SeqCst));

    sqyre_ports::install_capture_status(sqyre_ports::CaptureStatusHooks::default());
}
