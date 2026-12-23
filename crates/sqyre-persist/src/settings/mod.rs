//! User settings: the preferences in `settings.yaml` inside the data
//! directory.
//!
//! A stored value that cannot be used — a number outside its range, an
//! unknown choice word, an unknown panic-key name — loads as written,
//! is reported by [`Settings::unusable_rows`], and saves back unchanged
//! until the user chooses a usable one. Nothing is clamped on load or
//! save; the effective value clamps at its point of use. Decode retains
//! an unknown choice word per field instead of failing the file: the
//! one deliberate exception to the choice rule, which governs macro
//! and program files.

pub mod bounds;
mod data;
mod overlay;
mod runtime;
mod sound;
mod ui;

pub use data::DataSettings;
pub use overlay::{default_quick_access_hub_button, repair_quick_access_hub, OverlaySettings};
pub use runtime::RuntimeSettings;
pub use sound::SoundSettings;
pub use ui::{ActionColorPrefs, UiSettings};

use serde::{Deserialize, Serialize};
use sqyre_domain::{
    Bounded, CatalogItemSort, Choice, FieldKind, FieldMut, FieldRef, FieldType, HotkeyTrigger, Key,
    WireEnum,
};

fn io_error(path: std::path::PathBuf, error: crate::PersistError) -> SettingsError {
    let source = match error {
        crate::PersistError::Io { source, .. } => source,
        other => std::io::Error::other(other),
    };
    SettingsError::Io { path, source }
}

/// The settings file in the data directory.
pub const SETTINGS_FILE: &str = "settings.yaml";
const MAX_SETTINGS_BYTES: usize = 1024 * 1024;

/// Why the settings file could not be read or written as a whole. One
/// unusable value never fails the file (see the module docs); this is
/// for the file, not for a field.
#[derive(Debug, thiserror::Error)]
pub enum SettingsError {
    #[error("settings.yaml is too large ({bytes} bytes; max {MAX_SETTINGS_BYTES})")]
    TooLarge {
        /// The file's size in bytes.
        bytes: usize,
    },
    #[error("settings.yaml did not pass the YAML safety check: {0}")]
    Yaml(#[source] sqyre_serialize::SerializeError),
    #[error("settings.yaml did not parse: {0}")]
    Parse(#[source] serde_yaml::Error),
    #[error("settings could not be written as YAML: {0}")]
    Encode(#[source] serde_yaml::Error),
    #[error("{}: {source}", path.display())]
    Io {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
}

/// A stored setting value that cannot be used as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnusableRow {
    /// The setting's dotted key, e.g. `runtime.loop_limit`.
    pub field: &'static str,
    /// Why it cannot be used, in words for the user.
    pub message: String,
}

fn push_row(rows: &mut Vec<UnusableRow>, row: Option<UnusableRow>) {
    if let Some(row) = row {
        rows.push(row);
    }
}

fn range_row(field: &'static str, range: Bounded, value: f64) -> Option<UnusableRow> {
    if range.contains(value) {
        None
    } else {
        Some(UnusableRow {
            field,
            message: format!(
                "{} is {} (allowed {}–{})",
                range.label, value, range.min, range.max
            ),
        })
    }
}

fn retained_row<E: RetainedChoice>(
    field: &'static str,
    value: &Retained<E>,
) -> Option<UnusableRow> {
    match value {
        Retained::Known(_) => None,
        Retained::Unknown(word) => Some(UnusableRow {
            field,
            message: format!("unknown choice {word:?}"),
        }),
    }
}

fn hex_row(field: &'static str, hex: &str) -> Option<UnusableRow> {
    let trimmed = hex.trim();
    if trimmed.is_empty() || sqyre_domain::parse_hex_color(trimmed).is_some() {
        None
    } else {
        Some(UnusableRow {
            field,
            message: format!("{hex:?} is not a colour like #rrggbb"),
        })
    }
}

macro_rules! nested_field_type {
    ($T:ty) => {
        impl FieldType for $T {
            const KIND: FieldKind = FieldKind::Nested(<$T as sqyre_domain::Fields>::FIELDS);

            fn field_ref(&self) -> FieldRef<'_> {
                FieldRef::Nested(self)
            }

            fn field_mut(&mut self) -> FieldMut<'_> {
                FieldMut::Nested(self)
            }
        }
    };
}

nested_field_type!(RuntimeSettings);
nested_field_type!(UiSettings);
nested_field_type!(OverlaySettings);
nested_field_type!(SoundSettings);
nested_field_type!(DataSettings);
nested_field_type!(ActionColorPrefs);

/// All preferences, one group per concern.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, sqyre_domain::Fields)]
#[serde(default)]
pub struct Settings {
    /// Run, hook, search and recording preferences.
    pub runtime: RuntimeSettings,
    /// Appearance and shell-layout preferences.
    pub ui: UiSettings,
    /// Overlay behaviour and new-button defaults.
    pub overlay: OverlaySettings,
    /// Cue-sound preferences.
    pub sound: SoundSettings,
    /// Backup, update-check and session preferences.
    pub data: DataSettings,
}

impl sqyre_domain::Unused for Settings {}

impl Settings {
    /// Load the settings in `data_dir`; a missing file is the defaults.
    pub fn load(data_dir: &crate::DataDir) -> Result<Self, SettingsError> {
        let path = data_dir.settings_file();
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => {
                return Err(SettingsError::Io {
                    path: path.clone(),
                    source: e,
                })
            }
        };
        Self::from_yaml(&text)
    }

