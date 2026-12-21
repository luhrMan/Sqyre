//! A press of a key or a mouse button: the Press action and Navigate
//! Select's select.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::fields::Unused;
use super::model::{MouseButton, PressState};
use crate::{DelayClass, Key};

/// What a press presses: a key or a mouse button. Written under its own
/// key, `key: a` or `button: left`, since a key and a button can share a
/// name (`left`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, crate::Fields)]
pub enum PressInput {
    /// A key on the keyboard.
    Key(Key),
    /// A mouse button.
    Button(MouseButton),
}

impl Default for PressInput {
    /// The left mouse button, as a new Press starts.
    fn default() -> Self {
        Self::Button(MouseButton::Left)
    }
}

impl PressInput {
    /// The macro delay that follows pressing this.
    pub const fn delay_class(self) -> DelayClass {
        match self {
            Self::Key(_) => DelayClass::Keyboard,
            Self::Button(_) => DelayClass::Mouse,
        }
    }
}

impl fmt::Display for PressInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Key(key) => write!(f, "{key}"),
            Self::Button(button) => write!(f, "{} button", button.label()),
        }
    }
}

/// One press: a key's or a mouse button's down, up, or down then up (Tap).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Press {
    /// The key or mouse button pressed, written `key: a` or `button: left`.
    #[serde(flatten, with = "press_input")]
    #[field(summary = tree)]
    pub input: PressInput,
    /// Down, up, or down then up.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(summary = tree)]
    pub state: PressState,
}

impl Unused for Press {}

impl Press {
    pub const fn new(input: PressInput, state: PressState) -> Self {
        Self { input, state }
    }

    /// The release that pairs with this press when it is a Down.
    pub fn matching_release(self) -> Option<Self> {
        self.state.is_down().then_some(Self {
            state: PressState::Up,
            ..self
        })
    }

    /// `other` presses the same input the opposite way (Down ↔ Up; Tap does
    /// not pair).
    pub fn pairs_with(self, other: Self) -> bool {
        self.input == other.input
            && matches!(
                (self.state, other.state),
                (PressState::Down, PressState::Up) | (PressState::Up, PressState::Down)
            )
    }
}

impl fmt::Display for Press {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}", self.input, self.state.label())
    }
}

/// A written press that does not name exactly one input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PressError {
    #[error("a press names a key or a button")]
    NoInput,
    #[error("a press names a key or a button, not both")]
    TwoInputs,
}

/// A [`PressInput`] as written beside the press's other keys: exactly one
/// of `key` and `button`.
mod press_input {
    use serde::{de::Error as _, Deserialize, Deserializer, Serialize, Serializer};

    use super::{PressError, PressInput};
    use crate::action::model::MouseButton;
    use crate::Key;

    #[derive(Serialize, Deserialize)]
    struct Written {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key: Option<Key>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        button: Option<MouseButton>,
    }

    pub fn serialize<S: Serializer>(input: &PressInput, s: S) -> Result<S::Ok, S::Error> {
        let written = match *input {
            PressInput::Key(key) => Written {
                key: Some(key),
                button: None,
            },
            PressInput::Button(button) => Written {
                key: None,
                button: Some(button),
            },
        };
        written.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<PressInput, D::Error> {
        let w = Written::deserialize(d)?;
        match (w.key, w.button) {
            (Some(key), None) => Ok(PressInput::Key(key)),
            (None, Some(button)) => Ok(PressInput::Button(button)),
            (None, None) => Err(D::Error::custom(PressError::NoInput)),
            (Some(_), Some(_)) => Err(D::Error::custom(PressError::TwoInputs)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(yaml: &str) -> Result<Press, serde_yaml::Error> {
        serde_yaml::from_str(yaml)
    }

    /// playback-input.md: a press sends its key's or mouse button's down,
    /// up, or down then up; it names exactly one of them.
    #[test]
    fn a_press_names_one_key_or_one_button() {
        assert_eq!(
            press("key: left").unwrap(),
            Press::new(PressInput::Key(Key::Left), PressState::Tap)
        );
        assert_eq!(
            press("button: left\nstate: down").unwrap(),
            Press::new(PressInput::Button(MouseButton::Left), PressState::Down)
        );
        let none = press("state: up").unwrap_err().to_string();
        assert!(none.contains("names a key or a button"), "{none}");
        let both = press("key: a\nbutton: left").unwrap_err().to_string();
        assert!(both.contains("not both"), "{both}");
        assert!(press("button: scroll").is_err());
        assert!(press("key: a\nstate: hold").is_err());
    }

    #[test]
    fn a_press_writes_its_input_under_its_own_key_and_tap_by_omission() {
        let yaml = |p: Press| serde_yaml::to_string(&p).unwrap();
        assert_eq!(yaml(Press::default()), "button: left\n");
        assert_eq!(
            yaml(Press::new(PressInput::Key(Key::E), PressState::Down)),
            "key: e\nstate: down\n"
        );
    }

    #[test]
    fn a_down_pairs_with_the_up_of_the_same_input() {
        let a_down = Press::new(PressInput::Key(Key::A), PressState::Down);
        let a_up = a_down.matching_release().unwrap();
        assert_eq!(a_up.state, PressState::Up);
        assert!(a_down.pairs_with(a_up) && a_up.pairs_with(a_down));
        let left_up = Press::new(PressInput::Button(MouseButton::Left), PressState::Up);
        assert!(!a_down.pairs_with(left_up));
        let tap = Press::new(PressInput::Key(Key::A), PressState::Tap);
        assert!(tap.matching_release().is_none() && !tap.pairs_with(a_up));
    }

    #[test]
    fn a_press_says_what_and_how() {
        assert_eq!(
            Press::new(PressInput::Button(MouseButton::Right), PressState::Down).to_string(),
            "Right button Down"
        );
        assert_eq!(
            Press::new(PressInput::Key(Key::Ctrl), PressState::Tap).to_string(),
            "ctrl Tap"
        );
    }
}
