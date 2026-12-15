//! OS-neutral overlay focus-gate policy helpers.
//!
//! Copied from `sqyre-overlay`'s `focus_gate.rs` at `f40e66e1`, with the
//! window classification helpers that lived in the kept `sqyre-capture`
//! (which this crate may not name, I24) copied in as pure functions over
//! ports `WindowInfo`: own-process matching goes through the one ports
//! window rule ([`WindowBinding::matches`]), and the program-name
//! fallback keeps today's recorded behaviour for a program with empty
//! process path ("empty matches the window by the program's name").
//! Program bindings arrive as [`WindowBinding`] values the caller
//! resolved from its catalog snapshot, never a catalog type.

use sqyre_next_domain::GENERAL_PROGRAM;
use sqyre_next_ports::diag::{mark_site, note};
use sqyre_next_ports::{WindowBinding, WindowInfo};
use std::time::{Duration, Instant};

/// WM title of a hosted overlay button window (overlay chrome).
pub const OVERLAY_WM_TITLE: &str = "sqyre-overlay";
/// WM title of a hosted tooltip window (overlay chrome).
pub const OVERLAY_TIP_WM_TITLE: &str = "sqyre-overlay-tip";
/// Android application id of the `next` flavor: overlay focus treats
/// this package as Sqyre.
pub const ANDROID_PACKAGE: &str = "com.sqyre.next";

/// True when `title` is a hosted overlay window's fixed WM title.
fn title_is_overlay_chrome(title: &str) -> bool {
    let t = title.trim();
    t == OVERLAY_WM_TITLE || t == OVERLAY_TIP_WM_TITLE
}

/// True when `win` is owned by this process: overlay chrome by title,
/// the Android `next` package by path, else this executable by the
/// ports window rule.
pub fn window_is_our_process(win: &WindowInfo) -> bool {
    // Overlay chrome uses a fixed WM title; path matching can fail via AT-SPI.
    if title_is_overlay_chrome(&win.title) {
        return true;
    }
    // Android reports the app package, not `current_exe`.
    if win.process_path.trim() == ANDROID_PACKAGE {
        return true;
    }
    let Some(exe) = crate::env::current_exe() else {
        return false;
    };
    WindowBinding {
        process_path: exe.to_string_lossy().into_owned(),
        window_title: String::new(),
    }
    .matches(win)
}

/// Focus that should not replace overlay program-gating (`last_foreign`).
///
/// On GNOME Wayland, opening portal ScreenCast (and similar shell dialogs) steals
/// focus for a moment. Storing that as the last foreign window poisons gated
/// overlays: after the dialog closes, fullscreen games often report `None` and
/// the bad `last_foreign` sticks until process restart.
pub fn window_is_transient_shell_focus(win: &WindowInfo) -> bool {
    if title_is_overlay_chrome(&win.title) {
        return true;
    }
    let name = win.process_name.trim().to_ascii_lowercase();
    let path = win.process_path.trim().to_ascii_lowercase();
    let title = win.title.trim().to_ascii_lowercase();
    let path_base = std::path::Path::new(path.as_str())
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    name.contains("xdg-desktop-portal")
        || path.contains("xdg-desktop-portal")
        || name == "gnome-shell"
        || path_base == "gnome-shell"
        || name == "gsd-xsettings"
        // Steam *client* flashes (not Proton games under .../Steam/steamapps/...).
        || name == "steam"
        || name == "steamwebhelper"
        || path_base == "steam"
        || path_base == "steamwebhelper"
        || (title.contains("share") && (title.contains("screen") || title.contains("audio")))
        || title.contains("screen sharing")
        || title.contains("screencast")
        || title.contains("remote desktop")
}

/// True when `program` is empty, or the focused window looks like that
/// program by name: process name, executable basename, or window title
/// (exact or contains), case-insensitively. The fallback for a program
/// whose recorded process path is empty.
pub fn window_matches_program_name(win: &WindowInfo, program: &str) -> bool {
    let needle = program.trim().to_lowercase();
    if needle.is_empty() {
        return true;
    }
    let name = win.process_name.trim().to_lowercase();
    let title = win.title.trim().to_lowercase();
    let basename = std::path::Path::new(win.process_path.trim())
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name == needle
        || basename == needle
        || title == needle
        || name.contains(&needle)
        || basename.contains(&needle)
        || title.contains(&needle)
}

