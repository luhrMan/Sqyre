//! Fakes for every port, for headless tests here and in the crates above.
//! Only tests turn this module on (`test-support`).

use crate::Capture;
use crate::{
    CaptureError, CaptureSession, CaptureStatus, ChordWait, ContinueWaiter, CursorSource,
    DesktopRect, FilePickError, FilePickRequest, FilePicker, FocusError, FrameToken, Freshness,
    HeldInputs, HeldSpan, ImageBuf, Input, InputError, LookupError, MacroLookup, Monitor,
    MonitorLayout, Motion, NamedMacro, Ocr, OcrError, OcrFinds, OcrInput, OcrOutput, OcrTarget,
    OcrWord, PathRevealer, PickOutcome, PixelInput, PixelSearch, PromptError, PromptOutcome,
    RevealError, RunCatalog, RunPrompt, ScreenCapturer, SearchError, SearchInput, SearchOutput,
    SessionWarning, StopSignal, Stroke, TemplateSearch, Tray, TrayCommand, WaitError, WaitOutcome,
    WindowFocuser, WindowInfo,
};
use parking_lot::Mutex;
use sqyre_domain::{
    kind, Entities, EntityName, Key, MonitorSlot, MouseButton, NameKey, Program, PromptQuestion,
    ScrollDirection,
};
use sqyre_validate::RunnableMacro;
use std::collections::{BTreeMap, VecDeque};
use std::num::NonZeroU32;
use std::path::PathBuf;

/// A window as the OS would list it, without an icon.
pub fn window(title: &str, process_name: &str, process_path: &str) -> WindowInfo {
    WindowInfo {
        title: title.into(),
        process_name: process_name.into(),
        process_path: process_path.into(),
        icon: None,
    }
}

/// A desktop of one colour. Each [`Freshness::Fresh`] capture is a new frame.
#[derive(Debug)]
pub struct SolidCapturer {
    bounds: DesktopRect,
    color: [u8; 3],
    frame: Mutex<u64>,
    buttons_in_detection: Mutex<Vec<bool>>,
}

impl SolidCapturer {
    pub fn new(bounds: DesktopRect, color: [u8; 3]) -> Self {
        Self {
            bounds,
            color,
            frame: Mutex::new(1),
            buttons_in_detection: Mutex::default(),
        }
    }

    /// What "appear in detection" was set to, in order.
    pub fn buttons_in_detection(&self) -> Vec<bool> {
        self.buttons_in_detection.lock().clone()
    }
}

impl ScreenCapturer for SolidCapturer {
    /// It keeps no frame.
    fn hold(&self) -> HeldSpan {
        HeldSpan::none()
    }

    fn virtual_bounds(&self) -> Result<DesktopRect, CaptureError> {
        Ok(self.bounds)
    }

    fn capture(&self, rect: DesktopRect, freshness: Freshness) -> Result<Capture, CaptureError> {
        // The desktop ends at its bounds, as a real capturer's does:
        // a caller asking outside them gets the same refusal.
        if rect.is_empty() {
            return Err(CaptureError::EmptyArea { area: rect });
        }
        if rect.x < self.bounds.x
            || rect.y < self.bounds.y
            || rect.right() > self.bounds.right()
            || rect.bottom() > self.bounds.bottom()
        {
            return Err(CaptureError::OutsideDesktop { area: rect });
        }
        let frame = {
            let mut frame = self.frame.lock();
            if freshness == Freshness::Fresh {
                *frame += 1;
            }
            *frame
        };
        let (w, h) = (rect.w.max(0) as u32, rect.h.max(0) as u32);
        let rgb: Vec<u8> = self
            .color
            .iter()
            .copied()
            .cycle()
            .take(w as usize * h as usize * 3)
            .collect();
        let image = ImageBuf::new(w, h, rgb).map_err(|e| CaptureError::Backend {
            op: "solid fill",
            source: std::sync::Arc::new(e),
        })?;
        Ok(Capture {
            image,
            rect,
            frame: FrameToken::new(frame),
        })
    }

    fn set_buttons_in_detection(&self, include: bool) {
        self.buttons_in_detection.lock().push(include);
    }
}

