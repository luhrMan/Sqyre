use super::*;

fn image(label: &str) -> LogImage {
    LogImage::from_rgba(label.into(), 2, 1, vec![0; 8]).expect("2x1")
}

fn find(label: &str, detail: Option<&str>) -> LogFind {
    LogFind {
        label: label.into(),
        detail: detail.map(Into::into),
        screen: DesktopRect::new(1, 2, 3, 4),
        context: None,
    }
}

#[test]
fn an_image_must_fit_its_bytes() {
    assert!(LogImage::from_rgba("a".into(), 2, 1, vec![0; 8]).is_some());
    assert!(LogImage::from_rgba("a".into(), 2, 1, vec![0; 6]).is_none());
    assert!(LogImage::from_rgba("a".into(), 0, 1, Vec::new()).is_none());
}

#[test]
fn entries_read_as_lines() {
    let entries = [
        LogEntry::Section("Attempt 1".into()),
        LogEntry::Text("looking".into()),
        LogEntry::Image(image("region")),
        LogEntry::Finds {
            text: "2 found".into(),
            finds: vec![find("Gold", Some("score 0.98")), find("(4,6)", None)],
        },
        LogEntry::Item(ItemCard {
            title: "Bag".into(),
            summary: "1 hit".into(),
            thumbnail: image("thumb"),
            steps: vec![image("step")],
            details: vec!["variant Original".into()],
            finds: vec![find("Find #1", None)],
        }),
    ];
    let lines: Vec<String> = entries.iter().flat_map(LogEntry::lines).collect();
    assert_eq!(
        lines,
        [
            "─── Attempt 1 ───",
            "looking",
            "[image] region",
            "2 found",
            "  [find] Gold — score 0.98 screen (1,2)-(4,6)",
            "  [find] (4,6) screen (1,2)-(4,6)",
            "[item] Bag — 1 hit",
            "variant Original",
            "  [find] Find #1 screen (1,2)-(4,6)",
        ]
    );
    assert_eq!(entries[3].finds().len(), 2);
    assert_eq!(entries[4].finds().len(), 1);
    assert!(entries[0].finds().is_empty());
}

#[test]
fn the_log_keeps_each_action_apart_and_drops_the_oldest() {
    let log = SharedActionLog::new();
    let (a, b) = (ActionId::new(), ActionId::new());
    for n in 0..4 {
        log.log(a, LogEntry::Text(format!("a{n}")));
    }
    log.log(b, LogEntry::Text("b".into()));
    log.set_max_entries(2);
    assert_eq!(
        log.entries_for(a),
        [LogEntry::Text("a2".into()), LogEntry::Text("a3".into())]
    );
    log.log(a, LogEntry::Text("a4".into()));
    assert_eq!(log.entries_for(a).len(), 2);
    log.clear_for(a);
    assert!(log.entries_for(a).is_empty());
    assert_eq!(log.entries_for(b).len(), 1);
    log.clear();
    assert!(log.entries_for(b).is_empty());
    log.set_max_entries(0);
    log.log(a, LogEntry::Text("one".into()));
    log.log(a, LogEntry::Text("two".into()));
    assert_eq!(
        log.entries_for(a),
        [LogEntry::Text("two".into())],
        "at least one is kept"
    );
}

#[test]
fn shared_image_bytes_count_once() {
    let log = SharedActionLog::new();
    let shown = Arc::new(image("ocr"));
    let action = ActionId::new();
    log.log(action, LogEntry::Image((*shown).clone()));
    log.log(
        action,
        LogEntry::Finds {
            text: "word".into(),
            finds: vec![LogFind {
                context: Some(FindContext::Image {
                    image: Arc::clone(&shown),
                    rect: DesktopRect::default(),
                }),
                ..find("w", None)
            }],
        },
    );
    log.log(
        action,
        LogEntry::Item(ItemCard {
            title: "t".into(),
            summary: "s".into(),
            thumbnail: image("thumb"),
            steps: vec![image("step")],
            details: Vec::new(),
            finds: Vec::new(),
        }),
    );
    assert_eq!(
        log.image_bytes(),
        3 * 8,
        "the OCR image is shown and found on once"
    );
}

#[test]
fn images_and_verbose_lines_follow_their_settings() {
    let log = SharedActionLog::new();
    assert!(log.images_enabled() && log.verbose_enabled());
    log.set_images(false);
    log.set_verbose(false);
    assert!(!log.images_enabled() && !log.verbose_enabled());
}
