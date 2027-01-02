use super::*;
use sqyre_domain::OcrMatchMode;

fn word(text: &str, x: i32) -> OcrWord {
    OcrWord {
        text: text.into(),
        rect: DesktopRect::new(x, 10, 20, 8),
    }
}

fn target(text: &str, mode: OcrMatchMode) -> OcrTarget<'_> {
    OcrTarget {
        text,
        mode,
        case_sensitive: false,
    }
}

#[test]
fn a_phrase_is_one_find_over_its_words_and_says_it_is_in_the_text() {
    let words = [word("Iron", 0), word("Ore", 25), word("x3", 50)];
    let finds = VisionOcr::new(PathBuf::new())
        .find(&words, &target("iron ore", OcrMatchMode::Exact))
        .expect("finds");
    assert_eq!(finds.rects, vec![DesktopRect::new(0, 10, 45, 8)]);
    assert!(finds.in_text);
    let none = VisionOcr::new(PathBuf::new())
        .find(&words, &target("gold", OcrMatchMode::Contains))
        .expect("finds");
    assert!(none.rects.is_empty() && !none.in_text);
}

#[test]
fn a_bad_pattern_is_a_pattern_error() {
    let got =
        VisionOcr::new(PathBuf::new()).find(&[word("a", 0)], &target("(", OcrMatchMode::Regex));
    assert!(matches!(got, Err(OcrError::Pattern(_))), "{got:?}");
}

#[test]
fn words_come_back_in_the_regions_pixels_and_blank_words_are_dropped() {
    let boxes = [
        OcrWordBox {
            word: " Iron ".into(),
            left: 20,
            top: 10,
            right: 60,
            bottom: 30,
        },
        OcrWordBox {
            word: "  ".into(),
            left: 0,
            top: 0,
            right: 4,
            bottom: 4,
        },
    ];
    let got = words(&boxes, 2.0);
    assert_eq!(
        got,
        vec![OcrWord {
            text: "Iron".into(),
            rect: DesktopRect::new(10, 5, 20, 10),
        }]
    );
    assert_eq!(words(&boxes, 1.0)[0].rect, DesktopRect::new(20, 10, 40, 20));
}

#[test]
fn preparing_follows_the_actions_fields_and_steps_are_named_and_rgb() {
    let o = options(OcrPrepare {
        grayscale: true,
        blur: 2,
        min_threshold: 0,
        threshold_otsu: true,
        threshold_invert: false,
        resize: 1.5,
    });
    assert!(o.grayscale && o.blur && o.threshold && o.resize);
    assert_eq!((o.blur_amount, o.resize_scale), (2, 1.5));
    let plain = options(OcrPrepare {
        grayscale: false,
        blur: 0,
        min_threshold: 0,
        threshold_otsu: false,
        threshold_invert: false,
        resize: 1.0,
    });
    assert!(!plain.blur && !plain.threshold && !plain.resize);

    let labels: Vec<&str> = [
        OcrPreprocessStage::Grayscale,
        OcrPreprocessStage::Blur,
        OcrPreprocessStage::Threshold,
        OcrPreprocessStage::Resize,
        OcrPreprocessStage::Ready,
    ]
    .into_iter()
    .map(stage_label)
    .collect();
    assert_eq!(
        labels,
        ["Grayscale", "Blur", "Threshold", "Resize", "Ready for OCR"]
    );

    let gray = MatchImage::from_raw(2, 1, 1, vec![7, 9]);
    assert_eq!(
        rgb(&gray).map(|i| i.rgb().to_vec()),
        Some(vec![7, 7, 7, 9, 9, 9])
    );
    let colour = MatchImage::from_raw(1, 1, 3, vec![1, 2, 3]);
    assert_eq!(rgb(&colour).map(|i| i.rgb().to_vec()), Some(vec![1, 2, 3]));
}

#[test]
fn text_is_not_read_without_the_models() {
    let dir = tempfile::tempdir().unwrap();
    let ocr = VisionOcr::new(dir.path().to_path_buf());
    assert!(!ocr.installed());
    assert!(matches!(ocr.engine(), Err(OcrError::NotInstalled)));
}