/// Fullscreen XWayland often reports no focus for the whole session.
/// Clear `cached` after this so focus-only buttons hide, but keep `last_foreign`
/// so image-gated overlays keep specs and keep polling.
pub const NONE_HIDE_AFTER: Duration = Duration::from_millis(1500);
/// Overlay click steals focus to Sqyre briefly; hide only if the user stays on Sqyre.
pub const OUR_HIDE_AFTER: Duration = Duration::from_millis(1500);

pub struct FocusSlot {
    pub cached: Option<WindowInfo>,
    pub last_foreign: Option<WindowInfo>,
    pub last_err: Option<String>,
    pub last_err_at: Option<Instant>,
    pub none_since: Option<Instant>,
    pub our_since: Option<Instant>,
    /// Sqyre's main window is in front (past the click-grace when a game was focused).
    pub sqyre_focused: bool,
}

impl FocusSlot {
    pub fn idle() -> Self {
        Self {
            cached: None,
            last_foreign: None,
            last_err: None,
            last_err_at: None,
            none_since: None,
            our_since: None,
            sqyre_focused: false,
        }
    }
}

/// Update focus slot from a fresh active window. Returns true when callers should repaint.
///
/// - Overlay chrome / portal / Steam helper: leave `cached` alone (do not poison
///   `last_foreign`, and do not revive a gate already cleared by hide grace).
/// - Sqyre main UI: keep `last_foreign` briefly (overlay click wake); hide after
///   [`OUR_HIDE_AFTER`] so alt-tabbing to Sqyre clears gated buttons. With no
///   foreign window to hold, mark Sqyre in front immediately.
/// - Other apps: store as `last_foreign` (identity includes title for shared Wine/Proton exes).
pub fn apply_active_focus(g: &mut FocusSlot, active: &WindowInfo) -> bool {
    if window_is_transient_shell_focus(active) {
        // Includes overlay button / tip WM titles — do not poison last_foreign.
        // Do not copy last_foreign into an empty cached: after hide grace that
        // would flash gated buttons on every GNOME overview / portal blip.
        g.none_since = None;
        g.our_since = None;
        return false;
    }
    if window_is_our_process(active) {
        g.none_since = None;
        let started = *g.our_since.get_or_insert_with(Instant::now);
        let parked = started.elapsed() >= OUR_HIDE_AFTER;
        // Clicking a button focuses Sqyre for a moment while a game is still the gate.
        let cold = g.last_foreign.is_none();
        if parked || cold {
            let became = !g.sqyre_focused;
            g.sqyre_focused = true;
            if parked {
                return clear_focus_gate(g) || became;
            }
            return became;
        }
        // Brief Sqyre focus (overlay click / macro wake) — keep game gate.
        let was = g.sqyre_focused;
        g.sqyre_focused = false;
        return hold_last_foreign(g) || was;
    }
    g.none_since = None;
    g.our_since = None;
    let was_sqyre = g.sqyre_focused;
    g.sqyre_focused = false;
    let key = focus_identity_key(active);
    let prev = g.last_foreign.as_ref().map(focus_identity_key);
    if prev.as_deref() != Some(key.as_str()) {
        g.last_foreign = Some(active.clone());
        g.cached = Some(active.clone());
        true
    } else {
        // Same identity — refresh fields in case path/title casing changed.
        g.last_foreign = Some(active.clone());
        g.cached = Some(active.clone());
        was_sqyre
    }
}

/// Drop gated focus after hide grace. Clears `last_foreign` so later None / Sqyre /
/// shell blips cannot resurrect buttons for a window that is no longer focused.
pub fn clear_focus_gate(g: &mut FocusSlot) -> bool {
    let had = g.cached.is_some() || g.last_foreign.is_some();
    g.cached = None;
    g.last_foreign = None;
    had
}