    fn from_yaml(text: &str) -> Result<Self, SettingsError> {
        if text.len() > MAX_SETTINGS_BYTES {
            return Err(SettingsError::TooLarge { bytes: text.len() });
        }
        if text.trim().is_empty() {
            return Ok(Self::default());
        }
        sqyre_serialize::check_yaml_safety(text).map_err(SettingsError::Yaml)?;
        serde_yaml::from_str(text).map_err(SettingsError::Parse)
    }

    /// Write the settings to `settings.yaml` in `data_dir`, atomically.
    /// Values are written as held — usable or not; nothing is clamped here.
    pub fn save(&self, data_dir: &crate::DataDir) -> Result<(), SettingsError> {
        data_dir
            .create()
            .map_err(|e| io_error(data_dir.path().to_path_buf(), e))?;
        let text = serde_yaml::to_string(self).map_err(SettingsError::Encode)?;
        let path = data_dir.settings_file();
        crate::fs::atomic_write(&path, text.as_bytes()).map_err(|e| io_error(path, e))
    }

    /// Every stored value that cannot be used as written, in field order.
    /// The settings page marks exactly these rows.
    pub fn unusable_rows(&self) -> Vec<UnusableRow> {
        let mut rows = Vec::new();
        let runtime = &self.runtime;
        push_row(
            &mut rows,
            range_row(
                "runtime.action_log_max_entries",
                bounds::ACTION_LOG_MAX_ENTRIES,
                f64::from(runtime.action_log_max_entries),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.click_flash_ms",
                bounds::CLICK_FLASH_MS,
                f64::from(runtime.click_flash_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.loop_limit",
                Bounded::LOOP_LIMIT,
                f64::from(runtime.loop_limit),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.run_macro_depth",
                Bounded::RUN_MACRO_DEPTH,
                f64::from(runtime.run_macro_depth),
            ),
        );
        // 0 is this setting's unset sentinel (the matcher's own distance);
        // anything past the range's max, or negative, is unusable.
        if runtime.close_match_distance < 0
            || f64::from(runtime.close_match_distance) > Bounded::CLOSE_MATCH_DISTANCE.max
        {
            rows.push(UnusableRow {
                field: "runtime.close_match_distance",
                message: format!(
                    "close match distance (px) is {} (allowed 0–{}; 0 means the matcher's own distance)",
                    runtime.close_match_distance, Bounded::CLOSE_MATCH_DISTANCE.max
                ),
            });
        }
        push_row(
            &mut rows,
            range_row(
                "runtime.log_image_edge",
                Bounded::LOG_IMAGE_EDGE,
                f64::from(runtime.log_image_edge),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.worker_threads",
                bounds::worker_threads(),
                f64::from(runtime.worker_threads),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.memory_logging_interval_ms",
                bounds::MEMORY_SAMPLE_INTERVAL_MS,
                f64::from(runtime.memory_logging_interval_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.default_keyboard_delay_ms",
                bounds::DEFAULT_DELAY_MS,
                f64::from(runtime.default_keyboard_delay_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.default_mouse_delay_ms",
                bounds::DEFAULT_DELAY_MS,
                f64::from(runtime.default_mouse_delay_ms),
            ),
        );
        if let Some(PanicKey::Unknown(word)) = &runtime.panic_key {
            rows.push(UnusableRow {
                field: "runtime.panic_key",
                message: format!("unknown key {word:?}; record a key or turn the panic key off"),
            });
        }
        push_row(
            &mut rows,
            retained_row(
                "runtime.hotkey_while_running",
                &runtime.hotkey_while_running,
            ),
        );
        push_row(
            &mut rows,
            retained_row(
                "runtime.default_hotkey_trigger",
                &runtime.default_hotkey_trigger,
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.record_wait_threshold_ms",
                bounds::RECORD_WAIT_THRESHOLD_MS,
                f64::from(runtime.record_wait_threshold_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.record_move_min_distance",
                bounds::RECORD_MOVE_MIN_DISTANCE,
                f64::from(runtime.record_move_min_distance),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.record_tap_max_ms",
                bounds::RECORD_TAP_MAX_MS,
                f64::from(runtime.record_tap_max_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "runtime.record_snap_point_px",
                bounds::RECORD_SNAP_POINT_PX,
                f64::from(runtime.record_snap_point_px),
            ),
        );
        let ui = &self.ui;
        push_row(
            &mut rows,
            range_row(
                "ui.ui_font_size",
                bounds::UI_FONT_SIZE,
                f64::from(ui.ui_font_size),
            ),
        );
        push_row(
            &mut rows,
            range_row("ui.ui_scale", bounds::UI_SCALE, ui.ui_scale),
        );
        push_row(&mut rows, retained_row("ui.density", &ui.density));
        push_row(
            &mut rows,
            range_row(
                "ui.mono_font_size",
                bounds::MONO_FONT_SIZE,
                f64::from(ui.mono_font_size),
            ),
        );
        push_row(
            &mut rows,
            retained_row("ui.ui_font_family", &ui.ui_font_family),
        );
        push_row(&mut rows, hex_row("ui.accent_color", &ui.accent_color));
        push_row(
            &mut rows,
            retained_row("ui.data_editor_items_sort", &ui.data_editor_items_sort),
        );
        push_row(&mut rows, retained_row("ui.macro_sort", &ui.macro_sort));
        let overlay = &self.overlay;
        push_row(
            &mut rows,
            range_row(
                "overlay.default_button_size",
                Bounded::BUTTON_SIZE,
                overlay.default_button_size,
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "overlay.default_corner_radius",
                Bounded::CORNER_RADIUS,
                overlay.default_corner_radius,
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "overlay.default_border_width",
                Bounded::BORDER_WIDTH,
                overlay.default_border_width,
            ),
        );
        push_row(
            &mut rows,
            hex_row(
                "overlay.default_accent_color",
                &overlay.default_accent_color,
            ),
        );
        push_row(
            &mut rows,
            hex_row("overlay.default_icon_color", &overlay.default_icon_color),
        );
        push_row(
            &mut rows,
            range_row(
                "overlay.default_gate_interval_ms",
                Bounded::GATE_INTERVAL,
                f64::from(overlay.default_gate_interval_ms),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "sound.sound_volume",
                bounds::SOUND_VOLUME,
                self.sound.sound_volume,
            ),
        );
        let data = &self.data;
        push_row(
            &mut rows,
            range_row(
                "data.backup_interval_hours",
                bounds::BACKUP_INTERVAL_HOURS,
                f64::from(data.backup_interval_hours),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "data.backup_max_keep",
                bounds::BACKUP_MAX_KEEP,
                f64::from(data.backup_max_keep),
            ),
        );
        push_row(
            &mut rows,
            range_row(
                "data.update_check_interval_hours",
                bounds::UPDATE_CHECK_INTERVAL_HOURS,
                f64::from(data.update_check_interval_hours),
            ),
        );
        rows
    }
}

/// The key that stops a running macro unless the setting says otherwise.
pub const DEFAULT_PANIC_KEY: Key = Key::Esc;

/// A configured panic key as read from the file: a recognised key, or
/// the stored text that names none (kept, trimmed, saved back
/// unchanged, and no panic key while it stays unknown).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanicKey {
    Key(Key),
    Unknown(String),
}

impl PanicKey {
    /// The key the hooks listen for; `None` while the stored text is unknown.
    pub fn key(&self) -> Option<Key> {
        match self {
            Self::Key(k) => Some(*k),
            Self::Unknown(_) => None,
        }
    }

    /// Hooks-side value of an optional setting: unset and unknown both mean no panic key.
    pub fn active_key(setting: &Option<Self>) -> Option<Key> {
        setting.as_ref().and_then(Self::key)
    }
}

impl Default for PanicKey {
    fn default() -> Self {
        Self::Key(DEFAULT_PANIC_KEY)
    }
}

impl Serialize for PanicKey {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Key(k) => k.serialize(serializer),
            Self::Unknown(text) => serializer.serialize_str(text),
        }
    }
}

impl<'de> Deserialize<'de> for PanicKey {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ok(match Key::try_parse(text.trim()) {
            Some(k) => Self::Key(k),
            None => Self::Unknown(text.trim().to_string()),
        })
    }
}

/// A choice enum whose stored word might name no known value.
pub trait RetainedChoice: Clone + PartialEq + Default + std::fmt::Debug {
    /// Every known value as a choice, in dropdown order.
    const CHOICES: &'static [Choice];
    /// The value a stored word names, case-insensitively after trim.
    fn try_parse_word(word: &str) -> Option<Self>;
    /// The word written for this value.
    fn wire_of(&self) -> &'static str;
    /// The name the UI shows for this value.
    fn label_of(&self) -> &'static str;
}

/// A settings choice as stored: a known value, or the unknown word the
/// file held for it (trimmed, saved back unchanged). Choosing a usable
/// value replaces the unknown word; nothing else rewrites it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Retained<E> {
    Known(E),
    Unknown(String),
}