/// A capture session that is ready and does nothing it is asked.
#[derive(Debug, Default)]
pub struct IdleSession {
    pub warning: Option<SessionWarning>,
}

impl CaptureSession for IdleSession {
    fn status(&self) -> CaptureStatus {
        CaptureStatus {
            ready: true,
            screen_granted: true,
            input_ready: true,
            ..CaptureStatus::default()
        }
    }

    fn cursor(&self, _source: CursorSource) -> Option<(i32, i32)> {
        None
    }

    fn warning(&self) -> Option<SessionWarning> {
        self.warning
    }

    fn request_screen_picker(&self) {}

    fn revoke_grants(&self) {}

    fn nudge_after_ui_hide(&self) {}

    fn hold(&self) -> HeldSpan {
        HeldSpan::none()
    }

    fn frames_delivered(&self) -> u64 {
        0
    }
}

/// Monitors at fixed rectangles, slot 1 first.
#[derive(Debug)]
pub struct FixedMonitors(Vec<Monitor>);

impl FixedMonitors {
    pub fn new(rects: Vec<DesktopRect>) -> Self {
        Self(
            rects
                .into_iter()
                .zip(1u32..)
                .filter_map(|(rect, n)| {
                    Some(Monitor {
                        slot: MonitorSlot::new(NonZeroU32::new(n)?),
                        rect,
                    })
                })
                .collect(),
        )
    }
}

impl MonitorLayout for FixedMonitors {
    fn monitors(&self) -> Vec<Monitor> {
        self.0.clone()
    }

    fn primary_scale(&self) -> Option<f64> {
        self.0.first().map(|_| 1.0)
    }
}

/// One input a [`RecordingInput`] was sent.
#[derive(Debug, Clone, PartialEq)]
pub enum Sent {
    Move { x: i32, y: i32, motion: Motion },
    Button(MouseButton, Stroke),
    Scroll(ScrollDirection),
    Key(Key, Stroke),
    Char(char),
    Clipboard(String),
    ClearForRun,
    SettleForRun,
    ReleaseAll,
}

/// Records every input in order, and follows the pointer.
#[derive(Debug, Default)]
pub struct RecordingInput {
    sent: Mutex<Vec<Sent>>,
    cursor: Mutex<Option<(i32, i32)>>,
}

impl RecordingInput {
    pub fn new() -> Self {
        Self::default()
    }

    /// What was sent so far, in order.
    pub fn sent(&self) -> Vec<Sent> {
        self.sent.lock().clone()
    }

    fn push(&self, sent: Sent) -> Result<(), InputError> {
        self.sent.lock().push(sent);
        Ok(())
    }
}

impl Input for RecordingInput {
    fn move_to(&self, x: i32, y: i32, motion: Motion) -> Result<(), InputError> {
        *self.cursor.lock() = Some((x, y));
        self.push(Sent::Move { x, y, motion })
    }

    fn cursor(&self) -> Option<(i32, i32)> {
        *self.cursor.lock()
    }

    fn button(&self, button: MouseButton, stroke: Stroke) -> Result<(), InputError> {
        self.push(Sent::Button(button, stroke))
    }

    fn scroll(&self, direction: ScrollDirection) -> Result<(), InputError> {
        self.push(Sent::Scroll(direction))
    }

    fn key(&self, key: Key, stroke: Stroke) -> Result<(), InputError> {
        self.push(Sent::Key(key, stroke))
    }

    fn type_char(&self, ch: char) -> Result<(), InputError> {
        self.push(Sent::Char(ch))
    }

    fn write_clipboard(&self, text: &str) -> Result<(), InputError> {
        self.push(Sent::Clipboard(text.into()))
    }
}

impl HeldInputs for RecordingInput {
    fn clear_for_run(&self) {
        self.sent.lock().push(Sent::ClearForRun);
    }

    fn settle_for_run(&self) {
        self.sent.lock().push(Sent::SettleForRun);
    }

    fn release_all(&self) -> Result<(), InputError> {
        self.push(Sent::ReleaseAll)
    }
}

