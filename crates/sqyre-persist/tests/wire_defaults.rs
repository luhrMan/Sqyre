//! I20 for settings: each type's `Default` is its wire default (the types
//! are `#[serde(default)]`), its skip predicates agree with it, and every
//! value round-trips.

use serde::{de::DeserializeOwned, Serialize};
use sqyre_persist::*;
use std::fmt::Debug;

fn keys_written<T: Serialize>(value: &T) -> Vec<String> {
    match serde_yaml::to_value(value).unwrap() {
        serde_yaml::Value::Mapping(m) => {
            m.keys().map(|k| k.as_str().unwrap().to_string()).collect()
        }
        other => panic!("not a mapping: {other:?}"),
    }
}

fn round_trip<T: Serialize + DeserializeOwned>(value: &T) -> T {
    serde_yaml::from_str(&serde_yaml::to_string(value).unwrap()).unwrap()
}

/// `T::default()` writes only `always`, the fields with no skip predicate
/// (a field whose skip disagrees with its default shows up here), reads
/// back as itself, and is what an empty mapping decodes to.
fn check_default<T>(always: &[&str])
where
    T: Default + Serialize + DeserializeOwned + PartialEq + Debug,
{
    let default = T::default();
    let name = std::any::type_name::<T>();
    assert_eq!(
        keys_written(&default),
        always,
        "{name}: keys T::default() writes"
    );
    assert_eq!(round_trip(&default), default, "{name}: default round-trip");
    let empty: T = serde_yaml::from_str("{}").unwrap();
    assert_eq!(
        empty, default,
        "{name}: an empty mapping decodes to the default"
    );
}

#[test]
fn every_settings_default_skips_what_it_can() {
    check_default::<DataLifecycle>(&[
        "backup_enabled",
        "backup_interval_hours",
        "backup_max_keep",
        "auto_update_check",
        "close_to_tray",
        "launch_on_login",
        "start_minimized",
        "update_check_interval_hours",
        "update_include_prerelease",
    ]);
    check_default::<RuntimePrefs>(&[
        "save_meta_images",
        "action_log_max_entries",
        "highlight_active_action",
        "click_effect",
        "release_held_inputs_on_end",
        "while_max_iterations",
        "run_macro_max_depth",
        "image_search_close_matches_distance",
        "image_search_variant_exit_early",
        "hotkey_tags_while_focused",
        "worker_threads",
        "diagnostic_logging",
        "suspend_screen_capture_when_idle",
        "memory_logging",
        "memory_logging_interval_ms",
        "restore_last_macro",
        "restore_cursor_on_end",
        "click_flash_ms",
        "log_image_max_edge",
        "default_keyboard_delay_ms",
        "default_mouse_delay_ms",
        "panic_key",
        "hotkey_while_running",
        "default_hotkey_trigger",
        "record_wait_threshold_ms",
        "record_move_min_distance",
        "record_tap_max_ms",
        "record_snap_point_px",
    ]);
    check_default::<SoundSettings>(&[
        "play_finish_sound",
        "play_add_sound",
        "play_delete_sound",
        "sound_volume",
    ]);
    check_default::<ActionColorPrefs>(&[]);
    check_default::<UiLayout>(&[
        "preview_desktop_outline",
        "compact_program_headers",
        "show_empty_program_headers",
        "window_border",
        "window_decorations",
        "run_button_glow",
        "hide_app_during_recording",
        "ui_font_size",
        "ui_scale",
        "action_colors",
        "mono_font_size",
        "ui_font_family",
        "app_shell_left_open",
        "app_shell_right_open",
    ]);
    check_default::<OverlayVisibilityGate>(&[
        "mode",
        "tolerance",
        "blur",
        "match_method",
        "interval_ms",
    ]);
    check_default::<OverlaySettings>(&[
        "overlay_press_stops_run",
        "overlay_buttons_in_detection",
        "overlay_buttons_over_sqyre",
        "overlay_default_size",
        "overlay_default_corner_radius",
        "overlay_default_border_width",
        "overlay_gate_default_interval_ms",
    ]);
    check_default::<UserSettings>(&["runtime", "ui", "overlay", "sound", "data"]);
}
