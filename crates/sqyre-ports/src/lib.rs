//! The services a run uses: one OS-neutral surface of traits, values and
//! errors (`structure/README.md`).
//!
//! Services arrive as values. There are no registries: nothing here installs
//! into a global another crate reads (I9). Platform crates implement these
//! traits. Nothing here is one OS's own.

#![forbid(unsafe_code)]

mod backend;
mod capture;
mod click_fx;
mod cue;
mod detection;
pub mod diag;
mod env;
mod ffi;
mod files;
mod geometry;
mod highlight;
mod image;
pub mod image_limits;
mod input;
mod lookup;
mod ocr;
pub mod outline_geometry;
mod parts;
mod run_log;
mod runtime_vars;
mod search;
mod stop;
mod tray;
mod updates;
mod wait;
mod window;
mod window_binding;

#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use backend::BackendCause;
pub use capture::{
    capture_area, clamp_area, CaptureError, CaptureSession, CaptureStatus, CursorSource,
    MonitorLayout, NotReady, ScreenCapturer, SessionWarning,
};
pub use click_fx::{ClickFx, SharedClickFx};
pub use cue::{Cue, CuePlayer};
pub use detection::{HeldSpan, OverlayDetection, SpanCounter};
pub use ffi::catch_ffi;
pub use files::{
    remove_if_there, FileFilter, FilePickError, FilePickRequest, FilePicker, LoginItem,
    PathRevealer, PickOutcome, RevealError,
};
pub use geometry::{DesktopRect, Monitor};
pub use highlight::{Highlight, HighlightSnapshot, Highlighter, SharedHighlighter};
pub use image::{Capture, FrameToken, Freshness, ImageBuf, ImageSizeError, PixelsId};
pub use input::{HeldInputs, Input, InputError, Motion, Stroke};
pub use lookup::{LookupError, MacroLookup, NamedMacro, RunCatalog};
pub use ocr::{
    Ocr, OcrError, OcrFinds, OcrInput, OcrOutput, OcrPrepare, OcrStep, OcrTarget, OcrWord,
};
pub use parts::{OptionalPart, OptionalParts};
pub use run_log::{
    ActionId, ActionLogger, FindContext, ImageAnnotation, ItemCard, LogEntry, LogFind, LogImage,
    SharedActionLog,
};
pub use runtime_vars::{LiveVariable, RuntimeVars, SharedRuntimeVars};
pub use search::{
    Hit, PixelInput, PixelSearch, SearchError, SearchInput, SearchOutput, TemplateSearch,
};
pub use stop::StopSignal;
pub use tray::{Tray, TrayCommand, TrayError, TRAY_MENU};
pub use updates::{Release, Updates};
pub use wait::{
    ChordWait, ContinueWaiter, PromptError, PromptOutcome, RunPrompt, WaitError, WaitOutcome,
};
pub use window::{FocusError, RgbaIcon, WindowFocuser, WindowInfo};
pub use window_binding::{focus, WindowBinding};
