use super::*;
use crate::{CaptureStatus, OcrPrepare, PixelInput};
use sqyre_next_domain::{MatchMethod, Percent, PlaneFlip, Rgb};
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

fn region() -> ImageBuf {
    ImageBuf::new(1, 1, vec![0, 0, 0]).expect("1x1")
}

#[test]
fn recording_input_keeps_the_order_and_follows_the_pointer() {
    let input = RecordingInput::new();
    assert_eq!(input.cursor(), None);
    input.move_to(3, 4, Motion::Jump).expect("move");
    input.button(MouseButton::Left, Stroke::Down).expect("down");
    input.scroll(ScrollDirection::Up).expect("scroll");
    input.key(Key::Esc, Stroke::Up).expect("key");
    input.type_char('é').expect("char");
    input.write_clipboard("hi").expect("clipboard");
    input.release_all().expect("release");
    assert_eq!(input.cursor(), Some((3, 4)));
    assert_eq!(
        input.sent(),
        [
            Sent::Move {
                x: 3,
                y: 4,
                motion: Motion::Jump
            },
            Sent::Button(MouseButton::Left, Stroke::Down),
            Sent::Scroll(ScrollDirection::Up),
            Sent::Key(Key::Esc, Stroke::Up),
            Sent::Char('é'),
            Sent::Clipboard("hi".into()),
            Sent::ReleaseAll,
        ]
    );
}

#[test]
fn an_idle_session_is_ready_and_quiet() {
    let session = IdleSession::default();
    assert_eq!(
        session.status(),
        CaptureStatus {
            ready: true,
            screen_granted: true,
            input_ready: true,
            ..CaptureStatus::default()
        }
    );
    session.request_screen_picker();
    session.revoke_grants();
    session.nudge_after_ui_hide();
    session.release_frame_cache();
    session.set_suspend_on_idle(true);
    assert_eq!(session.cursor(CursorSource::Desktop), None);
    assert_eq!(
        session.release_idle_frame_cache(Duration::from_secs(1)),
        None
    );
    assert_eq!(session.frames_delivered(), 0);
    let warned = IdleSession {
        warning: Some(SessionWarning::NeedsPortal),
    };
    assert_eq!(warned.warning(), Some(SessionWarning::NeedsPortal));
}

#[test]
fn listed_windows_report_the_last_activated_as_active() {
    let windows = ListedWindows::new(vec![window("A", "a", "/a")]);
    assert_eq!(windows.active().expect("active"), None);
    windows.activate(&window("A", "a", "/a")).expect("activate");
    assert_eq!(
        windows.active().expect("active"),
        Some(window("A", "a", "/a"))
    );
}

#[test]
fn scripted_searches_answer_in_order_then_find_nothing() {
    let mut found = ScriptedSearch::nothing();
    found.hits.push(crate::Hit {
        x: 1,
        y: 2,
        score: 0.9,
    });
    let search = ScriptedSearch::new(vec![Ok(found.clone())]);
    let region = region();
    let input = SearchInput {
        region: &region,
        template: Path::new("Bag~Original.png"),
        mask: None,
        blur: 0,
        flip: PlaneFlip::None,
        method: MatchMethod::CcoeffNormed,
        scale: Percent(100),
        threshold: 0.9,
        close_distance: None,
    };
    assert_eq!(search.search(&input).expect("first"), found);
    assert_eq!(
        search.search(&input).expect("second"),
        ScriptedSearch::nothing()
    );
    assert_eq!(search.asked().len(), 2);

    let pixels = ScriptedPixels::new(vec![vec![(5, 5)]]);
    let input = PixelInput {
        region: &region,
        color: Rgb { r: 1, g: 2, b: 3 },
        tolerance: Percent(0),
        close_distance: None,
    };
    assert_eq!(pixels.find(&input), [(5, 5)]);
    assert!(pixels.find(&input).is_empty());

    let cause: crate::BackendCause = std::sync::Arc::new(std::fmt::Error);
    let ocr = ScriptedOcr::new(vec![Err(OcrError::Backend {
        op: "read",
        source: cause,
    })]);
    let input = OcrInput {
        region: &region,
        prepare: OcrPrepare {
            grayscale: false,
            blur: 0,
            min_threshold: 0,
            threshold_otsu: false,
            threshold_invert: false,
            resize: 1.0,
        },
    };
    assert!(matches!(
        ocr.recognize(&input, false),
        Err(OcrError::Backend { op: "read", .. })
    ));
    assert!(ocr
        .recognize(&input, false)
        .expect("no text")
        .words
        .is_empty());
    let words = [
        crate::OcrWord {
            text: "Start".into(),
            rect: DesktopRect::new(1, 1, 5, 2),
        },
        crate::OcrWord {
            text: "Game".into(),
            rect: DesktopRect::new(8, 1, 5, 2),
        },
    ];
    let target = |text, case_sensitive| crate::OcrTarget {
        text,
        mode: sqyre_next_domain::OcrMatchMode::Contains,
        case_sensitive,
    };
    let finds = ocr.find(&words, &target("start", false)).expect("find");
    assert_eq!(finds.rects, [DesktopRect::new(1, 1, 5, 2)]);
    assert!(finds.in_text);
    let finds = ocr.find(&words, &target("start", true)).expect("find");
    assert!(finds.rects.is_empty() && !finds.in_text);
    let finds = ocr.find(&words, &target("t Game", false)).expect("find");
    assert!(finds.rects.is_empty() && finds.in_text, "across two words");
}

