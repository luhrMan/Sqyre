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
mod logging;
mod overlay;
mod runtime;
mod sound;
mod ui;

pub use data::DataSettings;
pub use logging::LoggingSettings;
pub use overlay::{default_quick_access_hub_button, repair_quick_access_hub, OverlaySettings};
pub use runtime::RuntimeSettings;
pub use sound::SoundSettings;
pub use ui::{ActionColorPrefs, PartColorPrefs, UiSettings};

use serde::{Deserialize, Serialize};
use sqyre_domain::{
    string_enum, CatalogItemSort, Choice, FieldKind, FieldMut, FieldRef, FieldType, HotkeyTrigger,
    Key, ListSort, Visit, WireEnum,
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
    /// The settings group holding it, e.g. `runtime`.
    pub group: &'static str,
    /// Its key in the group, outermost first where it is nested:
    /// `["action_colors", "wait"]`.
    pub keys: Vec<&'static str>,
    /// Why it cannot be used, in words for the user.
    pub message: String,
}

/// Why `field` cannot be used as stored; `None` when it can.
fn unusable(field: FieldRef<'_>) -> Option<String> {
    match field {
        FieldRef::Bounded(number, range) => {
            let value = number.get().filter(|value| !range.contains(*value))?;
            Some(format!(
                "{} is {} (allowed {}–{})",
                range.label, value, range.min, range.max
            ))
        }
        FieldRef::Enum(choice) => choice
            .unknown()
            .map(|word| format!("unknown choice {word:?}")),
        FieldRef::HexColor(hex) => {
            let usable = hex.trim().is_empty() || sqyre_domain::Rgb::parse(hex).is_some();
            (!usable).then(|| format!("{hex:?} is not a colour like #rrggbb"))
        }
        _ => None,
    }
}

