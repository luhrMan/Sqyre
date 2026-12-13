use super::*;

#[test]
fn the_text_is_the_words_in_order() {
    let word = |text: &str| OcrWord {
        text: text.into(),
        rect: DesktopRect::default(),
    };
    let out = OcrOutput {
        words: vec![word("Gold"), word("Coin"), word("x3")],
        steps: Vec::new(),
    };
    assert_eq!(out.text(), "Gold Coin x3");
    assert_eq!(
        OcrOutput {
            words: Vec::new(),
            steps: Vec::new()
        }
        .text(),
        ""
    );
}

#[test]
fn missing_models_say_so() {
    assert!(OcrError::ModelsMissing.to_string().contains("models"));
    let cause: crate::BackendCause = std::sync::Arc::new(std::fmt::Error);
    assert!(OcrError::Pattern(cause).to_string().contains("pattern"));
}