impl<E: RetainedChoice> Default for Retained<E> {
    fn default() -> Self {
        Self::Known(E::default())
    }
}

impl<E: RetainedChoice> Retained<E> {
    /// The value to act on: the known choice, or the enum's default while
    /// the stored word is unknown (the row stays marked until fixed).
    pub fn effective(&self) -> E {
        match self {
            Self::Known(value) => value.clone(),
            Self::Unknown(_) => E::default(),
        }
    }

    /// Whether the stored word names a known value.
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }
}

impl<E: RetainedChoice> Serialize for Retained<E> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Known(value) => serializer.serialize_str(value.wire_of()),
            Self::Unknown(word) => serializer.serialize_str(word),
        }
    }
}

impl<'de, E: RetainedChoice> Deserialize<'de> for Retained<E> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let trimmed = text.trim();
        Ok(match E::try_parse_word(trimmed) {
            Some(value) => Self::Known(value),
            None => Self::Unknown(trimmed.to_string()),
        })
    }
}

impl<E: RetainedChoice> FieldType for Retained<E> {
    const KIND: FieldKind = FieldKind::Enum(E::CHOICES);

    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Enum(self)
    }

    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Enum(self)
    }
}

impl<E: RetainedChoice> WireEnum for Retained<E> {
    fn wire(&self) -> &'static str {
        match self {
            Self::Known(value) => value.wire_of(),
            Self::Unknown(_) => "",
        }
    }

    fn label(&self) -> &'static str {
        match self {
            Self::Known(value) => value.label_of(),
            Self::Unknown(_) => "Unknown value",
        }
    }

    fn choices(&self) -> &'static [Choice] {
        E::CHOICES
    }

    fn set_wire(&mut self, wire: &str) -> bool {
        match E::try_parse_word(wire) {
            Some(value) => {
                *self = Self::Known(value);
                true
            }
            None => false,
        }
    }
}

