//! The run kit: everything a run reads, given as values (`structure/README.md`).

use crate::{run, Clock, RunError};
use sqyre_domain::{kind, EntityName, RunOptions};
use sqyre_ports::{
    ActionLogger, ClickFx, ContinueWaiter, HeldInputs, Highlighter, Input, LogEntry, MacroLookup,
    MonitorLayout, Ocr, OverlayDetection, PixelSearch, RunCatalog, RunPrompt, RuntimeVars,
    ScreenCapturer, StopSignal, TemplateSearch, WindowFocuser,
};
use std::fmt;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::sync::Arc;

/// The ports a run uses, one value each.
#[derive(Clone)]
pub struct RunServices {
    pub input: Arc<dyn Input>,
    pub held: Arc<dyn HeldInputs>,
    pub capturer: Arc<dyn ScreenCapturer>,
    pub monitors: Arc<dyn MonitorLayout>,
    pub windows: Arc<dyn WindowFocuser>,
    pub templates: Arc<dyn TemplateSearch>,
    pub pixels: Arc<dyn PixelSearch>,
    pub ocr: Arc<dyn Ocr>,
    pub waiter: Arc<dyn ContinueWaiter>,
    pub prompt: Arc<dyn RunPrompt>,
    pub log: Arc<dyn ActionLogger>,
    pub highlights: Arc<dyn Highlighter>,
    pub click_fx: Arc<dyn ClickFx>,
    pub live_vars: Arc<dyn RuntimeVars>,
    pub detection: Arc<dyn OverlayDetection>,
    pub clock: Arc<dyn Clock>,
    /// The run's stop, as the bridges raise it.
    pub stop: StopSignal,
    /// Where Save Variable writes and For Each Row reads files; none for no
    /// files.
    pub variables_dir: Option<PathBuf>,
    /// The pause between a detection's looks when it sets none: the
    /// platform's own (500 ms on Android).
    pub poll_interval: NonZeroU32,
}

/// Where a run was started from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Hotkey,
    Toolbar,
    Overlay,
    /// Another macro's Run Macro action.
    RunMacro,
}

impl fmt::Display for Launch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Hotkey => "its hotkey",
            Self::Toolbar => "the toolbar",
            Self::Overlay => "an overlay button",
            Self::RunMacro => "Run Macro",
        })
    }
}

/// What every run of a session reads: the run options, the services and
/// the library. Every launch site builds one and calls [`RunKit::launch`].
pub struct RunKit {
    pub(crate) options: RunOptions,
    pub(crate) services: RunServices,
    pub(crate) macros: Arc<dyn MacroLookup>,
    pub(crate) catalog: Arc<dyn RunCatalog>,
}

impl RunKit {
    /// The one way to build a kit.
    pub fn new(
        options: RunOptions,
        services: RunServices,
        macros: Arc<dyn MacroLookup>,
        catalog: Arc<dyn RunCatalog>,
    ) -> Self {
        Self {
            options,
            services,
            macros,
            catalog,
        }
    }

    pub fn options(&self) -> &RunOptions {
        &self.options
    }

    /// Run the macro called `name`, as the library checked it. Every origin
    /// gives the same error for a macro that cannot run, Run Macro's own
    /// included.
    pub fn launch(&self, launch: Launch, name: &EntityName<kind::Macro>) -> Result<(), RunError> {
        let named = self
            .macros
            .get(name.key())
            .map_err(|e| RunError::lookup(name.clone(), e))?;
        let s = &self.services;
        s.log.begin_run();
        s.live_vars.begin_run();
        s.log.log(
            named.macro_.root.id,
            LogEntry::Text(format!("Started from {launch}")),
        );
        // A run has the screen to itself, ready for its next look.
        let screen = s.capturer.hold();
        let result = run(&named.name, &named.macro_, self);
        // Nothing searches or captures until the next run: what this one
        // kept for its own speed goes.
        s.templates.forget();
        drop(screen);
        result
    }
}
