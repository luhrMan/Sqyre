//! Android stand-in for the desktop point / search-area grab.
//!
//! Sqyre fills the phone and never sees touches meant for other apps, so recording
//! shows a still of another app to place the point or area on. The still is the
//! projection backdrop (last frame seen while Sqyre was hidden). When none is saved,
//! the user picks an app to screenshot. Retake sends Sqyre to the back and captures
//! whatever comes to the front.

use crate::android::app_shot::{shot_follow_up, AppList, ShotApp, ShotFollowUp};
use eframe::egui::{self, ColorImage, TextureHandle, TextureOptions};
use sqyre_android::{bridge, frames, AndroidError, Frame, Projection};
use sqyre_hotkeys::ScreenClickBridge;
use sqyre_ui::screen_pick::{self as ui, PickChoice, PickMode, Selection};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

/// Time to answer the screen-recording prompt.
const CONSENT_WAIT: Duration = Duration::from_secs(60);
/// Time for the previous app to cover Sqyre.
const SWITCH_WAIT: Duration = Duration::from_secs(5);
/// Lets the switch animation finish before the still is taken.
const APP_SETTLE: Duration = Duration::from_millis(800);
const FRAME_WAIT: Duration = Duration::from_secs(3);
const POLL: Duration = Duration::from_millis(50);

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// No saved screen: the user picks which app to screenshot.
    Choose,
    Capturing {
        rx: Receiver<Result<Frame, CaptureFail>>,
        /// [`ui::taking_picture_of`] subject: an app name, or "the previous app".
        of: String,
        /// Started from the app dropdown, so a miss returns there.
        from_choice: bool,
    },
    Picking {
        texture: TextureHandle,
        /// Frame size in display pixels.
        size: egui::Vec2,
        selection: Selection,
    },
    Failed(String),
}

/// Why a still could not be taken.
pub(crate) enum CaptureFail {
    /// `showPrevious` found nothing in front of Sqyre.
    NoPreviousApp,
    Message(String),
}

impl std::fmt::Display for CaptureFail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoPreviousApp => f.write_str("The previous app did not come to the front."),
            Self::Message(message) => f.write_str(message),
        }
    }
}

pub(crate) type ShotRx = Receiver<Result<Frame, CaptureFail>>;

enum CaptureJob {
    Previous,
    App { package: String, label: String },
}

#[derive(Default)]
pub struct ScreenPick {
    state: State,
    apps: AppList,
    /// Launch failure shown above the app dropdown.
    notice: String,
}

impl ScreenPick {
    /// Call every frame. Runs only while a point or search-area recording is armed.
    pub fn sync(&mut self, ctx: &egui::Context, screen_click: &ScreenClickBridge) {
        let mode = if screen_click.peek_point_draft().is_some() {
            PickMode::Point
        } else if screen_click.peek_search_area_draft().is_some() {
            PickMode::Area
        } else {
            self.state = State::Idle;
            self.apps = AppList::default();
            self.notice.clear();
            return;
        };
        if matches!(self.state, State::Idle) {
            self.state = match frames().backdrop() {
                Some((_, frame)) => picking(ctx, &frame, mode),
                None => {
                    self.notice.clear();
                    State::Choose
                }
            };
        }
        let mut shot: Option<ShotApp> = None;
        let choice = if matches!(self.state, State::Choose) {
            self.apps.ensure_loading(ctx);
            self.apps.poll(ctx);
            let apps = &mut self.apps;
            ui::paint_choose(ctx, &self.notice, |ui| {
                shot = apps.show(ui, "screen_pick_app", Some(ui.available_width()));
                shot.is_some()
            })
        } else {
            self.paint_active(ctx, mode)
        };
        match choice {
            PickChoice::None => {}
            PickChoice::Save => {
                if let State::Picking { selection, .. } = &self.state {
                    save(screen_click, selection);
                }
                self.state = State::Idle;
            }
            PickChoice::Cancel => {
                screen_click.on_escape();
                self.state = State::Idle;
            }
            PickChoice::Retake => {
                self.notice.clear();
                self.state = spawn_state(ctx, CaptureJob::Previous, false);
            }
            PickChoice::Shot => {
                if let Some(ShotApp { package, label }) = shot {
                    self.notice.clear();
                    self.state = spawn_state(ctx, CaptureJob::App { package, label }, true);
                }
            }
        }
    }