/// What a macro's hotkey does when pressed while a macro runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum HotkeyWhileRunning {
    /// Extra presses are dropped while the macro runs.
    #[default]
    Ignore,
    /// Pressing the hotkey again stops the run.
    Stop,
    /// Pressing the hotkey again restarts the macro.
    Restart,
}

impl RetainedChoice for HotkeyWhileRunning {
    const CHOICES: &'static [Choice] = &[
        Choice {
            wire: "ignore",
            label: "Ignore",
        },
        Choice {
            wire: "stop",
            label: "Stop the run",
        },
        Choice {
            wire: "restart",
            label: "Restart",
        },
    ];

    fn try_parse_word(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "ignore" => Some(Self::Ignore),
            "stop" => Some(Self::Stop),
            "restart" => Some(Self::Restart),
            _ => None,
        }
    }

    fn wire_of(&self) -> &'static str {
        match self {
            Self::Ignore => "ignore",
            Self::Stop => "stop",
            Self::Restart => "restart",
        }
    }

    fn label_of(&self) -> &'static str {
        match self {
            Self::Ignore => "Ignore",
            Self::Stop => "Stop the run",
            Self::Restart => "Restart",
        }
    }
}

/// Spacing density for the theme's one gap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiDensity {
    /// Tight gaps.
    Compact,
    /// The default gap.
    #[default]
    Normal,
    /// Loose gaps.
    Spacious,
}

