//! [`Services`]: the ports traits the app builds once and hands to the
//! renderer, the executor and (later) the overlay. `Option` only for a
//! capability the platform may lack; every sink is a plain value.

use std::sync::Arc;

use sqyre_next_ports::{
    ActionLogger, ClickFx, ContinueWaiter, FilePicker, HeldInputs, Highlighter, Input, Ocr,
    OverlayDetection, PathRevealer, PixelSearch, RunPrompt, RuntimeVars, ScreenCapturer,
    TemplateSearch, WindowFocuser,
};

/// A capability a platform may not have, asked about through `ViewCx`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capability {
    Capture,
    Ocr,
    WindowFocus,
    FilePicker,
    FolderReveal,
}

/// Runs nothing and hides nothing: the overlay detection stand-in for
/// builds without an overlay (the span still nests correctly).
#[cfg(any(test, feature = "test-support"))]
struct NoDetection;

#[cfg(any(test, feature = "test-support"))]
impl OverlayDetection for NoDetection {
    fn enter(&self) -> sqyre_next_ports::DetectionSpan {
        sqyre_next_ports::DetectionSpan::none()
    }

    fn set_buttons_in_detection(&self, _in_detection: bool) {}
}

/// Every service a run or a view may need, as values. Built once by
/// the app; never installed into a global (I9).
pub struct Services {
    /// Screen capture, when the platform offers it.
    pub capturer: Option<Arc<dyn ScreenCapturer>>,
    /// OCR, when the platform offers it.
    pub ocr: Option<Arc<dyn Ocr>>,
    /// Window listing/activation, when the platform offers it.
    pub focuser: Option<Arc<dyn WindowFocuser>>,
    /// Native file and folder pickers, when the platform offers them.
    /// A pick blocks, so the app runs it on a job.
    pub picker: Option<Arc<dyn FilePicker>>,
    /// Opening a program's folder, when the platform offers it.
    pub revealer: Option<Arc<dyn PathRevealer>>,
    pub input: Arc<dyn Input>,
    pub held: Arc<dyn HeldInputs>,
    pub templates: Arc<dyn TemplateSearch>,
    pub pixels: Arc<dyn PixelSearch>,
    pub waiter: Arc<dyn ContinueWaiter>,
    pub prompt: Arc<dyn RunPrompt>,
    pub detection: Arc<dyn OverlayDetection>,
    pub log: Arc<dyn ActionLogger>,
    pub highlights: Arc<dyn Highlighter>,
    pub click_fx: Arc<dyn ClickFx>,
    pub live_vars: Arc<dyn RuntimeVars>,
}

impl Services {
    /// Whether the capability is present.
    pub fn has(&self, capability: Capability) -> bool {
        match capability {
            Capability::Capture => self.capturer.is_some(),
            Capability::Ocr => self.ocr.is_some(),
            Capability::WindowFocus => self.focuser.is_some(),
            Capability::FilePicker => self.picker.is_some(),
            Capability::FolderReveal => self.revealer.is_some(),
        }
    }

    /// Why a capability is unavailable, for a read-only-with-reason
    /// field. `None` when it is present.
    pub fn unavailable_reason(&self, capability: Capability) -> Option<&'static str> {
        if self.has(capability) {
            return None;
        }
        Some(match capability {
            Capability::Capture => "screen capture is not available here",
            Capability::Ocr => "OCR is not available here",
            Capability::WindowFocus => "window focus is not available here",
            Capability::FilePicker => "file picking is not available here",
            Capability::FolderReveal => "opening folders is not available here",
        })
    }

    /// Test services: no platform capabilities, recording/scripted
    /// stand-ins for the rest. Exists only in tests and behind
    /// `test-support`, never in a shipping build.
    #[cfg(any(test, feature = "test-support"))]
    pub fn unavailable() -> Self {
        use sqyre_next_ports::test_support::{
            RecordingInput, ScriptedPixels, ScriptedPrompt, ScriptedSearch, ScriptedWaiter,
        };
        use sqyre_next_ports::{
            SharedActionLog, SharedClickFx, SharedHighlighter, SharedRuntimeVars,
        };

        let recording = Arc::new(RecordingInput::new());
        Self {
            capturer: None,
            ocr: None,
            focuser: None,
            picker: None,
            revealer: None,
            input: recording.clone(),
            held: recording,
            templates: Arc::new(ScriptedSearch::new(vec![Ok(ScriptedSearch::nothing())])),
            pixels: Arc::new(ScriptedPixels::new(vec![Vec::new()])),
            waiter: Arc::new(ScriptedWaiter::new(Vec::new())),
            prompt: Arc::new(ScriptedPrompt::new(Vec::new())),
            detection: Arc::new(NoDetection),
            log: Arc::new(SharedActionLog::new()),
            highlights: Arc::new(SharedHighlighter::new()),
            click_fx: Arc::new(SharedClickFx::new()),
            live_vars: Arc::new(SharedRuntimeVars::new()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unavailable_has_no_capabilities() {
        let services = Services::unavailable();
        assert!(!services.has(Capability::Capture));
        assert!(services.unavailable_reason(Capability::Ocr).is_some());
    }
}