    fn paint_active(&mut self, ctx: &egui::Context, mode: PickMode) -> PickChoice {
        match &mut self.state {
            State::Idle | State::Choose => PickChoice::None,
            State::Capturing {
                rx,
                of,
                from_choice,
            } => {
                let of = of.clone();
                let from_choice = *from_choice;
                match rx.try_recv() {
                    Ok(Ok(frame)) => {
                        self.state = picking(ctx, &frame, mode);
                        PickChoice::None
                    }
                    Ok(Err(fail)) => {
                        let (state, notice) = state_after_fail(fail, from_choice);
                        self.notice = notice;
                        self.state = state;
                        PickChoice::None
                    }
                    Err(TryRecvError::Disconnected) => {
                        let (state, notice) = state_after_fail(
                            CaptureFail::Message("Taking the picture failed.".into()),
                            from_choice,
                        );
                        self.notice = notice;
                        self.state = state;
                        PickChoice::None
                    }
                    Err(TryRecvError::Empty) => {
                        ctx.request_repaint_after(POLL);
                        ui::paint_capturing(ctx, &of)
                    }
                }
            }
            State::Picking {
                texture,
                size,
                selection,
            } => ui::paint_pick(ctx, texture, *size, selection),
            State::Failed(message) => ui::paint_failed(ctx, message),
        }
    }
}

fn state_after_fail(fail: CaptureFail, from_choice: bool) -> (State, String) {
    let (no_previous, message) = match fail {
        CaptureFail::NoPreviousApp => (true, String::new()),
        CaptureFail::Message(message) => (false, message),
    };
    match shot_follow_up(no_previous, from_choice, message) {
        ShotFollowUp::Choose => (State::Choose, String::new()),
        ShotFollowUp::ChooseWithNotice(message) => (State::Choose, message),
        ShotFollowUp::ShowError(message) => (State::Failed(message), String::new()),
    }
}

fn save(screen_click: &ScreenClickBridge, selection: &Selection) {
    match selection {
        Selection::Point(p) => {
            let (x, y) = ui::round(*p);
            screen_click.on_left_click_at(x, y);
        }
        Selection::Area(Some((a, b))) => {
            let (ax, ay) = ui::round(*a);
            let (bx, by) = ui::round(*b);
            // First click sets the corner the area is anchored to, the second completes it.
            screen_click.on_left_click_at(ax, ay);
            screen_click.on_left_click_at(bx, by);
        }
        Selection::Area(None) => {}
    }
}

fn picking(ctx: &egui::Context, frame: &Frame, mode: PickMode) -> State {
    let size = [frame.width() as usize, frame.height() as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, frame.rgba());
    let texture = ctx.load_texture(ui::LAYER, image, TextureOptions::LINEAR);
    let size = egui::vec2(frame.width() as f32, frame.height() as f32);
    State::Picking {
        texture,
        size,
        selection: Selection::new(mode, size),
    }
}

/// Screenshot `package` on a worker thread. The backdrop updates while Sqyre is covered.
pub(crate) fn spawn_app_shot(ctx: &egui::Context, package: String, label: String) -> ShotRx {
    let (_, rx) = spawn_capture(ctx, CaptureJob::App { package, label });
    rx
}

fn spawn_state(ctx: &egui::Context, job: CaptureJob, from_choice: bool) -> State {
    let (of, rx) = spawn_capture(ctx, job);
    State::Capturing {
        rx,
        of,
        from_choice,
    }
}