/// A fixed list of open windows; records what it activated. A
/// failing one answers every list with the same error.
#[derive(Debug, Default)]
pub struct ListedWindows {
    windows: Vec<WindowInfo>,
    error: Option<FocusError>,
    active: Mutex<Option<WindowInfo>>,
    activated: Mutex<Vec<WindowInfo>>,
}

impl ListedWindows {
    pub fn new(windows: Vec<WindowInfo>) -> Self {
        Self {
            windows,
            ..Self::default()
        }
    }

    /// One whose every list fails with `error`.
    pub fn failing(error: FocusError) -> Self {
        Self {
            error: Some(error),
            ..Self::default()
        }
    }

    /// The windows activated so far, in order.
    pub fn activated(&self) -> Vec<WindowInfo> {
        self.activated.lock().clone()
    }
}

impl WindowFocuser for ListedWindows {
    fn list(&self) -> Result<Vec<WindowInfo>, FocusError> {
        match &self.error {
            Some(error) => Err(error.clone()),
            None => Ok(self.windows.clone()),
        }
    }

    fn active(&self) -> Result<Option<WindowInfo>, FocusError> {
        Ok(self.active.lock().clone())
    }

    fn activate(&self, window: &WindowInfo) -> Result<(), FocusError> {
        *self.active.lock() = Some(window.clone());
        self.activated.lock().push(window.clone());
        Ok(())
    }
}

/// Answers given in order; `None` once they run out.
#[derive(Debug)]
struct Script<T> {
    queue: Mutex<VecDeque<T>>,
}

impl<T> Script<T> {
    fn new(answers: Vec<T>) -> Self {
        Self {
            queue: Mutex::new(answers.into()),
        }
    }

    fn next(&self) -> Option<T> {
        self.queue.lock().pop_front()
    }
}