impl RetainedChoice for UiDensity {
    const CHOICES: &'static [Choice] = &[
        Choice {
            wire: "compact",
            label: "Compact",
        },
        Choice {
            wire: "normal",
            label: "Normal",
        },
        Choice {
            wire: "spacious",
            label: "Spacious",
        },
    ];

    fn try_parse_word(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "compact" => Some(Self::Compact),
            "normal" => Some(Self::Normal),
            "spacious" => Some(Self::Spacious),
            _ => None,
        }
    }

    fn wire_of(&self) -> &'static str {
        match self {
            Self::Compact => "compact",
            Self::Normal => "normal",
            Self::Spacious => "spacious",
        }
    }

    fn label_of(&self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Normal => "Normal",
            Self::Spacious => "Spacious",
        }
    }
}

/// The UI text font family.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UiFontFamily {
    /// The standard UI font.
    #[default]
    Standard,
    /// Monospace for all UI text.
    Monospace,
}

impl RetainedChoice for UiFontFamily {
    const CHOICES: &'static [Choice] = &[
        Choice {
            wire: "standard",
            label: "Standard",
        },
        Choice {
            wire: "monospace",
            label: "Monospace",
        },
    ];

    fn try_parse_word(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "standard" => Some(Self::Standard),
            "monospace" => Some(Self::Monospace),
            _ => None,
        }
    }

    fn wire_of(&self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Monospace => "monospace",
        }
    }

    fn label_of(&self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::Monospace => "Monospace",
        }
    }
}

