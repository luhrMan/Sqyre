//! A press of a key or a mouse button: the Press action and Navigate
//! Select's select.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use super::model::{MouseButton, PressState};
use crate::{DelayClass, Key};

/// What a press presses: a key or a mouse button. Written under its own
/// key, `key: a` or `button: left`, since a key and a button can share a
/// name (`left`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PressInput {
    Key(Key),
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(try_from = "PressWire", into = "PressWire")]
pub struct Press {
    pub input: PressInput,
    pub state: PressState,
}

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

/// A press as written: exactly one of `key` and `button`.
#[derive(Serialize, Deserialize)]
struct PressWire {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    key: Option<Key>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    button: Option<MouseButton>,
    #[serde(default, skip_serializing_if = "crate::is_default")]
    state: PressState,
}

/// A written press that does not name exactly one input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PressError {
    #[error("a press names a key or a button")]
    NoInput,
    #[error("a press names a key or a button, not both")]
    TwoInputs,
}

impl TryFrom<PressWire> for Press {
    type Error = PressError;

    fn try_from(w: PressWire) -> Result<Self, PressError> {
        let input = match (w.key, w.button) {
            (Some(key), None) => PressInput::Key(key),
            (None, Some(button)) => PressInput::Button(button),
            (None, None) => return Err(PressError::NoInput),
            (Some(_), Some(_)) => return Err(PressError::TwoInputs),
        };
        Ok(Self::new(input, w.state))
    }
}

impl From<Press> for PressWire {
    fn from(p: Press) -> Self {
        let (key, button) = match p.input {
            PressInput::Key(key) => (Some(key), None),
            PressInput::Button(button) => (None, Some(button)),
        };
        Self {
            key,
            button,
            state: p.state,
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
