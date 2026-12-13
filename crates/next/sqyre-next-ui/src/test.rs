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
    installed: Option<Theme>,
    frames: u32,
    textures: crate::widgets::texture::TextureStore,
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
            .with_max_steps(128)
            .build_ui_state(
                |ui, fixture| {
                    run_frame(
                        ui,
                        &mut fixture.app,
                        &mut fixture.installed,
                        &mut fixture.frames,
                        &mut fixture.textures,
                    );
                },
                Fixture {
                    app,
                    installed: None,
                    frames: 0,
                    textures: crate::widgets::texture::TextureStore::new(),
                },
            );
        Self { inner }
    }

    /// Run until the app settles (requests no more repaints).
    pub fn run(&mut self) {
        self.inner.run();
    }

    /// Run exactly `steps` frames (a spinner never settles, so
    /// `run` would exceed its step budget on one).
    pub fn run_steps(&mut self, steps: usize) {
        self.inner.run_steps(steps);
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

    /// Whether a progress indicator exists (the spinner, today).
    pub fn has_progress_indicator(&self) -> bool {
        self.inner
            .query_by_role(egui::accesskit::Role::ProgressIndicator)
            .is_some()
    }

    /// The last frame's repaint delay: an animated widget keeps it
    /// finite (its pace), a settled frame leaves it at `MAX`.
    pub fn repaint_delay(&self) -> std::time::Duration {
        self.inner.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// Whether any node's label contains `label`.
    pub fn has_label_contains(&self, label: &str) -> bool {
        self.inner.query_by_label_contains(label).is_some()
    }

    /// Click the node labelled `label` via its AccessKit action
    /// (which also reaches widgets scrolled out of view), after
    /// scrolling it into view; panics when absent.
    pub fn click_label(&mut self, label: &str) {
        self.inner.get_by_label(label).scroll_to_me();
        self.inner.run();
        self.inner.get_by_label(label).click_accesskit();
    }

    /// Right-click the node labelled `label`, scrolling it into
    /// view first; panics when absent.
    pub fn secondary_click_label(&mut self, label: &str) {
        self.inner.get_by_label(label).scroll_to_me();
        self.inner.run();
        self.inner.get_by_label(label).click_secondary();
    }

    /// Focus the node labelled `label` and type `text` into it.
    pub fn type_into_label(&mut self, label: &str, text: &str) {
        self.inner.get_by_label(label).focus();
        self.inner.step();
        self.inner.get_by_label(label).type_text(text);
    }

    /// The value of the node labelled `label`, if it has one.
    pub fn value_of_label(&self, label: &str) -> Option<String> {
        self.inner
            .query_by_label(label)
            .and_then(|node| node.value())
    }

    /// `[x0, y0, x1, y1]` of the node labelled `label`, if present.
    pub fn label_rect(&self, label: &str) -> Option<[f32; 4]> {
        self.inner.query_by_label(label).map(|node| {
            let r = node.rect();
            [r.min.x, r.min.y, r.max.x, r.max.y]
        })
    }

    /// Rects of every node labelled `label`.
    pub fn label_rects(&self, label: &str) -> Vec<[f32; 4]> {
        self.inner
            .query_all_by_label(label)
            .map(|node| {
                let r = node.rect();
                [r.min.x, r.min.y, r.max.x, r.max.y]
            })
            .collect()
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
            if cx.button(
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::PLAY),
                "Press me",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.button(
                crate::widgets::icon::ButtonIcon::Painted(
                    crate::widgets::icon::ActionIconSpec::MouseDrag,
                ),
                "Paint me",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::STOP),
                "Stop here",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(
                crate::widgets::icon::ButtonIcon::Painted(
                    crate::widgets::icon::ActionIconSpec::Grid,
                ),
                "Grid icon",
            ) {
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
        type Root<'a> = ButtonRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: ButtonRoot,
                jobs: self.jobs.clone(),
                theme: Theme::brand(),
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

    struct WindowRoot;

    impl View for WindowRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            struct Leaf(&'static str);
            impl View for Leaf {
                fn show(&mut self, cx: &mut ShowCx<'_>) {
                    cx.text(self.0);
                }
            }
            cx.place(
                crate::intent::Place::Window,
                crate::path::Segment::Named("deep"),
                &mut Leaf("Deep content"),
            );
        }
    }

    struct WindowApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl WindowApp {
        fn new() -> Self {
            Self {
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for WindowApp {
        type Root<'a> = WindowRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: WindowRoot,
                jobs: self.jobs.clone(),
                theme: Theme::brand(),
                cx: &self.cx,
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn window_place_shows_a_window_surface() {
        let mut harness = Harness::new(WindowApp::new());
        harness.run();
        assert!(harness.has_label("Deep content"));
    }

    struct PromptRoot<'a> {
        behind: &'a mut String,
        prompt_text: &'a mut String,
        open: bool,
    }

    impl View for PromptRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text_edit("Behind", self.behind);
            if self.open {
                let id = cx.ui().make_persistent_id("recorder-prompt");
                crate::surface::Surface::recorder(id).show(cx.ui(), |ui| {
                    crate::widgets::singleline(ui, "Prompt keys", self.prompt_text);
                });
            }
        }
    }

    struct PromptApp {
        behind: String,
        prompt_text: String,
        open: bool,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl PromptApp {
        fn new() -> Self {
            Self {
                behind: String::new(),
                prompt_text: String::new(),
                open: true,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for PromptApp {
        type Root<'a> = PromptRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: PromptRoot {
                    behind: &mut self.behind,
                    prompt_text: &mut self.prompt_text,
                    open: self.open,
                },
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The recorder Prompt: shown while its state is open, takes the
    /// typing (the field behind it does not), gone when closed.
    #[test]
    fn prompt_surface_shows_takes_typing_and_closes_with_its_state() {
        let mut harness = Harness::new(PromptApp::new());
        harness.run();
        assert!(
            harness.has_label("Prompt keys"),
            "recorder prompt contents render"
        );
        harness.type_into_label("Prompt keys", "abc");
        harness.run();
        assert_eq!(harness.state().prompt_text, "abc");
        assert!(
            harness.state().behind.is_empty(),
            "typing went to the prompt, not the field behind it"
        );
        harness.state_mut().open = false;
        harness.run();
        assert!(
            !harness.has_label("Prompt keys"),
            "closing the state closes the prompt"
        );
    }

    struct PopupRoot<'a> {
        picked: &'a mut Option<&'static str>,
    }

    impl View for PopupRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let anchor = crate::widgets::icon_only_response(
                cx.ui(),
                &crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::PLUS),
                "Open choices",
                true,
            );
            let id = cx.ui().make_persistent_id("choice-menu");
            crate::surface::Surface::menu(id, &anchor).show(cx.ui(), |ui| {
                if crate::widgets::button(
                    ui,
                    &crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::CHECK),
                    "Choice A",
                ) {
                    *self.picked = Some("a");
                    crate::surface::close_popups(ui.ctx());
                }
            });
        }
    }

    struct PopupApp {
        picked: Option<&'static str>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl PopupApp {
        fn new() -> Self {
            Self {
                picked: None,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for PopupApp {
        type Root<'a> = PopupRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: PopupRoot {
                    picked: &mut self.picked,
                },
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn popup_surface_opens_on_its_anchor_and_a_pick_lands() {
        let mut harness = Harness::new(PopupApp::new());
        harness.run();
        assert!(!harness.has_label("Choice A"), "menu starts closed");
        harness.click_label("Open choices");
        harness.run();
        assert!(
            harness.has_label("Choice A"),
            "the anchor opens the menu surface"
        );
        harness.click_label("Choice A");
        harness.run();
        assert_eq!(harness.state().picked, Some("a"));
    }

    struct TooltipRoot;

    impl View for TooltipRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let response = cx.ui().label("Hover me");
            crate::surface::Surface::tooltip(&response).show(cx.ui(), |ui| {
                ui.label("Tip text");
            });
        }
    }

    struct TooltipApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for TooltipApp {
        type Root<'a> = TooltipRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: TooltipRoot,
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    struct PillRoot;

    impl View for PillRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            crate::widgets::pill::Pill::new("Sample pill", sqyre_next_theme::BRAND_GOLD)
                .show(cx.ui());
        }
    }

    struct PillApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for PillApp {
        type Root<'a> = PillRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: PillRoot,
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn pill_renders_its_text_at_a_measured_size() {
        let mut harness = Harness::new(PillApp {
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(harness.has_label("Sample pill"), "pill text renders");
        let rect = harness.label_rect("Sample pill").expect("pill rect");
        assert!(
            rect[2] - rect[0] > 20.0,
            "pill has its measured width: {rect:?}"
        );
        assert!(
            rect[3] - rect[1] > 10.0,
            "pill has its measured height: {rect:?}"
        );
    }

    struct SpinnerRoot;

    impl View for SpinnerRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.horizontal(|cx| {
                cx.spinner();
                cx.text("Loading windows");
            });
        }
    }

    struct SpinnerApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for SpinnerApp {
        type Root<'a> = SpinnerRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: SpinnerRoot,
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The brand spinner: a ProgressIndicator beside its message,
    /// and while it shows it keeps scheduling repaints at its pace
    /// (a settled frame would leave the delay at `MAX`).
    #[test]
    fn spinner_shows_and_keeps_repainting() {
        let mut harness = Harness::new(SpinnerApp {
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(2);
        assert!(harness.has_label("Loading windows"));
        assert!(
            harness.has_progress_indicator(),
            "the spinner is a progress indicator"
        );
        let delay = harness.repaint_delay();
        assert!(
            delay <= std::time::Duration::from_millis(50),
            "an animated spinner keeps scheduling repaints, got {delay:?}"
        );
    }

    /// A form over one saved value (the walk's `cx.form`).
    struct FormRoot<'a>(&'a mut dyn sqyre_next_domain::Visit);

    impl View for FormRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.form(self.0);
        }
    }

    struct FormApp<T: sqyre_next_domain::Visit + 'static> {
        value: T,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl<T: sqyre_next_domain::Visit + 'static> FormApp<T> {
        fn new(value: T) -> Self {
            Self {
                value,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl<T: sqyre_next_domain::Visit + 'static> App for FormApp<T> {
        type Root<'a> = FormRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: FormRoot(&mut self.value),
                jobs: self.jobs.clone(),
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// Visible label counts of `value`'s form, recursing exactly as
    /// the walk does (nested, toggled-on, chosen alternative, rows):
    /// a field counts when its own type's `ignores` does not hide it.
    fn visible_label_counts(
        value: &dyn sqyre_next_domain::Visit,
    ) -> std::collections::HashMap<String, usize> {
        use sqyre_next_domain::FieldRef;

        fn collect(
            value: &dyn sqyre_next_domain::Visit,
            out: &mut std::collections::HashMap<String, usize>,
        ) {
            value.visit(&mut |spec, field| {
                if value.ignores(spec) {
                    return;
                }
                *out.entry(spec.label.to_string()).or_default() += 1;
                match field {
                    FieldRef::Nested(inner) => collect(inner, out),
                    FieldRef::Toggle(Some(inner)) => collect(inner, out),
                    FieldRef::Toggle(None) => {}
                    FieldRef::OneOf(chosen) => {
                        if let FieldRef::Nested(inner) = chosen.chosen().1 {
                            collect(inner, out);
                        }
                    }
                    FieldRef::Rows(rows) => {
                        for i in 0..rows.len() {
                            collect(rows.row(i), out);
                        }
                    }
                    FieldRef::Keyed(rows) => {
                        for i in 0..rows.len() {
                            collect(rows.row(i), out);
                        }
                    }
                    FieldRef::Action(action) => collect(&action.kind, out),
                    _ => {}
                }
            });
        }
        let mut counts = std::collections::HashMap::new();
        collect(value, &mut counts);
        counts
    }

    /// Label-node count for `label` in `harness` (text labels only,
    /// not the widgets they name).
    fn label_node_count<A: App>(harness: &Harness<A>, label: &str) -> usize {
        harness
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::Label, label)
            .count()
    }

    fn assert_form_labels<A: App>(
        harness: &mut Harness<A>,
        expected: &std::collections::HashMap<String, usize>,
        what: &str,
    ) {
        if harness.has_label("Advanced") {
            harness.click_label("Advanced");
            harness.run_steps(2);
        }
        for (label, count) in expected {
            assert_eq!(
                label_node_count(harness, label),
                *count,
                "{what}: label {label:?} must render {count} time(s)"
            );
        }
    }

    /// Every blank action type: the walk shows each visible field's
    /// label exactly as many times as the type has such fields, and
    /// an ignored field's label never (I21; 5a's table test).
    #[test]
    fn every_blank_action_type_renders_each_visible_label_once() {
        use sqyre_next_domain::{ActionKind, ActionType};

        for ty in ActionType::ALL {
            let blank = ActionKind::blank(*ty);
            let expected = visible_label_counts(&blank);
            let mut harness = Harness::new(FormApp::new(blank));
            harness.run_steps(2);
            assert_form_labels(&mut harness, &expected, &format!("{ty:?}"));
        }
    }

    /// The other saved kinds the walk already renders: a macro's
    /// meta and a program point, each label once, ignored never.
    /// Settings groups arrive with next-app's settings types.
    #[test]
    fn macro_meta_and_point_forms_render_each_visible_label_once() {
        use sqyre_next_domain::{MacroMeta, Point};

        let meta = MacroMeta::default();
        let expected = visible_label_counts(&meta);
        let mut harness = Harness::new(FormApp::new(meta));
        harness.run_steps(2);
        assert_form_labels(&mut harness, &expected, "MacroMeta");

        let point = Point::default();
        let expected = visible_label_counts(&point);
        let mut harness = Harness::new(FormApp::new(point));
        harness.run_steps(2);
        assert_form_labels(&mut harness, &expected, "Point");
    }

    #[test]
    fn tooltip_surface_shows_on_hover() {
        let mut harness = Harness::new(TooltipApp {
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(!harness.has_label("Tip text"), "no tip before hover");
        harness.inner.get_by_label("Hover me").hover();
        harness.run();
        assert!(
            harness.has_label("Tip text"),
            "hovering the anchor shows its tooltip"
        );
    }

    struct RightPanelRoot {
        list: LeafList,
        form: LeafList,
        center: LeafList,
    }

    impl View for RightPanelRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.place(
                crate::intent::Place::Left,
                crate::path::Segment::Named("list"),
                &mut self.list,
            );
            cx.place(
                crate::intent::Place::Right,
                crate::path::Segment::Named("form"),
                &mut self.form,
            );
            cx.place(
                crate::intent::Place::Center,
                crate::path::Segment::Named("center"),
                &mut self.center,
            );
        }
    }

    struct LeafList(&'static str);

    impl View for LeafList {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.horizontal(|cx| {
                cx.text("Label:");
                let mut text = String::from("value");
                cx.text_edit(self.0, &mut text);
            });
        }
    }

    struct RightPanelApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl RightPanelApp {
        fn new() -> Self {
            Self {
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for RightPanelApp {
        type Root<'a> = RightPanelRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: RightPanelRoot {
                    list: LeafList("List field"),
                    form: LeafList("Form field"),
                    center: LeafList("Center field"),
                },
                jobs: self.jobs.clone(),
                theme: Theme::brand(),
                cx: &self.cx,
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn right_panel_rows_are_not_clipped() {
        let mut harness = Harness::new(RightPanelApp::new());
        harness.run();
        assert!(harness.has_label("Form field"));
        if crate::env::audit_requested() {
            let kept = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../target/next-audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join("right-panel.png"))
                .expect("renders");
        }
    }

    /// Declaration order must not matter: the derive shows placed
    /// fields panel-safely (centre last) whatever the order written.
    #[derive(crate::View)]
    struct OutOfOrderRoot {
        #[field(place = Center)]
        center: LeafList,
        #[field(place = Right)]
        form: LeafList,
        #[field(place = Left)]
        list: LeafList,
    }

    struct OutOfOrderApp {
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl OutOfOrderApp {
        fn new() -> Self {
            Self {
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for OutOfOrderApp {
        type Root<'a> = OutOfOrderRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: OutOfOrderRoot {
                    center: LeafList("Center field"),
                    form: LeafList("Form field"),
                    list: LeafList("List field"),
                },
                jobs: self.jobs.clone(),
                theme: Theme::brand(),
                cx: &self.cx,
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn derived_places_show_panel_safely_in_any_declaration_order() {
        let mut harness = Harness::new(OutOfOrderApp::new());
        harness.run();
        let list = harness.label_rect("List field").expect("left panel label");
        let centre = harness
            .label_rect("Center field")
            .expect("centre panel label");
        let form = harness.label_rect("Form field").expect("right panel label");
        // Left panel hugs the left edge, centre starts after it,
        // the right panel sits at the right edge of the 960 harness.
        assert!(list[0] < 100.0, "left label at {list:?}");
        assert!(centre[0] > 150.0, "centre label at {centre:?}");
        assert!(form[0] > 600.0, "right label at {form:?}");
    }

    #[test]
    fn harness_renders_and_intent_round_trips() {
        let mut harness = Harness::new(CounterApp::new());
        assert!(harness.has_label("Press me"));
        harness.click_label("Press me");
        harness.run();
        assert_eq!(harness.state().clicks, 1);
        // The painted-icon button keeps its plain label and clicks.
        assert!(harness.has_label("Paint me"));
        harness.click_label("Paint me");
        harness.run();
        assert_eq!(harness.state().clicks, 2);
        // Icon-only buttons draw no text but keep their label as the
        // accessible name, for both glyph and painted forms.
        assert!(harness.has_label("Stop here"));
        harness.click_label("Stop here");
        harness.run();
        assert_eq!(harness.state().clicks, 3);
        assert!(harness.has_label("Grid icon"));
        harness.click_label("Grid icon");
        harness.run();
        assert_eq!(harness.state().clicks, 4);
    }
}