#[test]
fn scripted_waits_end_stopped_when_stopped_or_out_of_answers() {
    let chord = ChordWait {
        keys: vec![Key::Esc],
        hold_repeat: false,
    };
    let waiter = ScriptedWaiter::new(vec![Ok(WaitOutcome::Done(0))]);
    let never = StopSignal::never();
    assert!(matches!(
        waiter.wait_for_chord(&[], &never),
        Err(WaitError::NoChords)
    ));
    assert_eq!(
        waiter
            .wait_for_chord(std::slice::from_ref(&chord), &never)
            .expect("wait"),
        WaitOutcome::Done(0)
    );
    assert_eq!(
        waiter
            .wait_for_chord(std::slice::from_ref(&chord), &never)
            .expect("wait"),
        WaitOutcome::Stopped
    );
    let stopped = StopSignal::of(Arc::new(AtomicBool::new(true)));
    let prompt = ScriptedPrompt::new(vec![Ok(PromptOutcome::Cancelled)]);
    assert_eq!(
        prompt.ask("?", &[], &stopped).expect("ask"),
        PromptOutcome::Stopped
    );
    assert_eq!(
        prompt.ask("?", &[], &never).expect("ask"),
        PromptOutcome::Cancelled
    );
    assert_eq!(
        prompt.ask("?", &[], &never).expect("ask"),
        PromptOutcome::Stopped
    );
}

#[test]
fn scripted_picks_answer_in_order_then_cancel_and_record_reveals() {
    use crate::FileFilter;
    assert_eq!(
        FileFilter::Images.extensions(),
        ["png", "jpg", "jpeg", "bmp"]
    );
    assert_eq!(FileFilter::Zip.mime_types(), ["application/zip"]);
    assert_eq!(FileFilter::Audio.extensions(), ["mp3"]);

    let picker = ScriptedPicker::new(vec![
        Ok(PickOutcome::Picked(PathBuf::from("/tmp/sword.png"))),
        Ok(PickOutcome::Picked(PathBuf::from("/tmp/data"))),
    ]);
    let file_req = FilePickRequest {
        title: "Add icon variant".into(),
        start_dir: None,
        filter: FileFilter::Images,
    };
    let folder_req = FilePickRequest {
        title: "Move data folder".into(),
        start_dir: Some(PathBuf::from("/tmp")),
        filter: FileFilter::Images,
    };
    assert_eq!(
        picker.pick_file(&file_req).expect("picked"),
        PickOutcome::Picked(PathBuf::from("/tmp/sword.png"))
    );
    assert_eq!(
        picker.pick_folder(&folder_req).expect("picked"),
        PickOutcome::Picked(PathBuf::from("/tmp/data"))
    );
    assert_eq!(
        picker.pick_file(&file_req).expect("cancelled"),
        PickOutcome::Cancelled,
        "after the script the user cancels"
    );
    assert_eq!(picker.asked(), vec![file_req.clone(), folder_req, file_req]);

    let revealer = RecordingRevealer::new();
    revealer
        .reveal(Path::new("/games/farm/farm.exe"))
        .expect("revealed");
    assert_eq!(
        revealer.revealed(),
        vec![PathBuf::from("/games/farm/farm.exe")]
    );

    let failing = RecordingRevealer::scripted(vec![Err(RevealError::NotFound {
        path: PathBuf::from("/games/farm/farm.exe"),
    })]);
    assert!(matches!(
        failing.reveal(Path::new("/games/farm/farm.exe")),
        Err(RevealError::NotFound { .. })
    ));
    failing
        .reveal(Path::new("/games/farm/farm.exe"))
        .expect("after the script, reveals succeed");
    assert_eq!(
        failing.revealed().len(),
        2,
        "attempts are recorded either way"
    );

    let windows = ListedWindows::failing(crate::FocusError::Unsupported);
    assert!(matches!(
        windows.list(),
        Err(crate::FocusError::Unsupported)
    ));
}

#[test]
fn a_map_lookup_misses_unknown_names() {
    let checked =
        RunnableMacro::check(&sqyre_next_domain::Macro::new(0, Vec::new())).expect("valid");
    let lookup = MapLookup::new()
        .with("Farm", Err(LookupError::Missing))
        .with("Mine", Ok(checked));
    let mine = lookup.get(&NameKey::of("MINE")).expect("found");
    assert_eq!(mine.name.as_str(), "Mine", "the name as spelled");
    assert!(matches!(
        lookup.get(&NameKey::of("farm")),
        Err(LookupError::Missing)
    ));
    assert!(matches!(
        lookup.get(&NameKey::of("Other")),
        Err(LookupError::Missing)
    ));
    let catalog = MapCatalog::default();
    assert!(catalog.programs().is_empty());
    assert!(catalog
        .variant_files(&NameKey::of("P"), &NameKey::of("I"))
        .is_empty());
    assert_eq!(
        catalog.mask_file(&NameKey::of("P"), &NameKey::of("M")),
        None
    );
}
