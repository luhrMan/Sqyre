//! The panic key setting: a recognised key, or text from `settings.yaml` that is not one.

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use sqyre_domain::Key;

/// Key that stops a running macro unless the setting says otherwise.
pub const DEFAULT_PANIC_KEY: Key = Key::Esc;

/// A configured panic key as read from `settings.yaml`.
///
/// Stored as a plain string. Text that names no [`Key`] (including the empty string)
/// loads as [`PanicKey::Unknown`] instead of failing the whole settings load, saves
/// back unchanged, and acts as no panic key until the user records one or turns it off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PanicKey {
    Key(Key),
    /// Trimmed text from the file that is not a known key name.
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

impl Serialize for PanicKey {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Key(k) => k.serialize(serializer),
            Self::Unknown(text) => serializer.serialize_str(text),
        }
    }
}

impl<'de> Deserialize<'de> for PanicKey {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Ok(match Key::try_parse(&text) {
            Some(k) => Self::Key(k),
            None => Self::Unknown(text.trim().to_string()),
        })
    }
}
