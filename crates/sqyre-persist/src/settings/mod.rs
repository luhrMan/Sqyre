//! User settings persisted inside the Sqyre data directory.
//!
//! Lives at `~/.sqyre/settings.yaml` (or under a relocated data dir). A small
//! pointer file at `~/.config/sqyre/data_dir` records a non-default data location
//! so the next launch can find settings after a relocate.

pub mod bounds;
mod data;
mod overlay;
mod panic_key;
mod paths;
mod runtime;
mod sound;
mod ui;

pub use data::{
    DataLifecycle, DEFAULT_AUTO_UPDATE_CHECK, DEFAULT_BACKUP_INTERVAL_HOURS,
    DEFAULT_BACKUP_MAX_KEEP, DEFAULT_UPDATE_CHECK_INTERVAL_HOURS,
};
pub use overlay::{
    default_overlay_position, default_quick_access_hub_button, hub_position_on_monitor,
    is_quick_access_hub, is_quick_access_hub_id, overlay_button_id, repair_quick_access_hub,
    snap_hub_button_to_monitor, snap_hub_to_monitor, snap_hub_xy_to_monitor, HubEdge,
    OverlayButtonConfig, OverlaySettings, OverlayVisibilityGate, OverlayVisibilityMode,
    DEFAULT_OVERLAY_ACCENT_HEX, DEFAULT_OVERLAY_BORDER_WIDTH, DEFAULT_OVERLAY_BUTTON_SIZE,
    DEFAULT_OVERLAY_CORNER_RADIUS, DEFAULT_OVERLAY_FALLBACK_SCREEN_H,
    DEFAULT_OVERLAY_FALLBACK_SCREEN_W, DEFAULT_OVERLAY_GATE_BLUR, DEFAULT_OVERLAY_GATE_INTERVAL_MS,
    DEFAULT_OVERLAY_GATE_TOLERANCE, DEFAULT_OVERLAY_ICON_HEX, DEFAULT_QUICK_ACCESS_OPACITY,
    HUB_MAX_EDGE_OVERHANG, QUICK_ACCESS_HUB_DISMISS, QUICK_ACCESS_HUB_ICON, QUICK_ACCESS_HUB_ID,
};
pub use panic_key::{PanicKey, DEFAULT_PANIC_KEY};
pub use paths::{
    move_dir, open_path_in_file_manager, open_sqyre_dir, reveal_path_in_file_manager, settings_path,
};
pub use runtime::{
    available_worker_threads, default_worker_threads, HotkeyWhileRunning, RuntimePrefs,
    DEFAULT_ACTION_LOG_MAX_ENTRIES, DEFAULT_CLICK_FLASH_MS,
    DEFAULT_IMAGE_SEARCH_CLOSE_MATCHES_DISTANCE, DEFAULT_IMAGE_SEARCH_VARIANT_EXIT_EARLY,
    DEFAULT_MACRO_KEYBOARD_DELAY_MS, DEFAULT_MACRO_MOUSE_DELAY_MS,
    DEFAULT_RECORD_MOVE_MIN_DISTANCE, DEFAULT_RECORD_SNAP_POINT_PX, DEFAULT_RECORD_TAP_MAX_MS,
    DEFAULT_RECORD_WAIT_THRESHOLD_MS, DEFAULT_RELEASE_HELD_INPUTS_ON_END,
    DEFAULT_RUN_MACRO_MAX_DEPTH, DEFAULT_WHILE_MAX_ITERATIONS, DEFAULT_WORKER_THREADS_CAP,
};
pub use sound::{SoundSettings, DEFAULT_PLAY_FINISH_SOUND, DEFAULT_SOUND_VOLUME};
pub use ui::{
    ActionColorPrefs, UiFontFamily, UiLayout, DEFAULT_HIDE_APP_DURING_RECORDING,
    DEFAULT_UI_FONT_SIZE, DEFAULT_UI_SCALE,
};

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

use crate::{PersistError, Result};