/// A list's name order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ListSort {
    /// A–Z by name key.
    #[default]
    Ascending,
    /// Z–A by name key.
    Descending,
}

impl RetainedChoice for ListSort {
    const CHOICES: &'static [Choice] = &[
        Choice {
            wire: "ascending",
            label: "A to Z",
        },
        Choice {
            wire: "descending",
            label: "Z to A",
        },
    ];

    fn try_parse_word(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "ascending" => Some(Self::Ascending),
            "descending" => Some(Self::Descending),
            _ => None,
        }
    }

    fn wire_of(&self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }

    fn label_of(&self) -> &'static str {
        match self {
            Self::Ascending => "A to Z",
            Self::Descending => "Z to A",
        }
    }
}

impl RetainedChoice for HotkeyTrigger {
    const CHOICES: &'static [Choice] = HotkeyTrigger::CHOICES;

    fn try_parse_word(word: &str) -> Option<Self> {
        Self::try_parse(word)
    }

    fn wire_of(&self) -> &'static str {
        self.as_str()
    }

    fn label_of(&self) -> &'static str {
        self.label()
    }
}

impl RetainedChoice for CatalogItemSort {
    const CHOICES: &'static [Choice] = &[
        Choice {
            wire: "name_asc",
            label: "Name A→Z",
        },
        Choice {
            wire: "name_desc",
            label: "Name Z→A",
        },
        Choice {
            wire: "footprint_large",
            label: "Larger footprint",
        },
        Choice {
            wire: "footprint_small",
            label: "Smaller footprint",
        },
        Choice {
            wire: "tags",
            label: "Tags",
        },
    ];

    fn try_parse_word(word: &str) -> Option<Self> {
        match word.trim().to_ascii_lowercase().as_str() {
            "name_asc" => Some(Self::NameAsc),
            "name_desc" => Some(Self::NameDesc),
            "footprint_large" => Some(Self::FootprintLarge),
            "footprint_small" => Some(Self::FootprintSmall),
            "tags" => Some(Self::Tags),
            _ => None,
        }
    }

    fn wire_of(&self) -> &'static str {
        match self {
            Self::NameAsc => "name_asc",
            Self::NameDesc => "name_desc",
            Self::FootprintLarge => "footprint_large",
            Self::FootprintSmall => "footprint_small",
            Self::Tags => "tags",
        }
    }

    fn label_of(&self) -> &'static str {
        self.label()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir(dir: &tempfile::TempDir) -> crate::DataDir {
        crate::DataDir::at(dir.path().join("data"))
    }

    #[test]
    fn a_missing_file_is_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings::load(&data_dir(&dir)).unwrap();
        assert_eq!(settings, Settings::default());
        assert!(settings.unusable_rows().is_empty());
    }

    #[test]
    fn pre_rewrite_keys_are_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(&dir);
        data.create().unwrap();
        // Flat pre-rewrite keys, none of them nested under the new
        // shape's sections: every preference takes its new default.
        std::fs::write(
            data.path().join(SETTINGS_FILE),
            "loop_limit: 5\npanic_key: F9\nui_font_size: 20\n",
        )
        .unwrap();
        let loaded = Settings::load(&data).unwrap();
        assert_eq!(loaded, Settings::default());
    }

    /// Spacing density is an appearance preference: compact
    /// survives save and load (`settings-preferences.md`).
    #[test]
    fn spacing_density_saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(&dir);
        let mut settings = Settings::default();
        settings.ui.density = Retained::Known(UiDensity::Compact);
        settings.save(&data).unwrap();
        let loaded = Settings::load(&data).unwrap();
        assert_eq!(loaded.ui.density, Retained::Known(UiDensity::Compact));
    }

    #[test]
    fn defaults_round_trip_through_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(&dir);
        Settings::default().save(&data).unwrap();
        let loaded = Settings::load(&data).unwrap();
        assert_eq!(loaded, Settings::default());
    }

    /// An unusable settings file loads as written, marks its rows, and
    /// saves back unchanged until a value is fixed (decision 1).
    #[test]
    fn unusable_values_load_as_written_mark_their_rows_and_save_back_unchanged() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(&dir);
        data.create().unwrap();
        let yaml = "\
runtime:
  loop_limit: 0
  hotkey_while_running: bogus
  panic_key: nonsensekey
