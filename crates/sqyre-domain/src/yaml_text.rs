//! How a word of a YAML document reads.

use serde_yaml::Value;

/// Whether `text`, written with no quotes, is read as that text.
pub fn reads_as_itself(text: &str) -> bool {
    serde_yaml::from_str(text).is_ok_and(|value: Value| value.as_str() == Some(text))
}

/// Whether `word`, written with no quotes, is read as a number, a yes or no,
/// or nothing.
pub fn reads_as_literal(word: &str) -> bool {
    let one_word = !word.is_empty() && !word.contains(char::is_whitespace);
    one_word
        && serde_yaml::from_str(word)
            .is_ok_and(|value: Value| value.is_number() || value.is_bool() || value.is_null())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_a_text_a_literal_or_neither() {
        for text in ["Shop~Potion 2", "it's", "a, b", "C:\\games"] {
            assert!(reads_as_itself(text) && !reads_as_literal(text), "{text}");
        }
        for word in [
            "12", "-0.5", "0x1F", ".inf", "true", "True", "null", "~", "&a",
        ] {
            assert!(!reads_as_itself(word) && reads_as_literal(word), "{word}");
        }
        for text in ["", " a", "a: b", "- a", "a #b", "[a", "@a", "!a b"] {
            assert!(!reads_as_itself(text) && !reads_as_literal(text), "{text}");
        }
    }
}
