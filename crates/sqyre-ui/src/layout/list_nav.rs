//! ↑↓ / Enter for a keyboard-driven list, and moving its selection. Every list
//! and suggestion dropdown steps through [`step_index`], so ↑↓ wrap the same way
//! everywhere.

use egui::{Key, Modifiers};

/// One step through a list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Prev,
    Next,
}

/// A list key taken this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ListNav {
    Step(Step),
    Activate,
}

/// ↓ / ↑ pressed this frame (plain or with modifiers), without consuming them.
pub(crate) fn pressed_step(i: &egui::InputState) -> Option<Step> {
    if i.key_pressed(Key::ArrowDown) {
        Some(Step::Next)
    } else if i.key_pressed(Key::ArrowUp) {
        Some(Step::Prev)
    } else {
        None
    }
}

/// ↓ / ↑ / Enter, consumed so they do not reach widgets under the list.
/// Esc is left to the caller (`widgets::consume_escape`).
pub(crate) fn poll_list_nav(ui: &mut egui::Ui) -> Option<ListNav> {
    ui.input_mut(|i| {
        if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
            Some(ListNav::Step(Step::Next))
        } else if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
            Some(ListNav::Step(Step::Prev))
        } else if i.consume_key(Modifiers::NONE, Key::Enter) {
            Some(ListNav::Activate)
        } else {
            None
        }
    })
}

/// Index one `step` from `current` within `0..len`, wrapping past either end. With
/// no (or a stale) current index, Next starts at the first row and Prev at the last.
pub(crate) fn step_index(current: Option<usize>, len: usize, step: Step) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match (current.filter(|&c| c <= last), step) {
        (Some(c), Step::Next) => {
            if c == last {
                0
            } else {
                c + 1
            }
        }
        (Some(c), Step::Prev) => c.checked_sub(1).unwrap_or(last),
        (None, Step::Next) => 0,
        (None, Step::Prev) => last,
    })
}

/// [`step_index`] over `rows`, keyed by row value.
pub(crate) fn step_key<K: PartialEq + Clone>(
    rows: &[K],
    current: Option<&K>,
    step: Step,
) -> Option<K> {
    let pos = current.and_then(|c| rows.iter().position(|r| r == c));
    step_index(pos, rows.len(), step).map(|i| rows[i].clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_index_wraps_and_enters_from_either_end() {
        assert_eq!(step_index(None, 0, Step::Next), None);
        assert_eq!(step_index(None, 3, Step::Next), Some(0));
        assert_eq!(step_index(None, 3, Step::Prev), Some(2));
        assert_eq!(step_index(Some(1), 3, Step::Next), Some(2));
        assert_eq!(step_index(Some(2), 3, Step::Next), Some(0), "last → first");
        assert_eq!(step_index(Some(0), 3, Step::Prev), Some(2), "first → last");
        assert_eq!(step_index(Some(9), 3, Step::Next), Some(0), "stale → start");
    }

    #[test]
    fn step_key_walks_by_value() {
        let rows = [1, 3, 7];
        assert_eq!(step_key(&rows, Some(&3), Step::Next), Some(7));
        assert_eq!(step_key(&rows, Some(&3), Step::Prev), Some(1));
        assert_eq!(step_key(&rows, Some(&99), Step::Prev), Some(7));
    }
}
