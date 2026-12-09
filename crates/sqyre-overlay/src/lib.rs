//! Floating macro overlay buttons (icon catalog: `sqyre_ui::icons::overlay`).
//!
//! Split from `sqyre-app` so overlay input/compositor work can iterate without
//! rebuilding the full desktop shell. Live buttons ship with `native-runtime`
//! (`overlay-buttons`). Fast local loop:
//! `cargo run -p sqyre-overlay --features sandbox --bin overlay_sandbox`.

#![cfg_attr(
    not(feature = "runtime"),
    allow(
        dead_code,
        reason = "editor builds compile button specs without the live hosts"
    )
)]

/// Positioned, styled overlay button face shared by the per-platform spec DTOs
/// (physical pixels, host-window/desktop coordinates).
///
/// `bg` is the fill RGBA. On ARGB faces this is real translucency. On the
/// 24-bit fallback alpha 0 = no fill (Shape punch-out from chrome ink only)
/// and any alpha > 0 paints opaque.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonFace {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub bg: [u8; 4],
    pub border: [u8; 4],
    pub border_width: f32,
    pub corner_radius: f32,
    pub icon_glyph: char,
    pub icon: [u8; 4],
    pub icon_hover: [u8; 4],
    /// Paint the static Sqyre brand S instead of [`Self::icon_glyph`].
    pub brand: bool,
}

#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod chooser_hit;
#[cfg(feature = "runtime")]
mod context_menu;
#[cfg(feature = "runtime")]
mod focus_gate;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "windows", test)
))]
mod fps_diag;
#[cfg(feature = "runtime")]
mod host_common;
#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod host_core;
#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod host_handle;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "windows", test)
))]
mod host_press;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "windows", test)
))]
mod hub_dismiss;
#[cfg(feature = "runtime")]
mod hub_fan;
#[cfg(feature = "runtime")]
mod hub_layout;
#[cfg(feature = "runtime")]
mod macro_overlay;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "windows", test)
))]
mod os_popup;
#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod pending_wake;
#[cfg(all(feature = "runtime", any(target_os = "linux", target_os = "windows")))]
mod popup_menu;

#[cfg(feature = "runtime")]
pub use hub_fan::{hub_fan_ease, HUB_FAN_ANIM_SECS};
#[cfg(feature = "runtime")]
pub use hub_layout::{hub_overlay_buttons, HubAction};

#[cfg(feature = "runtime")]
mod gate_poll;
#[cfg(feature = "runtime")]
pub use gate_poll::{GateMatch, GateMatchFn, OverlayVisibilityPoller};
#[cfg(feature = "runtime")]
mod recording;
#[cfg(feature = "runtime")]
pub use recording::RecordingOverlay;

#[cfg(all(feature = "runtime", target_os = "android"))]
mod android;
#[cfg(all(feature = "runtime", any(target_os = "android", test)))]
mod button_visibility;
#[cfg(all(feature = "runtime", target_os = "linux"))]
mod linux;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "android", target_os = "windows")
))]
mod raster;
#[cfg(all(feature = "runtime", target_os = "windows"))]
mod win;

#[cfg(feature = "runtime")]
pub use context_menu::{
    action_from_context_pick, context_menu_row_names, OverlayButtonContextAction, CTX_DISABLE,
    CTX_OPEN_SETTINGS,
};
#[cfg(feature = "runtime")]
pub use host_common::{
    button_should_show, place_hub_satellite_face, point_in_rounded_rect,
    prepare_hub_satellite_spec, spec_contains, spec_contains_rounded, spec_delta,
    tip_refresh_decision, GateVisibilityCtx, HotkeyChooserResult, HotkeyChooserSpec,
    OverlayButtonMove, OverlayButtonSpec, SpecDelta, TipButtonView, TipRefreshInput,
};
#[cfg(feature = "runtime")]
pub use macro_overlay::MacroOverlay;
#[cfg(all(
    feature = "runtime",
    any(target_os = "linux", target_os = "windows", test)
))]
pub use os_popup::{
    clamp_popup_origin, monitor_for_point, place_cursor_popup, place_tip_near_button,
    point_in_popup, MonitorRect, TIP_GAP_PX,
};