/// What each search is answered by its own input.
type SearchAnswer = dyn Fn(&SearchInput<'_>) -> SearchOutput + Send + Sync;

/// Template searches answered in order; after the script, nothing is found.
/// Searches made at the same time have no order: [`ScriptedSearch::by`].
pub struct ScriptedSearch {
    by: Option<Box<SearchAnswer>>,
    script: Script<Result<SearchOutput, SearchError>>,
    asked: Mutex<Vec<PathBuf>>,
    masks: Mutex<Vec<Option<sqyre_domain::Mask>>>,
    forgotten: Mutex<usize>,
}

impl ScriptedSearch {
    pub fn new(answers: Vec<Result<SearchOutput, SearchError>>) -> Self {
        Self {
            by: None,
            script: Script::new(answers),
            asked: Mutex::default(),
            masks: Mutex::default(),
            forgotten: Mutex::default(),
        }
    }

    /// Every search answered by what it looks for and where.
    pub fn by(answer: impl Fn(&SearchInput<'_>) -> SearchOutput + Send + Sync + 'static) -> Self {
        Self {
            by: Some(Box::new(answer)),
            ..Self::new(Vec::new())
        }
    }

    /// How often the kept templates were forgotten.
    pub fn forgotten(&self) -> usize {
        *self.forgotten.lock()
    }

    /// The templates searched for so far, in order.
    pub fn asked(&self) -> Vec<PathBuf> {
        self.asked.lock().clone()
    }

    /// The mask of each search so far, in order.
    pub fn masks(&self) -> Vec<Option<sqyre_domain::Mask>> {
        self.masks.lock().clone()
    }

    /// An output with no hit.
    pub fn nothing() -> SearchOutput {
        SearchOutput {
            hits: Vec::new(),
            best: None,
            template_size: (0, 0),
            map: sqyre_domain::MatchMap {
                width: 0,
                height: 0,
                scores: Vec::new(),
            },
        }
    }
}

impl TemplateSearch for ScriptedSearch {
    fn search(&self, input: &SearchInput<'_>) -> Result<SearchOutput, SearchError> {
        self.asked.lock().push(input.template.to_path_buf());
        self.masks.lock().push(input.mask.cloned());
        if let Some(by) = &self.by {
            return Ok(by(input));
        }
        self.script.next().unwrap_or_else(|| Ok(Self::nothing()))
    }

    fn prepare(&self, _region: &ImageBuf, _blur: u32, _scale: sqyre_domain::Percent<u32>) {}

    fn forget(&self) {
        *self.forgotten.lock() += 1;
    }
}

/// Pixel searches answered in order; after the script, nothing is found.
#[derive(Debug)]
pub struct ScriptedPixels(Script<Vec<(i32, i32)>>);

impl ScriptedPixels {
    pub fn new(answers: Vec<Vec<(i32, i32)>>) -> Self {
        Self(Script::new(answers))
    }
}

impl PixelSearch for ScriptedPixels {
    fn find(&self, _input: &PixelInput<'_>) -> Vec<(i32, i32)> {
        self.0.next().unwrap_or_default()
    }
}

/// Recognitions answered in order; after the script, no text.
#[derive(Debug)]
pub struct ScriptedOcr(Script<Result<OcrOutput, OcrError>>);

impl ScriptedOcr {
    pub fn new(answers: Vec<Result<OcrOutput, OcrError>>) -> Self {
        Self(Script::new(answers))
    }
}

impl Ocr for ScriptedOcr {
    fn installed(&self) -> bool {
        true
    }

    fn recognize(&self, _input: &OcrInput<'_>) -> Result<OcrOutput, OcrError> {
        self.0.next().unwrap_or_else(|| {
            Ok(OcrOutput {
                words: Vec::new(),
                steps: Vec::new(),
            })
        })
    }

    /// The words that hold the target, ignoring case unless asked: a
    /// stand-in for the real matcher's modes.
    fn find(&self, words: &[OcrWord], target: &OcrTarget<'_>) -> Result<OcrFinds, OcrError> {
        let fold = |s: &str| {
            if target.case_sensitive {
                s.to_string()
            } else {
                s.to_lowercase()
            }
        };
        let want = fold(target.text);
        let rects = words
            .iter()
            .filter(|w| fold(&w.text).contains(&want))
            .map(|w| w.rect)
            .collect();
        let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        Ok(OcrFinds {
            rects,
            in_text: fold(&text.join(" ")).contains(&want),
        })
    }
}

/// Chord waits answered in order; after the script, the wait is stopped.
#[derive(Debug)]
pub struct ScriptedWaiter(Script<Result<WaitOutcome<usize>, WaitError>>);

impl ScriptedWaiter {
    pub fn new(answers: Vec<Result<WaitOutcome<usize>, WaitError>>) -> Self {
        Self(Script::new(answers))
    }
}

impl ContinueWaiter for ScriptedWaiter {
    fn wait_for_chord(
        &self,
        chords: &[ChordWait],
        stop: &StopSignal,
    ) -> Result<WaitOutcome<usize>, WaitError> {
        if chords.is_empty() {
            return Err(WaitError::NoChords);
        }
        if stop.is_stopped() {
            return Ok(WaitOutcome::Stopped);
        }
        self.0.next().unwrap_or(Ok(WaitOutcome::Stopped))
    }
}

/// Prompts answered in order; after the script, the prompt is stopped.
#[derive(Debug)]
pub struct ScriptedPrompt(Script<Result<PromptOutcome, PromptError>>);

impl ScriptedPrompt {
    pub fn new(answers: Vec<Result<PromptOutcome, PromptError>>) -> Self {
        Self(Script::new(answers))
    }
}

impl RunPrompt for ScriptedPrompt {
    fn ask(
        &self,
        _message: &str,
        _questions: &[PromptQuestion],
        stop: &StopSignal,
    ) -> Result<PromptOutcome, PromptError> {
        if stop.is_stopped() {
            return Ok(PromptOutcome::Stopped);
        }
        self.0.next().unwrap_or(Ok(PromptOutcome::Stopped))
    }
}

/// Picks answered in order, files and folders from one script; after
/// the script, the user cancels. Every request is recorded.
#[derive(Debug)]
pub struct ScriptedPicker {
    script: Script<Result<PickOutcome, FilePickError>>,
    asked: Mutex<Vec<FilePickRequest>>,
}

impl ScriptedPicker {
    pub fn new(answers: Vec<Result<PickOutcome, FilePickError>>) -> Self {
        Self {
            script: Script::new(answers),
            asked: Mutex::default(),
        }
    }

    /// The requests asked so far, in order.
    pub fn asked(&self) -> Vec<FilePickRequest> {
        self.asked.lock().clone()
    }

    fn answer(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        self.asked.lock().push(request.clone());
        self.script.next().unwrap_or(Ok(PickOutcome::Cancelled))
    }
}

impl FilePicker for ScriptedPicker {
    fn pick_file(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        self.answer(request)
    }

    fn pick_folder(&self, request: &FilePickRequest) -> Result<PickOutcome, FilePickError> {
        self.answer(request)
    }
}

/// Optional parts that are there or not; nothing is downloaded. It also
/// reads, as OCR does: no text, and only while text recognition is there.
#[derive(Debug, Default)]
pub struct FakeParts {
    installed: Mutex<Vec<crate::OptionalPart>>,
    /// The font of the colour emojis, while they are there.
    font: Option<Vec<u8>>,
    /// No part can be downloaded.
    offline: std::sync::atomic::AtomicBool,
}

impl FakeParts {
    /// None installed; `font` is the colour emojis'.
    pub fn with_font(font: Vec<u8>) -> Self {
        Self {
            font: Some(font),
            ..Self::default()
        }
    }

    pub fn set_offline(&self, offline: bool) {
        let order = std::sync::atomic::Ordering::SeqCst;
        self.offline.store(offline, order);
    }
}

impl crate::OptionalParts for FakeParts {
    fn is_installed(&self, part: crate::OptionalPart) -> bool {
        self.installed.lock().contains(&part)
    }

    fn install(&self, part: crate::OptionalPart) -> Result<(), crate::BackendCause> {
        if self.offline.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(std::sync::Arc::new(std::io::Error::other("no network")));
        }
        self.installed.lock().push(part);
        Ok(())
    }

    fn add_file(&self, _file: &std::path::Path) -> Result<(), crate::BackendCause> {
        self.installed
            .lock()
            .push(crate::OptionalPart::ColourEmojis);
        Ok(())
    }

    fn remove(&self, part: crate::OptionalPart) -> Result<(), crate::BackendCause> {
        self.installed.lock().retain(|there| *there != part);
        Ok(())
    }

    fn emoji_font(&self) -> Option<Vec<u8>> {
        let there = crate::OptionalParts::is_installed(self, crate::OptionalPart::ColourEmojis);
        self.font.clone().filter(|_| there)
    }
}

impl Ocr for FakeParts {
    fn installed(&self) -> bool {
        crate::OptionalParts::is_installed(self, crate::OptionalPart::TextRecognition)
    }

    fn recognize(&self, _input: &OcrInput<'_>) -> Result<OcrOutput, OcrError> {
        Ok(OcrOutput {
            words: Vec::new(),
            steps: Vec::new(),
        })
    }

    fn find(&self, _words: &[OcrWord], _target: &OcrTarget<'_>) -> Result<OcrFinds, OcrError> {
        Ok(OcrFinds::default())
    }
}

/// Reveals recorded in order; scripted answers run out to success.
#[derive(Debug, Default)]
pub struct RecordingRevealer {
    revealed: Mutex<Vec<PathBuf>>,
    answers: Mutex<std::collections::VecDeque<Result<(), RevealError>>>,
}

impl RecordingRevealer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Reveals answered in order, then success.
    pub fn scripted(answers: Vec<Result<(), RevealError>>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            ..Self::default()
        }
    }

    /// The paths revealed (attempted) so far, in order.
    pub fn revealed(&self) -> Vec<PathBuf> {
        self.revealed.lock().clone()
    }
}

