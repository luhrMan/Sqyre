//! Headless test harness over `egui_kittest` (decision 7): run frames
//! against a fixture [`App`](crate::App), query by label and role —
//! the queries are AccessKit queries, so tests read what a screen
//! reader reads. Behind `test-support`; consumers enable it only as
//! a dev-dependency.

use std::path::Path as FsPath;

use egui_kittest::kittest::Queryable;
use sqyre_next_theme::Theme;

use crate::shell::run_frame;
use crate::view::App;

struct Fixture<A: App> {
    app: A,
    theme: Theme,
    installed: bool,
}

/// Drives one fixture app headlessly: frames, clicks, label queries
/// and screenshots, with the real shell frame loop.
pub struct Harness<A: App> {
    inner: egui_kittest::Harness<'static, Fixture<A>>,
}

impl<A: App> Harness<A> {
    pub fn new(app: A) -> Self {
        Self::with_size(app, [960.0, 640.0])
    }

    pub fn with_size(app: A, size: [f32; 2]) -> Self {
        let inner = egui_kittest::Harness::builder()
            .with_size(size)
            .build_ui_state(
                |ui, fixture| {
                    run_frame(ui, &mut fixture.app, &fixture.theme, &mut fixture.installed);
                },
                Fixture {
                    app,
                    theme: Theme::brand(),
                    installed: false,
                },
            );
        Self { inner }
    }

    /// Run until the app settles (requests no more repaints).
    pub fn run(&mut self) {
        self.inner.run();
    }

    pub fn state(&self) -> &A {
        &self.inner.state().app
    }

    pub fn state_mut(&mut self) -> &mut A {
        &mut self.inner.state_mut().app
    }

    /// Whether exactly one node is labelled `label`.
    pub fn has_label(&self, label: &str) -> bool {
        self.inner.query_by_label(label).is_some()
    }

    /// Click the node labelled `label`; panics when absent.
    pub fn click_label(&self, label: &str) {
        self.inner.get_by_label(label).click();
    }

    /// Right-click the node labelled `label`; panics when absent.
    pub fn secondary_click_label(&self, label: &str) {
        self.inner.get_by_label(label).click_secondary();
    }

    /// Type `text` into the node labelled `label`.
    pub fn type_into_label(&self, label: &str, text: &str) {
        self.inner.get_by_label(label).type_text(text);
    }

    /// The value of the node labelled `label`, if it has one.
    pub fn value_of_label(&self, label: &str) -> Option<String> {
        self.inner
            .query_by_label(label)
            .and_then(|node| node.value())
    }

    /// Render the last frame to a PNG at `path` (audit scenes).
    pub fn screenshot(&mut self, path: &FsPath) -> Result<(), String> {
        let image = self.inner.render()?;
        image
            .save(path)
            .map_err(|error| format!("could not save {}: {error}", path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intent::{Command, Intent};
    use crate::jobs::Jobs;
    use crate::path::Path;
    use crate::problem::Problems;
    use crate::services::Services;
    use crate::view::{Frame, RefOptions, ShowCx, View};

    struct ButtonRoot;

    impl View for ButtonRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            if cx.button("Press me") {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
        }
    }

    struct CounterApp {
        clicks: u32,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl CounterApp {
        fn new() -> Self {
            Self {
                clicks: 0,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for CounterApp {
        type Root = ButtonRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root> {
            Frame {
                root: ButtonRoot,
                jobs: self.jobs.clone(),
                cx: &self.cx,
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            for intent in intents {
                if matches!(intent, Intent::Run(_, Command::RunMacro)) {
                    self.clicks += 1;
                }
            }
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn harness_renders_and_intent_round_trips() {
        let mut harness = Harness::new(CounterApp::new());
        assert!(harness.has_label("Press me"));
        harness.click_label("Press me");
        harness.run();
        assert_eq!(harness.state().clicks, 1);
    }
}