/// Adds a row for each unusable field of `value`, which is at `keys` in
/// `group`.
fn push_unusable(
    rows: &mut Vec<UnusableRow>,
    group: &'static str,
    keys: &[&'static str],
    value: &dyn Visit,
) {
    value.visit(&mut |spec, field| {
        let keys = [keys, &[spec.key]].concat();
        if let FieldRef::Nested(inner) = field {
            push_unusable(rows, group, &keys, inner);
        } else if let Some(message) = unusable(field) {
            rows.push(UnusableRow {
                group,
                keys,
                message,
            });
        }
    });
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
nested_field_type!(LoggingSettings);
nested_field_type!(ActionColorPrefs);
nested_field_type!(PartColorPrefs);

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
    /// The log types the terminal shows.
    pub logging: LoggingSettings,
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

    /// Every stored value that cannot be used as written: the fields' in
    /// their order, then the panic key's, which the page records with a
    /// control of its own. The settings page marks exactly these rows.
    pub fn unusable_rows(&self) -> Vec<UnusableRow> {
        let mut rows = Vec::new();
        self.visit(&mut |group, settings| {
            if let FieldRef::Nested(settings) = settings {
                push_unusable(&mut rows, group.key, &[], settings);
            }
        });
        if let Some(PanicKey::Unknown(word)) = &self.runtime.panic_key {
            rows.push(UnusableRow {
                group: "runtime",
                keys: vec!["panic_key"],
                message: format!("unknown key {word:?}; record a key or turn the panic key off"),
            });
        }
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

    /// Store `value`, unless it is acted on already: an unknown word then
    /// stays as written.
    pub fn keep(&mut self, value: E)
    where
        E: PartialEq,
    {
        if self.effective() != value {
            *self = Self::Known(value);
        }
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

    fn unknown(&self) -> Option<&str> {
        match self {
            Self::Known(_) => None,
            Self::Unknown(word) => Some(word),
        }
    }
}

/// Lets a [`Retained`] hold each of these string enums.
macro_rules! retained_choices {
    ($($Name:ident),+ $(,)?) => {$(
        impl RetainedChoice for $Name {
            const CHOICES: &'static [Choice] = $Name::CHOICES;

            fn try_parse_word(word: &str) -> Option<Self> {
                $Name::try_parse(word)
            }

            fn wire_of(&self) -> &'static str {
                self.as_str()
            }

            fn label_of(&self) -> &'static str {
                self.label()
            }
        }
    )+};
}

retained_choices!(
    CatalogItemSort,
    HotkeyTrigger,
    HotkeyWhileRunning,
    ListSort,
    UiDensity,
    UiFontFamily,
);

string_enum! {
    /// What a macro's hotkey does when pressed while a macro runs.
    #[derive(Default)]
    pub enum HotkeyWhileRunning {
        /// Extra presses are dropped while the macro runs.
        #[default]
        Ignore = "ignore" => "Ignore",
        /// Pressing the hotkey again stops the run.
        Stop = "stop" => "Stop the run",
        /// Pressing the hotkey again restarts the macro.
        Restart = "restart" => "Restart",
    }
}

string_enum! {
    /// Spacing density for the theme's one gap.
    #[derive(Default)]
    pub enum UiDensity {
        /// Tight gaps.
        Compact = "compact" => "Compact",
        /// The default gap.
        #[default]
        Normal = "normal" => "Normal",
        /// Loose gaps.
        Spacious = "spacious" => "Spacious",
    }
}

string_enum! {
    /// The UI text font family.
    #[derive(Default)]
    pub enum UiFontFamily {
        /// The standard UI font.
        #[default]
        Standard = "standard" => "Standard",
        /// Monospace for all UI text.
        Monospace = "monospace" => "Monospace",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data_dir(dir: &tempfile::TempDir) -> crate::DataDir {
        crate::DataDir::at(dir.path().join("data"))
    }

    #[test]
    fn keeping_the_value_acted_on_leaves_an_unknown_word() {
        use sqyre_domain::ListSort;
        let unknown = Retained::Unknown("sideways".to_string());
        let mut sort = unknown.clone();
        sort.keep(ListSort::default());
        assert_eq!(sort, unknown);
        sort.keep(ListSort::Descending);
        assert_eq!(sort, Retained::Known(ListSort::Descending));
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
  action_colors:
    wait: nothex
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
        let rows: Vec<String> = settings
            .unusable_rows()
            .iter()
            .map(|row| format!("{}.{}: {}", row.group, row.keys.join("."), row.message))
            .collect();
        assert_eq!(
            rows,
            [
                "runtime.loop_limit: loop limit is 0 (allowed 1–10000000)",
                "runtime.hotkey_while_running: unknown choice \"bogus\"",
                "ui.ui_font_size: font size is 99 (allowed 10–28)",
                "ui.accent_color: \"nothex\" is not a colour like #rrggbb",
                "ui.action_colors.wait: \"nothex\" is not a colour like #rrggbb",
                "ui.macro_sort: unknown choice \"sideways\"",
                "sound.sound_volume: sound volume is 2 (allowed 0–1)",
                "runtime.panic_key: unknown key \"nonsensekey\"; record a key or turn the panic key off",
            ]
        );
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

    /// Each choice's stored word and label, in the order the dropdown
    /// lists them. The words are what settings files hold.
    #[test]
    fn every_choice_keeps_its_stored_word_and_label() {
        fn check<E: RetainedChoice>(expected: &[(E, &str, &str)]) {
            let listed: Vec<_> = E::CHOICES.iter().map(|c| (c.wire, c.label)).collect();
            let words: Vec<_> = expected.iter().map(|(_, w, l)| (*w, *l)).collect();
            assert_eq!(listed, words);
            for (value, word, label) in expected {
                let known = Retained::Known(value.clone());
                assert_eq!(WireEnum::wire(&known), *word);
                assert_eq!(WireEnum::label(&known), *label);
                assert_eq!(serde_yaml::to_string(&known).unwrap(), format!("{word}\n"));
                for spelled in [word.to_string(), format!("'  {} '", word.to_uppercase())] {
                    let read: Retained<E> = serde_yaml::from_str(&spelled).unwrap();
                    assert_eq!(read, known, "{spelled}");
                }
            }
        }
        check(&[
            (HotkeyWhileRunning::Ignore, "ignore", "Ignore"),
            (HotkeyWhileRunning::Stop, "stop", "Stop the run"),
            (HotkeyWhileRunning::Restart, "restart", "Restart"),
        ]);
        check(&[
            (HotkeyTrigger::Press, "press", "On press"),
            (HotkeyTrigger::Release, "release", "On release"),
        ]);
        check(&[
            (UiDensity::Compact, "compact", "Compact"),
            (UiDensity::Normal, "normal", "Normal"),
            (UiDensity::Spacious, "spacious", "Spacious"),
        ]);
        check(&[
            (UiFontFamily::Standard, "standard", "Standard"),
            (UiFontFamily::Monospace, "monospace", "Monospace"),
        ]);
        check(&[
            (ListSort::Ascending, "ascending", "A to Z"),
            (ListSort::Descending, "descending", "Z to A"),
        ]);
        check(&[
            (CatalogItemSort::NameAsc, "name_asc", "Name A→Z"),
            (CatalogItemSort::NameDesc, "name_desc", "Name Z→A"),
            (
                CatalogItemSort::FootprintLarge,
                "footprint_large",
                "Larger footprint",
            ),
            (
                CatalogItemSort::FootprintSmall,
                "footprint_small",
                "Smaller footprint",
            ),
            (CatalogItemSort::Tags, "tags", "Tags"),
        ]);
    }

    #[test]
    fn choosing_a_usable_value_replaces_the_unknown_word() {
        let mut choice: Retained<ListSort> = Retained::Unknown("sideways".into());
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