impl PathRevealer for RecordingRevealer {
    fn reveal(&self, path: &std::path::Path) -> Result<(), RevealError> {
        self.revealed.lock().push(path.to_path_buf());
        self.answers.lock().pop_front().unwrap_or(Ok(()))
    }
}

/// What starting at login was set to, in order.
#[derive(Debug, Default)]
pub struct RecordingLoginItem {
    set_to: Mutex<Vec<bool>>,
    failing: std::sync::atomic::AtomicBool,
}

impl RecordingLoginItem {
    pub fn set_to(&self) -> Vec<bool> {
        self.set_to.lock().clone()
    }

    /// Every later change fails.
    pub fn fail(&self) {
        self.failing
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }
}

impl crate::LoginItem for RecordingLoginItem {
    fn set(&self, on: bool) -> std::io::Result<()> {
        self.set_to.lock().push(on);
        if self.failing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        Ok(())
    }
}

/// The cues played, with their volume and file, in order.
#[derive(Debug, Default)]
pub struct RecordingCues {
    played: Mutex<Vec<(crate::Cue, f32, String)>>,
}

impl RecordingCues {
    pub fn played(&self) -> Vec<(crate::Cue, f32, String)> {
        self.played.lock().clone()
    }
}

impl crate::CuePlayer for RecordingCues {
    fn play(&self, cue: crate::Cue, volume: f32, file: &str) {
        self.played.lock().push((cue, volume, file.to_string()));
    }
}