use paths::{apply_data_dir_pointer, write_data_dir_pointer};
use sqyre_domain::{apply_tag_change, EntityChange, RefEdit};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UserSettings {
    pub runtime: RuntimePrefs,
    pub ui: UiLayout,
    pub overlay: OverlaySettings,
    pub sound: SoundSettings,
    pub data: DataLifecycle,
}

impl UserSettings {
    pub fn load_default() -> Result<Self> {
        {
            apply_data_dir_pointer();
            Self::load_from_path(settings_path())
        }
    }

    pub fn load_from_path(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if !path.exists() {
            // Clamp seeds the Quick Access hub (and other defaults) so first
            // startup shows chrome without waiting for another settings write.
            let mut s = Self::default();
            s.clamp();
            return Ok(s);
        }
        let text = fs::read_to_string(path)?;
        const MAX_SETTINGS_YAML_BYTES: usize = 1024 * 1024;
        if text.len() > MAX_SETTINGS_YAML_BYTES {
            return Err(PersistError::Message(format!(
                "settings.yaml too large ({} bytes; max {MAX_SETTINGS_YAML_BYTES})",
                text.len()
            )));
        }
        sqyre_serialize::check_yaml_safety(&text)?;
        let mut s: Self = serde_yaml::from_str(&text)?;
        s.clamp();
        Ok(s)
    }

    pub fn save_default(&self) -> Result<()> {
        {
            // The runtime override is set by whoever relocated the data dir
            // (settings UI, pointer file at load, tests); an empty `sqyre_dir`
            // must not clear it or saves would leak to the real ~/.sqyre.
            write_data_dir_pointer(&self.data.sqyre_dir)?;
            self.save_to_path(settings_path())
        }
    }

    pub fn save_to_path(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut clamped = self.clone();
        clamped.clamp();
        crate::fs_util::atomic_write(path, serde_yaml::to_string(&clamped)?)?;
        Ok(())
    }

    /// Clamp numeric ranges to settings UI bounds.
    pub fn clamp(&mut self) {
        self.runtime.clamp();
        self.ui.clamp();
        self.overlay.clamp();
        self.sound.clamp();
        self.data.clamp();
    }

    /// Apply `sqyre_dir` override to the process-wide data directory.
    pub fn apply_sqyre_dir_override(&self) {
        let path = self.data.sqyre_dir.trim();
        if path.is_empty() {
            crate::set_sqyre_dir_override(None);
        } else {
            crate::set_sqyre_dir_override(Some(PathBuf::from(path)));
        }
    }

    /// Apply `backup_dir` override to the process-wide backups directory.
    pub fn apply_backup_dir_override(&self) {
        let path = self.data.backup_dir.trim();
        if path.is_empty() {
            crate::set_backup_dir_override(None);
        } else {
            crate::set_backup_dir_override(Some(PathBuf::from(path)));
        }
    }
}

impl sqyre_domain::RefHolder for UserSettings {
    /// Rename or drop the hotkey tag filters a program rename or delete names.
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        apply_tag_change(&mut self.runtime.hotkey_tag_filters, change)
            .into_iter()
            .map(|site| RefEdit {
                holder: "hotkey tag filters".into(),
                site,
            })
            .collect()
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::CatalogItemSort;
    use sqyre_domain::RefHolder;
    use tempfile::tempdir;

    /// A field missing from settings.yaml gets the struct's `Default` value,
    /// for every settings struct (empty and partly written documents).
    #[test]
    fn defaults_lie_inside_their_bounds() {
        let mut s = UserSettings::default();
        s.clamp();
        assert_eq!(s, UserSettings::default());
        let mut btn = OverlayButtonConfig::default();
        btn.clamp();
        assert_eq!(btn, OverlayButtonConfig::default());
    }