fn spawn_capture(ctx: &egui::Context, job: CaptureJob) -> (String, ShotRx) {
    let of = match &job {
        CaptureJob::Previous => "the previous app".to_string(),
        CaptureJob::App { package, label } => {
            if label.is_empty() {
                package.clone()
            } else {
                label.clone()
            }
        }
    };
    let (tx, rx) = mpsc::channel();
    let ctx = ctx.clone();
    thread::spawn(move || {
        let result = match job {
            CaptureJob::Previous => capture_previous_app(),
            CaptureJob::App { package, label } => capture_chosen_app(&package, &label),
        };
        // A failed send means the recording was cancelled meanwhile.
        let _ = tx.send(result);
        ctx.request_repaint();
    });
    (of, rx)
}

/// Worker thread: send Sqyre to the back, take the app now in front, then return.
fn capture_previous_app() -> Result<Frame, CaptureFail> {
    ensure_projection().map_err(|e| CaptureFail::Message(e.to_string()))?;
    bridge::show_previous()
        .map_err(|e| CaptureFail::Message(format!("Could not switch to the previous app: {e}.")))?;
    if !wait_until(SWITCH_WAIT, || !frames().shell_visible()) {
        return Err(CaptureFail::NoPreviousApp);
    }
    finish_still()
}

/// Worker thread: open `package`, take its screen, then return to Sqyre.
fn capture_chosen_app(package: &str, label: &str) -> Result<Frame, CaptureFail> {
    ensure_projection().map_err(|e| CaptureFail::Message(e.to_string()))?;
    let shown = if label.is_empty() { package } else { label };
    bridge::launch(package, label)
        .map_err(|e| CaptureFail::Message(format!("Could not open {shown}: {e}.")))?;
    if !wait_until(SWITCH_WAIT, || !frames().shell_visible()) {
        return Err(CaptureFail::Message(format!(
            "{shown} did not come to the front."
        )));
    }
    finish_still()
}

fn finish_still() -> Result<Frame, CaptureFail> {
    thread::sleep(APP_SETTLE);
    let frame = settled_frame().map_err(|e| CaptureFail::Message(e.to_string()))?;
    if let Err(e) = bridge::show_shell() {
        // The still is ready either way; switching back to Sqyre by hand shows it.
        sqyre_ui::host::log::warn(format_args!("could not bring Sqyre back: {e}"));
    }
    Ok(frame)
}

/// Why screen projection / frame capture failed.
#[derive(Debug, thiserror::Error)]
pub enum ScreenPickError {
    /// `Could not ask for screen recording`.
    #[error("Could not ask for screen recording: {0}.")]
    RequestProjection(String),
    /// `Screen recording was not allowed`.
    #[error("Screen recording was not allowed, so there is no screen to pick on. Allow it to record points and search areas.")]
    ProjectionStopped,
    /// `Screen recording was not allowed in time`.
    #[error("Screen recording was not allowed in time.")]
    ProjectionTimeout,
    /// `Could not take the screen`.
    #[error("Could not take the screen: {0}.")]
    NoFrame(String),
}

/// Ask for screen recording when it is not running and wait for the answer.
fn ensure_projection() -> Result<(), ScreenPickError> {
    let store = frames();
    if store.projection() == Projection::Running {
        return Ok(());
    }
    store.rearm();
    bridge::request_projection().map_err(|e| ScreenPickError::RequestProjection(e.to_string()))?;
    let deadline = Instant::now() + CONSENT_WAIT;
    loop {
        match store.projection() {
            Projection::Running => return Ok(()),
            Projection::Stopped => {
                return Err(ScreenPickError::ProjectionStopped);
            }
            Projection::NotStarted if Instant::now() >= deadline => {
                return Err(ScreenPickError::ProjectionTimeout);
            }
            Projection::NotStarted => thread::sleep(POLL),
        }
    }
}

/// Newest frame; a screen that is not changing sends none, so the last one is used.
fn settled_frame() -> Result<Frame, ScreenPickError> {
    let deadline = Instant::now() + FRAME_WAIT;
    loop {
        match frames().fresh(Duration::from_millis(250)) {
            Ok((_, frame)) => return Ok(frame),
            Err(AndroidError::NoFrame) if Instant::now() < deadline => {}
            Err(e) => return Err(ScreenPickError::NoFrame(e.to_string())),
        }
    }
}

fn wait_until(timeout: Duration, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + timeout;
    while !done() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(POLL);
    }
    true
}