/// A tray the test drives: commands are queued with [`Self::queue`]
/// as menu picks, polls drain them in order, and every hidden sync
/// is recorded.
#[derive(Debug)]
pub struct FakeTray {
    can_hide_window: bool,
    queued: Mutex<std::collections::VecDeque<TrayCommand>>,
    syncs: Mutex<Vec<bool>>,
    icons: Mutex<Vec<(u32, u32, Vec<u8>)>>,
}

impl FakeTray {
    pub fn new(can_hide_window: bool) -> Self {
        Self {
            can_hide_window,
            queued: Mutex::default(),
            syncs: Mutex::default(),
            icons: Mutex::default(),
        }
    }

    /// Queue one pick, as a menu click would.
    pub fn queue(&self, command: TrayCommand) {
        self.queued.lock().push_back(command);
    }

    /// The hidden states synced so far, in order.
    pub fn hidden_syncs(&self) -> Vec<bool> {
        self.syncs.lock().clone()
    }

    /// The icons set so far, in order: width, height and RGBA.
    pub fn icons(&self) -> Vec<(u32, u32, Vec<u8>)> {
        self.icons.lock().clone()
    }
}

impl Tray for FakeTray {
    fn can_hide_window(&self) -> bool {
        self.can_hide_window
    }

    fn poll(&self) -> Vec<TrayCommand> {
        self.queued.lock().drain(..).collect()
    }

    fn set_hidden(&self, hidden: bool) {
        self.syncs.lock().push(hidden);
    }

    fn set_icon(&self, rgba: Vec<u8>, width: u32, height: u32) {
        self.icons.lock().push((width, height, rgba));
    }
}

/// Macros by name, each already checked or refused.
#[derive(Debug, Clone, Default)]
pub struct MapLookup(BTreeMap<NameKey, Result<NamedMacro, LookupError>>);

impl MapLookup {
    pub fn new() -> Self {
        Self::default()
    }

    /// `name` answers `macro_`, under its spelling.
    pub fn with(mut self, name: &str, macro_: Result<RunnableMacro, LookupError>) -> Self {
        let named = macro_.map(|macro_| NamedMacro {
            name: EntityName::new(name),
            macro_,
        });
        self.0.insert(NameKey::of(name), named);
        self
    }
}

impl MacroLookup for MapLookup {
    fn get(&self, name: &NameKey) -> Result<NamedMacro, LookupError> {
        self.0
            .get(name)
            .cloned()
            .unwrap_or(Err(LookupError::Missing))
    }
}

/// Programs held in memory, with image files named by hand.
#[derive(Debug, Clone, Default)]
pub struct MapCatalog {
    pub programs: Entities<kind::Program, Program>,
    pub variant_files: BTreeMap<(NameKey, NameKey), Vec<PathBuf>>,
}

impl RunCatalog for MapCatalog {
    fn programs(&self) -> &Entities<kind::Program, Program> {
        &self.programs
    }

    fn variant_files(&self, program: &NameKey, item: &NameKey) -> Vec<PathBuf> {
        self.variant_files
            .get(&(program.clone(), item.clone()))
            .cloned()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests;