    #[test]
    fn missing_fields_take_the_struct_default() {
        fn empty_is_default<T>(name: &str)
        where
            T: serde::de::DeserializeOwned + Default + PartialEq + std::fmt::Debug,
        {
            let parsed: T = serde_yaml::from_str("{}").unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_eq!(parsed, T::default(), "{name}: empty document");
        }
        empty_is_default::<UserSettings>("UserSettings");
        empty_is_default::<RuntimePrefs>("RuntimePrefs");
        empty_is_default::<UiLayout>("UiLayout");
        empty_is_default::<OverlaySettings>("OverlaySettings");
        empty_is_default::<OverlayButtonConfig>("OverlayButtonConfig");
        empty_is_default::<OverlayVisibilityGate>("OverlayVisibilityGate");
        empty_is_default::<SoundSettings>("SoundSettings");
        empty_is_default::<DataLifecycle>("DataLifecycle");
        empty_is_default::<ActionColorPrefs>("ActionColorPrefs");

        let sparse: UserSettings =
            serde_yaml::from_str("runtime:\n  click_flash_ms: 999\nsound:\n  sound_volume: 0.5\n")
                .unwrap();
        let mut want = UserSettings::default();
        want.runtime.click_flash_ms = 999;
        want.sound.sound_volume = 0.5;
        assert_eq!(sparse, want, "partly written document");
    }

    #[test]
    fn roundtrip_settings() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(crate::paths::SETTINGS_FILE);
        let mut s = UserSettings {
            runtime: RuntimePrefs {
                save_meta_images: true,
                highlight_active_action: true,
                image_search_close_matches_distance: 25,
                image_search_variant_exit_early: false,
                hotkey_tag_filters: vec!["combat".into()],
                last_selected_macro: "farm loop".into(),
                permissions_intro_done: true,
                ..Default::default()
            },
            ui: UiLayout {
                show_empty_program_headers: true,
                ui_scale: 1.2,
                ..Default::default()
            },
            ..Default::default()
        };
        s.ui.action_colors.detection = "#aabbcc".into();
        s.save_to_path(&path).unwrap();

