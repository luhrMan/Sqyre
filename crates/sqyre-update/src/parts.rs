//! The files of the optional parts: what Sqyre can do without, downloaded
//! when the user asks for it.

use crate::Pinned;

/// One file of a part, under the name it is kept by.
#[derive(Debug)]
pub struct PartFile {
    pub name: &'static str,
    pub pinned: Pinned,
}

/// The ocrs detection and recognition models, which read text.
pub const TEXT_MODELS: &[PartFile] = &[
    PartFile {
        name: "text-detection.onnx",
        pinned: Pinned {
            url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
            sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
        },
    },
    PartFile {
        name: "text-recognition.onnx",
        pinned: Pinned {
            url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
            sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
        },
    },
];

/// Noto Color Emoji, the font that draws emojis in colour. `sqyre-ui`'s
/// tests draw with the same file, from its assets.
pub const EMOJI_FONT: &[PartFile] = &[PartFile {
    name: "Noto-COLRv1.ttf",
    pinned: Pinned {
        url:
            "https://raw.githubusercontent.com/googlefonts/noto-emoji/v2.051/fonts/Noto-COLRv1.ttf",
        sha256: "0ae57fe58645638523ba35f388d93739d292539a9acb84df5700c81b1e1a28d2",
    },
}];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_emoji_font_is_the_one_the_tests_draw_with() {
        let font = include_bytes!("../../sqyre-ui/assets/emoji/Noto-COLRv1.ttf");
        assert!(EMOJI_FONT[0].pinned.is(font));
    }
}