/// No active window. A brief blip keeps the previous gate; a sustained one
/// drops Sqyre-front tracking so buttons can show over a fullscreen game.
pub fn apply_no_focus(g: &mut FocusSlot) -> bool {
    g.our_since = None;
    let started = *g.none_since.get_or_insert_with(Instant::now);
    if started.elapsed() >= NONE_HIDE_AFTER {
        let was = g.sqyre_focused;
        g.sqyre_focused = false;
        // Sustained no-focus: hide focus-only overlays, but keep last_foreign
        // so image-gated buttons stay on the X11 host (fullscreen games often
        // report None for the whole session).
        hide_cached_keep_foreign(g) || was
    } else if g.sqyre_focused {
        false
    } else {
        // Brief None blip (fullscreen flicker) — keep last foreign while gate is live.
        hold_last_foreign(g)
    }
}

/// Hide buttons while Sqyre is in front, unless the user opted in or is placing them.
pub fn suppress_over_sqyre(show_over: bool, sqyre_focused: bool, relocate: bool) -> bool {
    sqyre_focused && !show_over && !relocate
}

/// Hide focus-only overlays after sustained None, but keep `last_foreign` so
/// image-gated buttons can stay mapped and keep polling.
pub fn hide_cached_keep_foreign(g: &mut FocusSlot) -> bool {
    let had = g.cached.take().is_some();
    if had {
        note("overlay: none-focus cleared cached (keep last_foreign for image gate)");
        mark_site("overlay:none-hide-cached");
    }
    had
}

/// Keep showing the last real foreign window while a grace timer is active.
/// No-op when the gate was already cleared (`last_foreign` is None).
pub fn hold_last_foreign(g: &mut FocusSlot) -> bool {
    let before = g.cached.as_ref().map(focus_identity_key);
    g.cached = g.last_foreign.clone();
    before != g.cached.as_ref().map(focus_identity_key)
}

/// Image-gated buttons keep the last game through fullscreen "no focus" reports.
pub fn focus_for_overlay_button<'a>(
    focus_gated: bool,
    gate_active: bool,
    cached: Option<&'a WindowInfo>,
    last_foreign: Option<&'a WindowInfo>,
) -> Option<&'a WindowInfo> {
    if focus_gated && gate_active {
        cached.or(last_foreign)
    } else {
        cached
    }
}

/// Focus-gated overlay: show when the bound program owns focus.
///
/// Fullscreen XWayland often reports no active window for the whole session
/// (`win` is None). Image-gated buttons stay hosted so the found-map can
/// map/unmap without waiting for an alt-tab to populate `last_foreign`.
pub fn keep_focus_gated_button(
    binding: Option<&WindowBinding>,
    program: &str,
    gate_active: bool,
    win: Option<&WindowInfo>,
) -> bool {
    if program_owns_focus(binding, program, win) {
        return true;
    }
    gate_active && win.is_none()
}

/// Process + title so shared Proton `wine-preloader` windows still distinguish games.
pub fn focus_identity_key(w: &WindowInfo) -> String {
    format!(
        "{}|{}|{}",
        w.process_path.trim(),
        w.process_name.trim(),
        w.title.trim()
    )
}

/// Whether a button in `program` is focus-gated: every program but
/// `General` (and the empty program) gates on focus.
pub fn button_is_focus_gated(program: &str) -> bool {
    let p = program.trim();
    !p.is_empty() && p != GENERAL_PROGRAM
}

