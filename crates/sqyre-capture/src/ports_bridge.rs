//! Frames the portal ScreenCast stream has delivered since the process started.

/// Frames the portal ScreenCast stream has delivered since the process
/// started (a frame-rate diagnostic); 0 without portal capture.
pub fn portal_stream_frames() -> u64 {
    #[cfg(all(target_os = "linux", feature = "portal-capture"))]
    {
        crate::linux::wayland::stream0_frame_count()
    }
    #[cfg(not(all(target_os = "linux", feature = "portal-capture")))]
    {
        0
    }
}