        let loaded = UserSettings::load_from_path(&path).unwrap();
        assert!(loaded.runtime.save_meta_images);
        assert!(loaded.runtime.highlight_active_action);
        assert_eq!(loaded.runtime.image_search_close_matches_distance, 25);
        assert!(!loaded.runtime.image_search_variant_exit_early);
        assert!((loaded.ui.ui_scale - 1.2).abs() < f32::EPSILON);
        assert_eq!(loaded.ui.action_colors.detection, "#aabbcc");
        assert_eq!(
            loaded.runtime.hotkey_tag_filters,
            vec!["combat".to_string()]
        );
        assert_eq!(loaded.runtime.last_selected_macro, "farm loop");
        assert!(loaded.runtime.permissions_intro_done);
        assert!(loaded.overlay.overlay_press_stops_run);
        assert!(loaded.overlay.overlay_buttons_in_detection);
        assert!(!loaded.overlay.overlay_buttons_over_sqyre);
        assert!(!loaded.runtime.hotkey_tags_while_focused);
    }

    #[test]
    fn snap_hub_prefers_nearest_edge() {
        let (edge, offset) = snap_hub_to_monitor(0.0, 200.0, 26.0, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(edge, HubEdge::Left);
        assert!((offset - 200.0 / (1080.0 - 26.0)).abs() < 0.01);

        let (edge, offset) = snap_hub_to_monitor(1894.0, 540.0, 26.0, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(edge, HubEdge::Right);
        assert!((offset - 540.0 / (1080.0 - 26.0)).abs() < 0.01);

        let (x, y) = hub_position_on_monitor(HubEdge::Right, 0.5, 0.0, 0.0, 1920.0, 1080.0, 26.0);
        assert!((x - (1920.0 - 26.0)).abs() < f32::EPSILON);
        assert!((y - 0.5 * (1080.0 - 26.0)).abs() < f32::EPSILON);

        // Physical face size at 2× must not be clamped to the points max (128).
        let (x2, _) = hub_position_on_monitor(HubEdge::Right, 0.5, 0.0, 0.0, 3840.0, 2160.0, 52.0);
        assert!((x2 - (3840.0 - 52.0)).abs() < f32::EPSILON);

        let mut btn = default_quick_access_hub_button();
        btn.x = 100.0;
        btn.y = 400.0;
        let edge = snap_hub_button_to_monitor(&mut btn, 0.0, 0.0, 1920.0, 1080.0, 26.0);
        assert_eq!(edge, HubEdge::Left);
        assert!((btn.x - 0.0).abs() < f32::EPSILON);
        assert!((btn.y - 400.0).abs() < 1.0);

        // 50% of the face may hang past the right edge; 50% stays on-screen.
        let size = 40.0;
        let (edge, x, _) = snap_hub_xy_to_monitor(1900.0, 500.0, size, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(edge, HubEdge::Right);
        let flush = 1920.0 - size;
        let max_out = size * HUB_MAX_EDGE_OVERHANG;
        assert!(x >= flush - 0.5 && x <= flush + max_out + 0.5, "x={x}");
        // Dragged past 50%: clamp to max overhang (only 50% visible).
        let (_, x_hang, _) = snap_hub_xy_to_monitor(1920.0, 500.0, size, 0.0, 0.0, 1920.0, 1080.0);
        assert!((x_hang - (flush + max_out)).abs() < 1.0, "x_hang={x_hang}");

        // Left edge: past left + past top; center still nearer Left than Top.
        let (edge, x_l, y_l) =
            snap_hub_xy_to_monitor(-100.0, -100.0, size, 0.0, 0.0, 1920.0, 1080.0);
        assert_eq!(edge, HubEdge::Left);
        assert!((x_l - (-max_out)).abs() < 1.0, "x_l={x_l}");
        assert!((y_l - (-max_out)).abs() < 1.0, "y_l={y_l}");
    }

    #[test]
    fn data_editor_items_sort_and_tag_priority_roundtrip() {
        let s = UserSettings {
            ui: UiLayout {
                data_editor_items_sort: CatalogItemSort::Tags,
                data_editor_items_tag_priority: vec!["rare".into(), "heal".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        let yaml = serde_yaml::to_string(&s).unwrap();
        assert!(yaml.contains("data_editor_items_sort: tags"));
        assert!(yaml.contains("ui:"));
        assert!(yaml.contains("rare"));
        let back: UserSettings = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(back.ui.data_editor_items_sort, CatalogItemSort::Tags);
        assert_eq!(
            back.ui.data_editor_items_tag_priority,
            vec!["rare".to_string(), "heal".to_string()]
        );

        let defaults = UserSettings::default();
        let default_yaml = serde_yaml::to_string(&defaults).unwrap();
        assert!(
            !default_yaml.contains("data_editor_items_sort"),
            "default NameAsc sort should omit from yaml"
        );
        assert!(
            !default_yaml.contains("data_editor_items_tag_priority"),
            "empty tag priority should omit from yaml"
        );
    }

    #[test]
    fn new_customization_fields_roundtrip() {
        let s = UserSettings {
            runtime: RuntimePrefs {
                diagnostic_logging: true,
                memory_logging: true,
                memory_logging_interval_ms: 2_000,
                restore_last_macro: false,
                restore_cursor_on_end: true,
                click_flash_ms: 500,
                default_keyboard_delay_ms: 40,
                default_mouse_delay_ms: 60,
                panic_key: Some(PanicKey::Key(sqyre_domain::Key::F12)),
                hotkey_while_running: HotkeyWhileRunning::Restart,
                default_hotkey_trigger: "release".into(),
                record_wait_threshold_ms: 100,
                record_move_min_distance: 16,
                record_tap_max_ms: 300,
                record_snap_point_px: 40,
                ..Default::default()
            },
            ui: UiLayout {
                accent_color: "#336699".into(),
                mono_font_size: 15,
                ui_font_family: UiFontFamily::Monospace,
                window_decorations: false,
                window_width: 1100.0,
                window_height: 750.0,
                window_pos_x: Some(10.0),
                window_pos_y: Some(20.0),
                window_maximized: true,
                ..Default::default()
            },
            overlay: OverlaySettings {
                overlay_default_size: 40.0,
                overlay_gate_default_interval_ms: 400,
                ..Default::default()
            },
            sound: SoundSettings {
                finish_sound_file: "/tmp/finish.mp3".into(),
                ..Default::default()
            },
            data: DataLifecycle {
                close_to_tray: true,
                start_minimized: true,
                backup_dir: "/tmp/backups".into(),
                update_check_interval_hours: 12,
                update_include_prerelease: true,
                ..Default::default()
            },
        };
        let back: UserSettings = serde_yaml::from_str(&serde_yaml::to_string(&s).unwrap()).unwrap();
        assert!(back.runtime.diagnostic_logging);
        assert!(!back.ui.window_decorations);
        assert!(back.runtime.suspend_screen_capture_when_idle);
        assert!(back.runtime.memory_logging);
        assert_eq!(back.runtime.memory_logging_interval_ms, 2_000);
        assert!(!back.runtime.restore_last_macro);
        assert!(back.data.close_to_tray);
        assert!(back.data.start_minimized);
        assert!(back.runtime.restore_cursor_on_end);
        assert_eq!(back.runtime.click_flash_ms, 500);
        assert_eq!(back.runtime.default_keyboard_delay_ms, 40);
        assert_eq!(back.runtime.default_mouse_delay_ms, 60);
        assert_eq!(
            back.runtime.panic_key,
            Some(PanicKey::Key(sqyre_domain::Key::F12))
        );
        assert_eq!(
            back.runtime.hotkey_while_running,
            HotkeyWhileRunning::Restart
        );
        assert_eq!(back.runtime.default_hotkey_trigger, "release");
        assert_eq!(back.runtime.record_wait_threshold_ms, 100);
        assert_eq!(back.runtime.record_move_min_distance, 16);
        assert_eq!(back.runtime.record_tap_max_ms, 300);
        assert_eq!(back.runtime.record_snap_point_px, 40);
        assert!((back.overlay.overlay_default_size - 40.0).abs() < f32::EPSILON);
        assert_eq!(back.overlay.overlay_gate_default_interval_ms, 400);
        assert_eq!(back.sound.finish_sound_file, "/tmp/finish.mp3");
        assert_eq!(back.data.backup_dir, "/tmp/backups");
        assert_eq!(back.data.update_check_interval_hours, 12);
        assert!(back.data.update_include_prerelease);
        assert_eq!(back.ui.accent_color, "#336699");
        assert_eq!(back.ui.mono_font_size, 15);
        assert_eq!(back.ui.ui_font_family, UiFontFamily::Monospace);
        assert!((back.ui.window_width - 1100.0).abs() < f32::EPSILON);
        assert_eq!(back.ui.window_pos_x, Some(10.0));
        assert!(back.ui.window_maximized);
    }

    fn panic_key_of(yaml: &str) -> Option<PanicKey> {
        let s: UserSettings = serde_yaml::from_str(yaml).unwrap();
        s.runtime.panic_key
    }

    fn roundtrip(s: &UserSettings) -> UserSettings {
        serde_yaml::from_str(&serde_yaml::to_string(s).unwrap()).unwrap()
    }

    #[test]
    fn missing_panic_key_is_esc() {
        assert_eq!(
            panic_key_of("{}\n"),
            Some(PanicKey::Key(sqyre_domain::Key::Esc))
        );
        assert_eq!(
            panic_key_of("runtime:\n  click_flash_ms: 999\n"),
            Some(PanicKey::Key(sqyre_domain::Key::Esc))
        );
    }

    #[test]
    fn null_panic_key_is_off_and_roundtrips() {
        assert_eq!(panic_key_of("runtime:\n  panic_key: null\n"), None);
        let mut s = UserSettings::default();
        s.runtime.panic_key = None;
        assert_eq!(roundtrip(&s).runtime.panic_key, None);
    }

    #[test]
    fn panic_key_name_parses_through_key_vocabulary() {
        assert_eq!(
            panic_key_of("runtime:\n  panic_key: '  Escape '\n"),
            Some(PanicKey::Key(sqyre_domain::Key::Esc))
        );
    }

    #[test]
    fn unknown_and_empty_panic_keys_load_and_roundtrip() {
        for (yaml, text) in [("xyz", "xyz"), ("''", ""), ("'  nope  '", "nope")] {
            let loaded: UserSettings =
                serde_yaml::from_str(&format!("runtime:\n  panic_key: {yaml}\n")).unwrap();
            let want = Some(PanicKey::Unknown(text.to_string()));
            assert_eq!(loaded.runtime.panic_key, want, "{yaml}");
            assert_eq!(PanicKey::active_key(&loaded.runtime.panic_key), None);

            let mut clamped = loaded.clone();
            clamped.clamp();
            assert_eq!(clamped.runtime.panic_key, want, "clamp keeps {yaml}");
            assert_eq!(roundtrip(&clamped).runtime.panic_key, want, "{yaml}");
        }
    }

    #[test]
    fn window_decorations_defaults_on_and_roundtrips_off() {
        let missing: UserSettings = serde_yaml::from_str("{}\n").unwrap();
        assert!(missing.ui.window_decorations);
        let off = UserSettings {
            ui: UiLayout {
                window_decorations: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&off).unwrap()).unwrap();
        assert!(!back.ui.window_decorations);
    }

    #[test]
    fn suspend_screen_capture_defaults_on_and_roundtrips_off() {
        let missing: UserSettings = serde_yaml::from_str("{}\n").unwrap();
        assert!(missing.runtime.suspend_screen_capture_when_idle);
        let off = UserSettings {
            runtime: RuntimePrefs {
                suspend_screen_capture_when_idle: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&off).unwrap()).unwrap();
        assert!(!back.runtime.suspend_screen_capture_when_idle);
    }

    #[test]
    fn new_overlay_button_takes_the_overlay_defaults() {
        let overlay = OverlaySettings {
            overlay_default_size: 64.0,
            overlay_default_accent_color: " #ff0000 ".into(),
            overlay_default_icon_color: "#00ff00".into(),
            overlay_gate_default_interval_ms: 900,
            ..OverlaySettings::default()
        };
        let btn = overlay.new_button("b1", "Game");
        assert_eq!((btn.name.as_str(), btn.program.as_str()), ("b1", "Game"));
        assert!((btn.size - 64.0).abs() < f32::EPSILON);
        assert_eq!(btn.border_color, "#ff0000");
        assert_eq!(btn.icon_hover_color, "#ff0000");
        assert_eq!(btn.icon_color, "#00ff00");
        assert_eq!(btn.visibility_gate.interval_ms, 900);
    }

    #[test]
    fn clamp_normalizes_new_fields() {
        let mut s = UserSettings {
            runtime: RuntimePrefs {
                default_hotkey_trigger: "bogus".into(),
                record_wait_threshold_ms: 1,
                ..Default::default()
            },
            ui: UiLayout {
                accent_color: "not-a-color".into(),
                ..Default::default()
            },
            data: DataLifecycle {
                update_check_interval_hours: -5,
                ..Default::default()
            },
            ..Default::default()
        };
        s.clamp();
        assert_eq!(s.runtime.default_hotkey_trigger, "press");
        assert!(s.ui.accent_color.is_empty());
        assert_eq!(
            s.runtime.record_wait_threshold_ms,
            DEFAULT_RECORD_WAIT_THRESHOLD_MS
        );
        assert_eq!(s.data.update_check_interval_hours, 0);
    }

    #[test]
    fn hotkey_while_running_and_font_family_have_labels() {
        assert_eq!(HotkeyWhileRunning::default(), HotkeyWhileRunning::Ignore);
        for p in HotkeyWhileRunning::ALL {
            assert!(!p.label().is_empty());
        }
        assert_eq!(UiFontFamily::default(), UiFontFamily::Standard);
        for f in UiFontFamily::ALL {
            assert!(!f.label().is_empty());
        }
    }

    #[test]
    fn overlay_press_stops_run_defaults_on_when_absent() {
        assert!(UserSettings::default().overlay.overlay_press_stops_run);
        let mut value = serde_yaml::to_value(UserSettings::default()).unwrap();
        let part = value
            .as_mapping_mut()
            .unwrap()
            .get_mut(serde_yaml::Value::String("overlay".into()))
            .unwrap()
            .as_mapping_mut()
            .unwrap();
        part.remove(serde_yaml::Value::String("overlay_press_stops_run".into()));
        let settings: UserSettings = serde_yaml::from_value(value).unwrap();
        assert!(settings.overlay.overlay_press_stops_run);

        let off = UserSettings {
            overlay: OverlaySettings {
                overlay_press_stops_run: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&off).unwrap()).unwrap();
        assert!(!back.overlay.overlay_press_stops_run);
    }

    #[test]
    fn overlay_buttons_in_detection_defaults_on_when_absent() {
        assert!(UserSettings::default().overlay.overlay_buttons_in_detection);
        let mut value = serde_yaml::to_value(UserSettings::default()).unwrap();
        let part = value
            .as_mapping_mut()
            .unwrap()
            .get_mut(serde_yaml::Value::String("overlay".into()))
            .unwrap()
            .as_mapping_mut()
            .unwrap();
        part.remove(serde_yaml::Value::String(
            "overlay_buttons_in_detection".into(),
        ));
        let settings: UserSettings = serde_yaml::from_value(value).unwrap();
        assert!(settings.overlay.overlay_buttons_in_detection);

        let off = UserSettings {
            overlay: OverlaySettings {
                overlay_buttons_in_detection: false,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&off).unwrap()).unwrap();
        assert!(!back.overlay.overlay_buttons_in_detection);
    }

    #[test]
    fn overlay_buttons_over_sqyre_defaults_off_when_absent() {
        assert!(!UserSettings::default().overlay.overlay_buttons_over_sqyre);
        let mut value = serde_yaml::to_value(UserSettings::default()).unwrap();
        let part = value
            .as_mapping_mut()
            .unwrap()
            .get_mut(serde_yaml::Value::String("overlay".into()))
            .unwrap()
            .as_mapping_mut()
            .unwrap();
        part.remove(serde_yaml::Value::String(
            "overlay_buttons_over_sqyre".into(),
        ));
        let settings: UserSettings = serde_yaml::from_value(value).unwrap();
        assert!(!settings.overlay.overlay_buttons_over_sqyre);

        let on = UserSettings {
            overlay: OverlaySettings {
                overlay_buttons_over_sqyre: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&on).unwrap()).unwrap();
        assert!(back.overlay.overlay_buttons_over_sqyre);
    }

    #[test]
    fn click_effect_defaults_off_when_absent() {
        assert!(!UserSettings::default().runtime.click_effect);
        let mut value = serde_yaml::to_value(UserSettings::default()).unwrap();
        let part = value
            .as_mapping_mut()
            .unwrap()
            .get_mut(serde_yaml::Value::String("runtime".into()))
            .unwrap()
            .as_mapping_mut()
            .unwrap();
        part.remove(serde_yaml::Value::String("click_effect".into()));
        let settings: UserSettings = serde_yaml::from_value(value).unwrap();
        assert!(!settings.runtime.click_effect);

        let on = UserSettings {
            runtime: RuntimePrefs {
                click_effect: true,
                ..Default::default()
            },
            ..Default::default()
        };
        let back: UserSettings =
            serde_yaml::from_str(&serde_yaml::to_string(&on).unwrap()).unwrap();
        assert!(back.runtime.click_effect);
    }

    #[test]
    fn clamp_action_log_max_entries() {
        let mut s = UserSettings {
            runtime: RuntimePrefs {
                action_log_max_entries: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        s.clamp();
        assert_eq!(
            s.runtime.action_log_max_entries,
            DEFAULT_ACTION_LOG_MAX_ENTRIES
        );
        s.runtime.action_log_max_entries = 5;
        s.clamp();
        assert_eq!(
            s.runtime.action_log_max_entries,
            bounds::ACTION_LOG_MAX_ENTRIES.min as i32
        );
        s.runtime.action_log_max_entries = 999_999;
        s.clamp();
        assert_eq!(
            s.runtime.action_log_max_entries,
            bounds::ACTION_LOG_MAX_ENTRIES.max as i32
        );
        assert_eq!(
            usize::try_from(bounds::ACTION_LOG_MAX_ENTRIES.max as i32).unwrap(),
            sqyre_ports::MAX_ENTRIES_PER_ACTION
        );
    }

    #[test]
    fn action_log_max_entries_defaults_when_absent() {
        let mut value = serde_yaml::to_value(UserSettings::default()).unwrap();
        let part = value
            .as_mapping_mut()
            .unwrap()
            .get_mut(serde_yaml::Value::String("runtime".into()))
            .unwrap()
            .as_mapping_mut()
            .unwrap();
        part.remove(serde_yaml::Value::String("action_log_max_entries".into()));
        let settings: UserSettings = serde_yaml::from_value(value).unwrap();
        assert_eq!(
            settings.runtime.action_log_max_entries,
            DEFAULT_ACTION_LOG_MAX_ENTRIES
        );
    }

    #[test]
    fn default_worker_threads_caps_at_sixteen() {
        let d = default_worker_threads();
        assert!(d >= 1);
        assert!(d <= DEFAULT_WORKER_THREADS_CAP);
        assert!(d <= available_worker_threads());
        let mut s = UserSettings::default();
        assert_eq!(s.runtime.worker_threads, d);
        s.runtime.worker_threads = 0;
        s.clamp();
        assert_eq!(s.runtime.worker_threads, d);
        s.runtime.worker_threads = available_worker_threads().saturating_add(100);
        s.clamp();
        assert_eq!(s.runtime.worker_threads, available_worker_threads());
    }

    #[test]
    fn program_rename_moves_hotkey_tags_and_nested_paths() {
        let mut s = UserSettings {
            runtime: RuntimePrefs {
                hotkey_tag_filters: vec!["Old".into(), "Old/raid".into(), "keep".into()],
                ..Default::default()
            },
            ..Default::default()
        };
        let rename = |old: &str, new: &str| EntityChange::Renamed {
            target: sqyre_domain::EntityTarget::Program(old.into()),
            new_name: new.into(),
        };
        assert_eq!(s.follow(&rename("Old", "New")).len(), 2);
        assert_eq!(
            s.runtime.hotkey_tag_filters,
            vec![
                "New".to_string(),
                "New/raid".to_string(),
                "keep".to_string()
            ]
        );
        assert!(s.follow(&rename("New", "New")).is_empty());
    }

    #[test]
    fn hotkey_tag_filters_omitted_defaults_empty() {
        let dir = tempdir().unwrap();
        let path = dir.path().join(crate::paths::SETTINGS_FILE);
        std::fs::write(&path, "runtime:\n  save_meta_images: true\n").unwrap();
        let loaded = UserSettings::load_from_path(&path).unwrap();
        assert!(loaded.runtime.hotkey_tag_filters.is_empty());
        assert!(!loaded.runtime.hotkey_tags_while_focused);
        assert!(loaded.runtime.image_search_variant_exit_early);
    }

    #[test]
    fn settings_path_is_under_sqyre_dir() {
        let dir = tempdir().unwrap();
        crate::paths::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            assert_eq!(
                settings_path(),
                dir.path().join(crate::paths::SETTINGS_FILE)
            );
        });
    }

    #[test]
    fn missing_file_uses_clamped_defaults() {
        let dir = tempdir().unwrap();
        let s = UserSettings::load_from_path(dir.path().join("nope.yaml")).unwrap();
        let mut expected = UserSettings::default();
        expected.clamp();
        assert_eq!(s, expected);
    }

    #[test]
    fn move_dir_relocates_tree() {
        let root = tempdir().unwrap();
        let src = root.path().join("old");
        let dst = root.path().join("new");
        fs::create_dir_all(src.join("images")).unwrap();
        fs::write(src.join(crate::paths::DB_FILE), "macros: {}\n").unwrap();
        move_dir(&src, &dst).unwrap();
        assert!(!src.exists());
        assert!(dst.join(crate::paths::DB_FILE).exists());
        assert!(dst.join("images").is_dir());
    }
}