ui:
  ui_font_size: 99
  accent_color: nothex
  macro_sort: sideways
sound:
  sound_volume: 2.0
";
        std::fs::write(data.path().join(SETTINGS_FILE), yaml).unwrap();
        let settings = Settings::load(&data).unwrap();
        assert_eq!(settings.runtime.loop_limit, 0);
        assert_eq!(
            settings.runtime.hotkey_while_running,
            Retained::Unknown("bogus".into())
        );
        assert_eq!(
            settings.runtime.panic_key,
            Some(PanicKey::Unknown("nonsensekey".into()))
        );
        assert_eq!(settings.ui.macro_sort, Retained::Unknown("sideways".into()));
        let fields: Vec<&str> = settings
            .unusable_rows()
            .iter()
            .map(|row| row.field)
            .collect();
        assert!(fields.contains(&"runtime.loop_limit"), "{fields:?}");
        assert!(
            fields.contains(&"runtime.hotkey_while_running"),
            "{fields:?}"
        );
        assert!(fields.contains(&"runtime.panic_key"), "{fields:?}");
        assert!(fields.contains(&"ui.ui_font_size"), "{fields:?}");
        assert!(fields.contains(&"ui.accent_color"), "{fields:?}");
        assert!(fields.contains(&"ui.macro_sort"), "{fields:?}");
        assert!(fields.contains(&"sound.sound_volume"), "{fields:?}");
        // Saving another change does not rewrite the unusable values.
        let mut edited = settings.clone();
        edited.sound.play_finish_sound = false;
        edited.save(&data).unwrap();
        let reloaded = Settings::load(&data).unwrap();
        assert_eq!(reloaded, edited);
        assert_eq!(reloaded.runtime.loop_limit, 0);
        assert_eq!(
            reloaded.runtime.hotkey_while_running,
            Retained::Unknown("bogus".into())
        );
    }

    #[test]
    fn choosing_a_usable_value_replaces_the_unknown_word() {
        let mut choice: Retained<ListSort> = Retained::Unknown("sideways".into());
        assert!(!choice.is_known());
        assert_eq!(choice.effective(), ListSort::Ascending);
        let wire: &mut dyn WireEnum = &mut choice;
        assert!(wire.set_wire("descending"));
        assert!(!wire.set_wire("sideways"));
        assert_eq!(choice, Retained::Known(ListSort::Descending));
    }

    #[test]
    fn a_file_that_is_not_yaml_fails_the_load() {
        let dir = tempfile::tempdir().unwrap();
        let data = data_dir(&dir);
        data.create().unwrap();
        std::fs::write(data.path().join(SETTINGS_FILE), "runtime: [1,\n").unwrap();
        let err = Settings::load(&data).expect_err("malformed yaml must fail");
        assert!(
            matches!(err, SettingsError::Yaml(_) | SettingsError::Parse(_)),
            "expected a yaml/parse error, got {err:?}"
        );
    }

    #[test]
    fn the_panic_key_defaults_to_esc_and_unknown_is_none() {
        let mut runtime = RuntimeSettings::default();
        assert_eq!(runtime.panic_key_effective(), Some(Key::Esc));
        runtime.panic_key = None;
        assert_eq!(runtime.panic_key_effective(), None);
        runtime.panic_key = Some(PanicKey::Unknown("xyz".into()));
        assert_eq!(runtime.panic_key_effective(), None);
    }
}