/// Whether `focus` is `program`'s window: by its recorded binding when
/// it has a process path, else by program name.
pub fn program_owns_focus(
    binding: Option<&WindowBinding>,
    program: &str,
    focus: Option<&WindowInfo>,
) -> bool {
    let Some(win) = focus else {
        return false;
    };
    if let Some(b) = binding.filter(|b| !b.process_path.trim().is_empty()) {
        return b.matches(win);
    }
    window_matches_program_name(win, program)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_next_ports::test_support::window;

    fn wine_win(title: &str) -> WindowInfo {
        window(
            title,
            "wine-preloader",
            "/opt/proton/files/lib/wine/x86_64-unix/wine-preloader",
        )
    }

    fn mistfall_binding() -> WindowBinding {
        WindowBinding {
            process_path: "/opt/proton/files/lib/wine/x86_64-unix/wine-preloader".into(),
            window_title: "Mistfall Hunter".into(),
        }
    }

    #[test]
    fn focus_identity_includes_title_for_shared_exe() {
        let a = wine_win("Mistfall Hunter");
        let b = wine_win("Other Game");
        assert_ne!(focus_identity_key(&a), focus_identity_key(&b));
        assert_eq!(
            focus_identity_key(&a),
            focus_identity_key(&wine_win("Mistfall Hunter"))
        );
    }

    #[test]
    fn apply_focus_switches_between_shared_proton_titles() {
        let mut g = FocusSlot::idle();
        let mist = wine_win("Mistfall Hunter");
        assert!(apply_active_focus(&mut g, &mist));
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );

        let other = wine_win("Other Game");
        assert!(apply_active_focus(&mut g, &other));
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Other Game")
        );
        assert_eq!(
            g.last_foreign.as_ref().map(|w| w.title.as_str()),
            Some("Other Game")
        );
    }

    #[test]
    fn apply_focus_overlay_chrome_keeps_last_foreign() {
        let mut g = FocusSlot::idle();
        let mist = wine_win("Mistfall Hunter");
        apply_active_focus(&mut g, &mist);
        let chrome = window(OVERLAY_WM_TITLE, "sqyre", "/bin/sqyre");
        assert!(!apply_active_focus(&mut g, &chrome));
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
    }

    #[test]
    fn apply_focus_steam_helper_keeps_last_foreign() {
        let mut g = FocusSlot::idle();
        apply_active_focus(&mut g, &wine_win("Mistfall Hunter"));
        let steam = window(
            "Steam",
            "steamwebhelper",
            "/home/x/.local/share/Steam/ubuntu12_64/steamwebhelper",
        );
        assert!(!apply_active_focus(&mut g, &steam));
        assert_eq!(
            g.last_foreign.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
    }

    #[test]
    fn apply_focus_our_main_ui_keeps_last_foreign_for_overlays() {
        let exe = std::env::current_exe().expect("test exe");
        let mut g = FocusSlot::idle();
        apply_active_focus(&mut g, &wine_win("Mistfall Hunter"));
        let main = window("Sqyre", "sqyre", &exe.to_string_lossy());
        // Sqyre focus must not destroy gated overlays (overlay click / macro wake).
        assert!(!apply_active_focus(&mut g, &main));
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
        assert_eq!(
            g.last_foreign.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
        assert!(!g.sqyre_focused);
    }

    #[test]
    fn hide_grace_clears_last_foreign_so_focus_blips_do_not_resurrect() {
        let exe = std::env::current_exe().expect("test exe");
        let mut g = FocusSlot::idle();
        apply_active_focus(&mut g, &wine_win("Mistfall Hunter"));
        let main = window("Sqyre", "sqyre", &exe.to_string_lossy());
        // Simulate parked on Sqyre past OUR_HIDE_AFTER.
        g.our_since = Some(Instant::now() - OUR_HIDE_AFTER - Duration::from_millis(1));
        assert!(apply_active_focus(&mut g, &main));
        assert!(g.sqyre_focused);
        assert!(g.cached.is_none());
        assert!(g.last_foreign.is_none());

        // GNOME overview / portal must not revive the old game gate.
        let shell = window("gnome-shell", "gnome-shell", "/usr/bin/gnome-shell");
        assert!(!apply_active_focus(&mut g, &shell));
        assert!(g.sqyre_focused);
        assert!(g.cached.is_none());
        assert!(g.last_foreign.is_none());

        // Fresh Sqyre focus after hide must not flash buttons for 1.5s.
        g.our_since = None;
        assert!(!apply_active_focus(&mut g, &main));
        assert!(g.sqyre_focused);
        assert!(g.cached.is_none());
        assert!(g.last_foreign.is_none());
    }

    #[test]
    fn sqyre_with_no_foreign_window_is_in_front_immediately() {
        let exe = std::env::current_exe().expect("test exe");
        let mut g = FocusSlot::idle();
        let main = window("Sqyre", "sqyre", &exe.to_string_lossy());
        assert!(apply_active_focus(&mut g, &main));
        assert!(g.sqyre_focused);
        assert!(g.last_foreign.is_none());
        assert!(!apply_active_focus(&mut g, &main));

        assert!(apply_active_focus(&mut g, &wine_win("Mistfall Hunter")));
        assert!(!g.sqyre_focused);
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
    }

    #[test]
    fn none_focus_keeps_sqyre_front_until_the_grace_elapses() {
        let mut g = FocusSlot::idle();
        apply_active_focus(&mut g, &wine_win("Mistfall Hunter"));
        assert!(!apply_no_focus(&mut g));
        assert!(!g.sqyre_focused);
        assert_eq!(
            g.cached.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );

        g.sqyre_focused = true;
        g.none_since = None;
        assert!(!apply_no_focus(&mut g));
        assert!(g.sqyre_focused);
        g.none_since = Some(Instant::now() - NONE_HIDE_AFTER - Duration::from_millis(1));
        assert!(apply_no_focus(&mut g));
        assert!(!g.sqyre_focused);
    }

    #[test]
    fn suppress_over_sqyre_hides_only_while_sqyre_is_front() {
        assert!(!suppress_over_sqyre(false, false, false));
        assert!(suppress_over_sqyre(false, true, false));
        assert!(!suppress_over_sqyre(true, true, false));
        assert!(!suppress_over_sqyre(false, true, true));
    }

    #[test]
    fn none_hide_grace_clears_cached_keeps_last_foreign() {
        let mut g = FocusSlot::idle();
        apply_active_focus(&mut g, &wine_win("Mistfall Hunter"));
        g.none_since = Some(Instant::now() - NONE_HIDE_AFTER - Duration::from_millis(1));
        assert!(hide_cached_keep_foreign(&mut g));
        assert!(g.cached.is_none());
        assert_eq!(
            g.last_foreign.as_ref().map(|w| w.title.as_str()),
            Some("Mistfall Hunter")
        );
        // Image-gated buttons still resolve via last_foreign.
        assert!(
            focus_for_overlay_button(true, true, g.cached.as_ref(), g.last_foreign.as_ref())
                .is_some()
        );
        // Focus-only buttons stay hidden while cached is empty.
        assert!(
            focus_for_overlay_button(true, false, g.cached.as_ref(), g.last_foreign.as_ref())
                .is_none()
        );
    }

    /// "Mistfall Hunter" bound to the Proton wine-preloader `wine_win` reports.
    #[test]
    fn program_owns_focus_requires_bound_title() {
        let binding = mistfall_binding();
        assert!(program_owns_focus(
            Some(&binding),
            "Mistfall Hunter",
            Some(&wine_win("Mistfall Hunter"))
        ));
        assert!(!program_owns_focus(
            Some(&binding),
            "Mistfall Hunter",
            Some(&wine_win("Other Game"))
        ));
        assert!(!program_owns_focus(Some(&binding), "Mistfall Hunter", None));
        assert!(keep_focus_gated_button(
            Some(&binding),
            "Mistfall Hunter",
            true,
            None
        ));
        assert!(!keep_focus_gated_button(
            Some(&binding),
            "Mistfall Hunter",
            true,
            Some(&wine_win("Other Game"))
        ));
        assert!(!keep_focus_gated_button(
            Some(&binding),
            "Mistfall Hunter",
            false,
            None
        ));
    }

    #[test]
    fn focus_gate_would_hide_other_app_but_relocate_bypasses_in_sync() {
        // Document the sync contract: keep_focus_gated_button hides when another
        // app has focus; the façade must still host the selected program's
        // buttons while `relocate` is true (Overlay editor open). Callers
        // filter `buttons` to that program first.
        let binding = mistfall_binding();
        assert!(!keep_focus_gated_button(
            Some(&binding),
            "Mistfall Hunter",
            false,
            Some(&wine_win("Other Game"))
        ));
        assert!(!keep_focus_gated_button(
            Some(&binding),
            "Mistfall Hunter",
            false,
            None
        ));
    }

    #[test]
    fn general_buttons_are_not_focus_gated() {
        assert!(!button_is_focus_gated(GENERAL_PROGRAM));
        assert!(button_is_focus_gated("Mistfall Hunter"));
        assert!(!button_is_focus_gated(""));
    }
}
