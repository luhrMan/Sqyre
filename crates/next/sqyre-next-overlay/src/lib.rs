//! Floating macro overlay buttons: the copy of today's overlay host
//! logic, reshaped onto the new ports (`structure/plans/next-overlay.md`).
//!
//! This crate is the second egui crate (I19) and names no
//! `sqyre-next-ui` type: services arrive as ports values. Commit 1
//! copied the OS-neutral host logic headless from `sqyre-overlay` at
//! `f40e66e1` (mechanical substitutions only, listed in that commit);
//! commit 2 copies the platform hosts (X11, Wayland layer-shell,
//! Win32) from the same commit; commit 3 reshapes the façade onto
//! constructor services ([`MacroOverlay`]), ahead of the app wiring in
//! commit 9.

// The FFI exception (`next-overlay` commit 2): this crate's platform
// hosts are X11 / layer-shell / Win32 FFI, so the root carries no
// `forbid(unsafe_code)`. The architecture suite names the crate in
// its FFI set with that reason, and clippy's
// `undocumented_unsafe_blocks` (workspace warn, denied by
// `make clippy`) requires a `// SAFETY:` comment on every block.

/// Internal spec id of the Quick Access hub face (never persisted; the
/// stored button is the domain's hub name in `General`; a relocate
/// move's button id names it).
pub const HUB_FACE_ID: &str = "__sqyre_hub";
/// Internal fire token that only collapses an open hub fan.
pub(crate) const HUB_DISMISS_TOKEN: &str = "__sqyre_hub_dismiss";
/// Icon id that paints the brand shield instead of a glyph.
pub(crate) const HUB_ICON_ID: &str = sqyre_next_domain::QUICK_ACCESS_HUB_ICON;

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

#[cfg(target_os = "android")]
pub mod android;
#[cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))]
mod assets;
#[cfg(any(target_os = "android", test))]
pub mod button_visibility;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod chooser_hit;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod click_fx;
pub mod context_menu;
mod env;
pub mod focus_gate;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub mod fps_diag;
pub mod gate_poll;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod host;
pub mod host_common;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod host_core;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod host_handle;
#[cfg(any(
    target_os = "linux",
    target_os = "windows",
    target_os = "android",
    test
))]
pub mod host_press;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub mod hub_dismiss;
pub mod hub_fan;
pub mod hub_layout;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) mod kept_marks;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "android"))]
pub mod macro_overlay;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod marks;
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub mod os_popup;
pub mod outline_geometry;
#[cfg(target_os = "android")]
pub mod overlay_windows;
#[cfg(any(target_os = "linux", target_os = "windows"))]
mod pending_wake;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod popup_menu;
#[cfg(any(target_os = "linux", target_os = "android", target_os = "windows"))]
pub mod raster;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub mod recording;
#[cfg(target_os = "windows")]
pub mod win;

#[cfg(target_os = "android")]
pub use android::{AndroidButtonHost, AndroidHostServices};
pub use context_menu::{
    action_from_context_pick, context_menu_row_names, OverlayButtonContextAction, CTX_DISABLE,
    CTX_OPEN_SETTINGS,
};
pub use gate_poll::{GateButton, GatePoller, GateTarget, GateWatch};
pub use host_common::{
    button_should_show, place_hub_satellite_face, point_in_rounded_rect,
    prepare_hub_satellite_spec, spec_contains, spec_contains_rounded, spec_delta,
    tip_refresh_decision, GateVisibilityCtx, HotkeyChooserResult, HotkeyChooserSpec,
    OverlayButtonMove, OverlayButtonSpec, SpecDelta, TipButtonView, TipRefreshInput,
};
pub use hub_fan::{hub_fan_ease, HUB_FAN_ANIM_SECS};
pub use hub_layout::{hub_overlay_buttons, HubAction, HubButton};
#[cfg(target_os = "android")]
pub use macro_overlay::AndroidServices;
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub use macro_overlay::HostServices;
#[cfg(any(target_os = "linux", target_os = "windows", target_os = "android"))]
pub use macro_overlay::{
    GateServices, MacroOverlay, OverlayClick, OverlayServices, OverlaySnapshot, ResolvedButton,
};
#[cfg(any(target_os = "linux", target_os = "windows", test))]
pub use os_popup::{
    clamp_popup_origin, monitor_for_point, place_cursor_popup, place_tip_near_button,
    point_in_popup, TIP_GAP_PX,
};
