//! Headless test harness over `egui_kittest` (decision 7): run frames
//! against a fixture [`App`](crate::App), query by label and role —
//! the queries are AccessKit queries, so tests read what a screen
//! reader reads. Behind `test-support`; consumers enable it only as
//! a dev-dependency.

use std::path::Path as FsPath;

use egui_kittest::kittest::Queryable;

use crate::shell::Shell;
use crate::view::App;

struct Fixture<A: App> {
    app: A,
    shell: Shell,
}

/// A key a consumer-crate test presses, without naming egui
/// (the app crate names no egui type, I19).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TestKey {
    A,
    K,
    Z,
    Slash,
    Enter,
    Escape,
    Delete,
    ArrowUp,
    ArrowDown,
    Equals,
    Minus,
    Num0,
}

impl TestKey {
    fn egui_key(self) -> egui::Key {
        match self {
            TestKey::A => egui::Key::A,
            TestKey::K => egui::Key::K,
            TestKey::Z => egui::Key::Z,
            TestKey::Slash => egui::Key::Slash,
            TestKey::Enter => egui::Key::Enter,
            TestKey::Escape => egui::Key::Escape,
            TestKey::Delete => egui::Key::Delete,
            TestKey::ArrowUp => egui::Key::ArrowUp,
            TestKey::ArrowDown => egui::Key::ArrowDown,
            TestKey::Equals => egui::Key::Equals,
            TestKey::Minus => egui::Key::Minus,
            TestKey::Num0 => egui::Key::Num0,
        }
    }
}

/// Every field of `form` has an icon, and no two fields of one
/// section share one (`layout.md`). The forms inside a field (a
/// group's, a row's) are checked as forms of their own.
#[track_caller]
pub fn assert_field_icons(form: &str, fields: &'static [sqyre_domain::FieldSpec]) {
    use crate::widgets::field_glyph::field_glyph;
    use sqyre_domain::FieldKind;

    let mut seen = std::collections::HashMap::new();
    for spec in fields {
        // A group is titled in words, and a list of actions is the
        // action tree's; any other field leads with its icon.
        if !matches!(spec.kind, FieldKind::Nested(_) | FieldKind::Actions) {
            let place = (spec.section, field_glyph(spec.label));
            if let Some(other) = seen.insert(place, spec.label) {
                panic!(
                    "{form}: {other:?} and {:?} share an icon in section {:?}",
                    spec.label, spec.section
                );
            }
        }
        // One of several alternatives is drawn in the field's own pair.
        if let (Some(inner), false) = (spec.kind.inner(), matches!(spec.kind, FieldKind::OneOf(_)))
        {
            assert_field_icons(&format!("{form} / {}", spec.label), inner);
        }
    }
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
                    let Fixture { app, shell } = fixture;
                    shell.poll(ui.ctx(), app);
                    shell.show(ui, app);
                },
                Fixture {
                    app,
                    shell: Shell::default(),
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

    /// Whether any node is labelled `label`. (egui 0.38 names a
    /// popup and its contents alike, so a label can match twice;
    /// existence is the question these helpers answer.)
    pub fn has_label(&self, label: &str) -> bool {
        self.inner.query_all_by_label(label).next().is_some()
    }

    /// Whether a progress indicator exists (the spinner, today).
    pub fn has_progress_indicator(&self) -> bool {
        self.inner
            .query_all_by_role(egui::accesskit::Role::ProgressIndicator)
            .next()
            .is_some()
    }

    /// The last frame's repaint delay: an animated widget keeps it
    /// finite (its pace), a settled frame leaves it at `MAX`.
    pub fn repaint_delay(&self) -> std::time::Duration {
        self.inner.output().viewport_output[&egui::ViewportId::ROOT].repaint_delay
    }

    /// Whether any node's label contains `label`.
    pub fn has_label_contains(&self, label: &str) -> bool {
        self.inner
            .query_all_by_label_contains(label)
            .next()
            .is_some()
    }

    /// Run `f` on the first node labelled `label`; panics when
    /// absent. (egui 0.38 can name a container and its child alike,
    /// so a label may match twice; these helpers take the first.)
    fn with_node<R>(&mut self, label: &str, f: impl FnOnce(egui_kittest::Node<'_>) -> R) -> R {
        // egui 0.38 popups and modals size invisibly on their first
        // frame: a node just opened may need one more frame to exist
        // in the tree. Run it, then look again before failing.
        if self.inner.query_all_by_label(label).next().is_none() {
            self.inner.run();
        }
        let node = self
            .inner
            .query_all_by_label(label)
            .next()
            .unwrap_or_else(|| panic!("no node labelled {label:?}"));
        f(node)
    }

    /// Click the node labelled `label` via its AccessKit action
    /// (which also reaches widgets scrolled out of view), after
    /// scrolling it into view; panics when absent.
    pub fn click_label(&mut self, label: &str) {
        self.with_node(label, |node| node.scroll_to_me());
        self.inner.run();
        self.with_node(label, |node| node.click_accesskit());
    }

    /// Click the largest node whose label contains `needle`
    /// (scrolling it into view first); panics when absent. For a
    /// captioned image, whose caption text node shares its words
    /// with the (larger) image widget.
    pub fn click_largest_label_containing(&mut self, needle: &str) {
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .unwrap_or_else(|| panic!("no node labelled containing {needle:?}"))
            .scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .expect("label containing survives the scroll")
            .click_accesskit();
    }

    /// Click the largest node whose label contains `needle` with the
    /// pointer, for tree rows: they take presses, not AccessKit
    /// clicks. Panics when absent.
    pub fn pointer_click_largest_label_containing(&mut self, needle: &str) {
        self.pointer_click_with(needle, egui::Modifiers::NONE);
    }

    /// The same click with the platform command modifier held, which
    /// adds a tree's row to its selection or takes it out.
    pub fn command_click_largest_label_containing(&mut self, needle: &str) {
        self.pointer_click_with(needle, egui::Modifiers::COMMAND);
    }

    fn pointer_click_with(&mut self, needle: &str, modifiers: egui::Modifiers) {
        let pos = self
            .inner
            .query_all_by_label_contains(needle)
            .map(|node| node.rect())
            .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
            .unwrap_or_else(|| panic!("no node labelled containing {needle:?}"))
            .center();
        self.inner
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(pos));
        self.run_steps(1);
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::ModifiersChanged(modifiers));
        for pressed in [true, false] {
            self.inner
                .input_mut()
                .events
                .push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers,
                });
            self.run_steps(1);
        }
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    }

    /// Double click at `pos` with the pointer: a panel's edge takes
    /// presses, not AccessKit clicks.
    pub fn double_click_at(&mut self, pos: [f32; 2]) {
        let pos = egui::Pos2::from(pos);
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::PointerMoved(pos));
        self.run_steps(1);
        for pressed in [true, false, true, false] {
            let events = &mut self.inner.input_mut().events;
            events.push(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        self.run_steps(1);
    }

    /// Click the node labelled `label` after a bounded number of
    /// frames, for surfaces that never settle (several scroll
    /// areas repainting): scrolls into view, runs `steps` frames,
    /// then clicks via AccessKit. Panics when absent.
    pub fn click_label_after_steps(&mut self, label: &str, steps: usize) {
        self.with_node(label, |node| node.scroll_to_me());
        self.run_steps(steps);
        self.with_node(label, |node| node.click_accesskit());
    }

    /// Toggle the checkbox labelled `label` via its AccessKit
    /// action; panics when absent. (Its field's text label shares
    /// the words, so the role has to pick the checkbox itself.)
    pub fn click_checkbox_label(&mut self, label: &str) {
        let role = egui::accesskit::Role::CheckBox;
        if self
            .inner
            .query_all_by_role_and_label(role, label)
            .next()
            .is_none()
        {
            self.inner.run();
        }
        let first = self
            .inner
            .query_all_by_role_and_label(role, label)
            .next()
            .unwrap_or_else(|| panic!("no checkbox labelled {label:?}"));
        first.scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_role_and_label(role, label)
            .next()
            .expect("checkbox survives the scroll")
            .click_accesskit();
    }

    /// Click the button labelled `label` via its AccessKit action
    /// (the role has to pick the button itself when a form label
    /// shares its words, as a menu item's does); panics when
    /// absent.
    pub fn click_button_label(&mut self, label: &str) {
        let role = egui::accesskit::Role::Button;
        if self
            .inner
            .query_all_by_role_and_label(role, label)
            .next()
            .is_none()
        {
            self.inner.run();
        }
        let first = self
            .inner
            .query_all_by_role_and_label(role, label)
            .next()
            .unwrap_or_else(|| panic!("no button labelled {label:?}"));
        first.scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_role_and_label(role, label)
            .next()
            .expect("button survives the scroll")
            .click_accesskit();
    }

    /// Click the `n`th node labelled `label` (0-based, in tree
    /// order) via its AccessKit action; panics when absent. For a
    /// picker row sharing its words with a list row.
    pub fn click_nth_label(&mut self, label: &str, n: usize) {
        let first = self
            .inner
            .query_all_by_label(label)
            .nth(n)
            .unwrap_or_else(|| panic!("no node #{n} labelled {label:?}"));
        first.scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_label(label)
            .nth(n)
            .expect("label survives the scroll")
            .click_accesskit();
    }

    /// Right-click the node labelled `label`, scrolling it into
    /// view first; panics when absent.
    pub fn secondary_click_label(&mut self, label: &str) {
        self.with_node(label, |node| node.scroll_to_me());
        self.inner.run();
        self.with_node(label, |node| node.click_secondary());
    }

    /// Right-click the largest node whose label contains `needle`
    /// (scrolling it into view first); panics when absent. For a
    /// list row, whose accessible name carries its kind and
    /// selection state beside its label.
    pub fn secondary_click_largest_label_containing(&mut self, needle: &str) {
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .unwrap_or_else(|| panic!("no node labelled containing {needle:?}"))
            .scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .expect("label containing survives the scroll")
            .click_secondary();
    }

    /// Press a [`TestKey`]: the egui-free vocabulary consumer
    /// crates test with (the app names no egui type, I19), and
    /// the renderer's own fixtures use too, so no public item
    /// here names an egui type.
    pub fn press_test_key(&mut self, key: TestKey) {
        self.inner.key_press(key.egui_key());
    }

    /// Press a [`TestKey`] with the platform command modifier
    /// (Ctrl on Linux/Windows, Cmd on macOS) held.
    pub fn press_command_test_key(&mut self, key: TestKey) {
        self.inner
            .key_press_modifiers(egui::Modifiers::COMMAND, key.egui_key());
    }

    /// Press the Copy, Cut or Paste chord, as the platform reports it.
    pub fn press_clipboard(&mut self, press: crate::ClipboardPress) {
        self.inner.input_mut().events.push(match press {
            crate::ClipboardPress::Copy => egui::Event::Copy,
            crate::ClipboardPress::Cut => egui::Event::Cut,
            crate::ClipboardPress::Paste(text) => egui::Event::Paste(text),
        });
    }

    /// The text the last frame put on the clipboard.
    pub fn copied_text(&self) -> Option<String> {
        let commands = &self.inner.output().platform_output.commands;
        commands.iter().find_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
    }

    /// Press Alt+ArrowDown (`down`) or Alt+ArrowUp, then release.
    pub fn alt_arrow(&mut self, down: bool) {
        let key = if down {
            egui::Key::ArrowDown
        } else {
            egui::Key::ArrowUp
        };
        self.inner.key_press_modifiers(egui::Modifiers::ALT, key);
    }

    /// Focus the node labelled `label` and type `text` into it.
    pub fn type_into_label(&mut self, label: &str, text: &str) {
        self.with_node(label, |node| node.focus());
        self.inner.step();
        self.with_node(label, |node| node.type_text(text));
    }

    /// [`Self::type_into_label`] for a field whose icon carries the
    /// same name: the text box labelled `label`.
    pub fn type_into_text_box(&mut self, label: &str, text: &str) {
        let role = egui::accesskit::Role::TextInput;
        self.inner.get_by_role_and_label(role, label).focus();
        self.inner.step();
        self.inner
            .get_by_role_and_label(role, label)
            .type_text(text);
    }

    /// Give the node labelled `label` the keyboard focus, as a
    /// Tab or click into it would.
    pub fn focus_label(&mut self, label: &str) {
        self.with_node(label, |node| node.focus());
        self.inner.run();
    }

    /// Whether the node labelled `label` holds keyboard focus.
    pub fn label_is_focused(&self, label: &str) -> bool {
        self.inner
            .query_all_by_label(label)
            .next()
            .is_some_and(|node| node.is_focused())
    }

    /// Hover the node labelled `label` (scrolling it into view
    /// first); panics when absent. Run frames afterwards to let
    /// hover surfaces appear.
    pub fn hover_label(&mut self, label: &str) {
        self.with_node(label, |node| node.scroll_to_me());
        self.inner.run();
        self.with_node(label, |node| node.hover());
    }

    /// Hover the largest node whose label contains `needle`
    /// (scrolling it into view first); panics when absent. For a
    /// captioned image, whose caption text node shares its words
    /// with the (larger) image widget.
    pub fn hover_largest_label_containing(&mut self, needle: &str) {
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .unwrap_or_else(|| panic!("no node labelled containing {needle:?}"))
            .scroll_to_me();
        self.inner.run();
        self.inner
            .query_all_by_label_contains(needle)
            .max_by(|a, b| {
                let area = |rect: egui::Rect| rect.width() * rect.height();
                area(a.rect()).total_cmp(&area(b.rect()))
            })
            .expect("label containing survives the scroll")
            .hover();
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

    /// Rects of every node whose label contains `needle` (a row
    /// with a marker suffix, today).
    pub fn rects_containing(&self, needle: &str) -> Vec<[f32; 4]> {
        self.inner
            .query_all_by_label_contains(needle)
            .map(|node| {
                let r = node.rect();
                [r.min.x, r.min.y, r.max.x, r.max.y]
            })
            .collect()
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
    use sqyre_theme::Theme;

    struct ButtonRoot;

    impl View for ButtonRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            if cx.icon_button(
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::PLAY),
                "Press me",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(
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

    /// A 1x1 red RGBA PNG, a program's saved icon bytes.
    const ONE_PIXEL_PNG: [u8; 70] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    struct IconRowRoot;

    impl View for IconRowRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let icon = cx.program_icon(&sqyre_domain::NameKey::of("Game"));
            let game = cx.selectable_row_with_icon_outcome("Game", false, icon.as_deref());
            if game.clicked {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            let plain = cx.selectable_row_outcome("Plain", false);
            if plain.clicked {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
        }
    }

    struct IconRowApp {
        clicks: u32,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl IconRowApp {
        fn new() -> Self {
            let mut icons = std::collections::HashMap::new();
            icons.insert(
                sqyre_domain::NameKey::of("Game"),
                std::sync::Arc::from(&ONE_PIXEL_PNG[..]),
            );
            Self {
                clicks: 0,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::with_geometries_and_program_icons(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                    std::sync::Arc::new(crate::widgets::coord::CoordGeometries::new()),
                    icons,
                ),
            }
        }
    }

    impl App for IconRowApp {
        type Root<'a> = IconRowRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: IconRowRoot,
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

    struct TreeRoot<'a> {
        rows: &'a [crate::widgets::tree::TreeRow],
    }

    impl View for TreeRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let _ = cx.tree_view(self.rows, &[], &Default::default());
        }
    }

    struct TreeApp {
        rows: Vec<crate::widgets::tree::TreeRow>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl TreeApp {
        fn new() -> Self {
            use sqyre_domain::{kind, EntityId, TreeNodeRef};
            let root = EntityId::<kind::Action>::new();
            let row = |id: EntityId<kind::Action>,
                       label: &str,
                       icon: Option<std::sync::Arc<[u8]>>|
             -> crate::widgets::tree::TreeRow {
                crate::widgets::tree::TreeRow {
                    node: crate::widgets::tree::TreeNode::Action(id),
                    label: label.to_string(),
                    icon: crate::widgets::icon::ActionIconSpec::Glyph(""),
                    category: None,
                    containing_list: TreeNodeRef::Action(root),
                    depth: 0,
                    disabled: false,
                    is_dir: false,
                    problem: None,
                    has_else: false,
                    else_visible: false,
                    pills: Vec::new(),
                    tip: Vec::new(),
                    targets_tip: Vec::new().into(),
                    program_icon: icon,
                }
            };
            Self {
                rows: vec![
                    row(root, "Loop", Some(std::sync::Arc::from(&ONE_PIXEL_PNG[..]))),
                    row(EntityId::new(), "Wait", None),
                ],
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for TreeApp {
        type Root<'a> = TreeRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: TreeRoot { rows: &self.rows },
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
    fn a_tree_row_with_a_program_icon_still_renders_its_label() {
        let mut harness = Harness::new(TreeApp::new());
        harness.run();
        assert!(
            harness.has_label("Loop"),
            "the row leading with a program icon keeps its label"
        );
        assert!(
            harness.has_label("Wait"),
            "the row without one stands beside it"
        );
    }

    #[test]
    fn a_row_with_a_program_icon_keeps_its_label_and_click() {
        let mut harness = Harness::new(IconRowApp::new());
        harness.run();
        assert!(harness.has_label("Game"), "the icon row keeps its label");
        assert!(harness.has_label("Plain"), "the plain row stands beside it");
        harness.click_label("Game");
        harness.run_steps(2);
        assert_eq!(harness.state().clicks, 1, "the icon row still clicks");
        harness.click_label("Plain");
        harness.run_steps(2);
        assert_eq!(harness.state().clicks, 2, "and so does the row without one");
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
        audit_shot(&mut harness, "window-surface");
    }

    struct PaletteRoot<'a> {
        query: &'a mut String,
        selected: &'a mut usize,
        picked: &'a mut Option<usize>,
        closed: &'a mut bool,
        open_now: &'a mut bool,
    }

    impl View for PaletteRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let rows = vec![
                crate::PaletteRowView {
                    label: "Farm".into(),
                    hint: "Macro".into(),
                    icon: crate::ButtonIcon::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                },
                crate::PaletteRowView {
                    label: "Fish".into(),
                    hint: "Macro".into(),
                    icon: crate::ButtonIcon::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                },
                crate::PaletteRowView {
                    label: "Feed".into(),
                    hint: "Macro".into(),
                    icon: crate::ButtonIcon::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                },
            ];
            let outcome = cx.palette(
                &Path::named("palette"),
                self.query,
                &rows,
                self.selected,
                *self.open_now,
            );
            *self.open_now = false;
            match outcome {
                crate::PaletteOutcome::Picked(index) => *self.picked = Some(index),
                crate::PaletteOutcome::EscapeClose | crate::PaletteOutcome::Closed => {
                    *self.closed = true;
                }
                crate::PaletteOutcome::QueryChanged
                | crate::PaletteOutcome::EscapeClear
                | crate::PaletteOutcome::Moved
                | crate::PaletteOutcome::Open => {}
            }
        }
    }

    struct PaletteApp {
        query: String,
        selected: usize,
        picked: Option<usize>,
        closed: bool,
        open_now: bool,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl PaletteApp {
        fn new() -> Self {
            Self {
                query: String::new(),
                selected: 0,
                picked: None,
                closed: false,
                open_now: true,
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for PaletteApp {
        type Root<'a> = PaletteRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: PaletteRoot {
                    query: &mut self.query,
                    selected: &mut self.selected,
                    picked: &mut self.picked,
                    closed: &mut self.closed,
                    open_now: &mut self.open_now,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The palette opens focused on its search, arrows move its
    /// keyboard selection wrapping at both ends, and Enter picks
    /// it (surfaces.md, lists.md).
    #[test]
    fn palette_arrows_move_and_enter_picks() {
        let mut harness = Harness::new(PaletteApp::new());
        harness.run_steps(3);
        assert!(harness.has_label("Search commands"), "palette search shows");
        assert!(harness.has_label_contains("Farm"), "rows show");
        audit_shot(&mut harness, "palette");
        harness.press_test_key(TestKey::ArrowDown);
        harness.run_steps(2);
        assert_eq!(harness.state().selected, 1, "the selection moved");
        harness.press_test_key(TestKey::ArrowDown);
        harness.run_steps(2);
        assert_eq!(harness.state().selected, 2, "and again");
        harness.press_test_key(TestKey::ArrowDown);
        harness.run_steps(2);
        assert_eq!(harness.state().selected, 0, "down wraps to the first row");
        harness.press_test_key(TestKey::ArrowUp);
        harness.run_steps(2);
        assert_eq!(harness.state().selected, 2, "up wraps to the last row");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        assert_eq!(harness.state().picked, Some(2), "Enter picked the row");
    }

    /// Esc clears a typed query first, then closes (surfaces.md).
    #[test]
    fn palette_escape_clears_query_then_closes() {
        let mut harness = Harness::new(PaletteApp::new());
        harness.state_mut().query = "fa".into();
        harness.run_steps(3);
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(2);
        assert!(harness.state().query.is_empty(), "first Esc only cleared");
        assert!(!harness.state().closed, "still open after clearing");
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(2);
        assert!(harness.state().closed, "second Esc closed it");
    }

    struct LabelRoot(&'static str);

    impl View for LabelRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text(self.0);
        }
    }

    struct WindowOpenRoot<'a> {
        open: &'a mut bool,
    }

    impl View for WindowOpenRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mut child = LabelRoot("Log content");
            cx.window_surface(&Path::named("logs"), "Logs", self.open, &mut child);
        }
    }

    struct WindowOpenApp {
        open: bool,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for WindowOpenApp {
        type Root<'a> = WindowOpenRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: WindowOpenRoot {
                    open: &mut self.open,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A closable window follows its caller's open state: the
    /// close button (or Esc) writes it false, the window goes.
    #[test]
    fn window_surface_follows_its_open_state() {
        let mut harness = Harness::new(WindowOpenApp {
            open: true,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(harness.has_label("Log content"), "window contents show");
        audit_shot(&mut harness, "window-open-surface");
        harness.state_mut().open = false;
        harness.run();
        assert!(
            !harness.has_label("Log content"),
            "closing the state closes the window"
        );
    }

    struct LogImageRoot<'a> {
        state: &'a mut crate::ImageViewState,
        clicked: &'a mut bool,
    }

    impl View for LogImageRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let image = sqyre_ports::LogImage {
                label: "region".into(),
                width: 2,
                height: 2,
                rgba: std::sync::Arc::new(vec![
                    255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 0, 255,
                ]),
                annotations: Vec::new(),
            };
            if cx.log_image(
                &image,
                self.state,
                false,
                &[sqyre_ports::DesktopRect::new(0, 0, 1, 1)],
                None,
            ) {
                *self.clicked = true;
            }
        }
    }

    struct LogImageApp {
        state: crate::ImageViewState,
        clicked: bool,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for LogImageApp {
        type Root<'a> = LogImageRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: LogImageRoot {
                    state: &mut self.state,
                    clicked: &mut self.clicked,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A log frame paints its texture under its label, marks and
    /// all, without needing saved image bytes (action-logs.md).
    #[test]
    fn log_image_paints_its_frame() {
        let mut harness = Harness::new(LogImageApp {
            state: crate::ImageViewState::default(),
            clicked: false,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(harness.has_label("region"), "the frame is named");
        audit_shot(&mut harness, "log-image");
    }

    struct HoverPaintRoot<'a> {
        painted: &'a mut Option<egui::Rect>,
    }

    impl View for HoverPaintRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let image = sqyre_ports::LogImage {
                label: "region".into(),
                width: 720,
                height: 540,
                rgba: std::sync::Arc::new(vec![255; 720 * 540 * 4]),
                annotations: Vec::new(),
            };
            let (ui, _cx, _intents, theme, _place, textures) = cx.parts();
            *self.painted = Some(crate::widgets::image_view::paint_hover_image(
                ui,
                textures,
                theme,
                &image,
                &[],
                &[],
            ));
        }
    }

    struct HoverPaintApp {
        painted: Option<egui::Rect>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for HoverPaintApp {
        type Root<'a> = HoverPaintRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: HoverPaintRoot {
                    painted: &mut self.painted,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// Hovering a log thumbnail shows it larger in its tooltip
    /// (action-logs.md): the hover painting fits a 720×540 frame
    /// to the 360×270 hover box.
    #[test]
    fn log_hover_image_paints_at_the_hover_box() {
        let mut harness = Harness::new(HoverPaintApp {
            painted: None,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(2);
        let rect = harness.state().painted.expect("the hover image painted");
        assert_eq!(
            [rect.width(), rect.height()],
            [360.0, 270.0],
            "fitted to the hover box, larger than the thumbnail's fit"
        );
    }

    struct PromptRoot<'a> {
        behind: &'a mut String,
        prompt_text: &'a mut String,
        open: bool,
    }

    impl View for PromptRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text_edit("Message", "", self.behind, 0, |_, _| {});
            if self.open {
                let id = cx.ui().make_persistent_id("recorder-prompt");
                crate::surface::Surface::recorder(id).show(cx.ui(), |ui| {
                    crate::widgets::singleline_response(ui, "Prompt keys", self.prompt_text);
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
        audit_shot(&mut harness, "prompt-surface");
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

    struct ConfirmRoot;

    impl View for ConfirmRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.confirm_prompt(
                &Path::root(),
                "Delete Farm?",
                "Delete",
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::TRASH),
                crate::widgets::ButtonKind::Danger,
            );
        }
    }

    struct ConfirmApp {
        intents: Vec<Intent>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl ConfirmApp {
        fn new() -> Self {
            Self {
                intents: Vec::new(),
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for ConfirmApp {
        type Root<'a> = ConfirmRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: ConfirmRoot,
                theme: Theme::brand(),
                cx: &self.cx,
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The confirm prompt renders its message and buttons, and each
    /// button emits its intent for the path it was shown for.
    #[test]
    fn confirm_prompt_emits_confirm_and_close() {
        let mut harness = Harness::new(ConfirmApp::new());
        harness.run();
        assert!(harness.has_label_contains("Delete Farm?"));
        harness.click_label("Delete");
        harness.run();
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Confirm(p) if *p == Path::root())),
            "confirm emitted: {:?}",
            harness.state().intents
        );

        let mut harness = Harness::new(ConfirmApp::new());
        harness.run();
        harness.click_label("Cancel");
        harness.run();
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Close(p) if *p == Path::root())),
            "close emitted: {:?}",
            harness.state().intents
        );

        // A lone Esc cancels (surfaces.md); one pressed while
        // another key is down does not.
        let mut harness = Harness::new(ConfirmApp::new());
        harness.run();
        harness.inner.key_down(egui::Key::A);
        harness.run();
        harness.press_test_key(TestKey::Escape);
        harness.run();
        assert!(harness.state().intents.is_empty(), "A+Esc is a chord");
        harness.inner.key_up(egui::Key::A);
        harness.run();
        harness.press_test_key(TestKey::Escape);
        harness.run();
        assert!(
            matches!(&harness.state().intents[..], [Intent::Close(p)] if *p == Path::root()),
            "Esc cancelled: {:?}",
            harness.state().intents
        );

        // Enter confirms (surfaces.md) while nothing in the
        // prompt holds the keyboard.
        let mut harness = Harness::new(ConfirmApp::new());
        harness.run();
        harness.press_test_key(TestKey::Enter);
        harness.run();
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Confirm(p) if *p == Path::root())),
            "Enter confirmed: {:?}",
            harness.state().intents
        );

        // Enter while Cancel holds the keyboard belongs to
        // Cancel, not to the confirm.
        let mut harness = Harness::new(ConfirmApp::new());
        harness.run();
        harness.inner.get_by_label("Cancel").focus();
        harness.run();
        harness.press_test_key(TestKey::Enter);
        harness.run();
        assert!(
            !harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Confirm(_))),
            "focused Cancel kept its Enter: {:?}",
            harness.state().intents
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
                if crate::widgets::icon_button(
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
        audit_shot(&mut harness, "popup-surface");
        harness.click_label("Choice A");
        harness.run();
        assert_eq!(harness.state().picked, Some("a"));
    }

    struct SectionPopupRoot<'a> {
        meta: &'a mut sqyre_domain::MacroMeta,
        open: &'a mut bool,
    }

    impl View for SectionPopupRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let meta = &mut *self.meta;
            cx.popup_button(
                &Path::named("section-popup"),
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::TAG),
                "Open tags",
                crate::widgets::ButtonKind::Neutral,
                self.open,
                |cx| cx.form_section(meta, "Grouping"),
            );
        }
    }

    struct SectionPopupApp {
        meta: sqyre_domain::MacroMeta,
        open: bool,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for SectionPopupApp {
        type Root<'a> = SectionPopupRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: SectionPopupRoot {
                    meta: &mut self.meta,
                    open: &mut self.open,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A popup holding a section's card hugs it, and follows its
    /// entry box as the text in it grows and goes (`layout.md`).
    #[test]
    fn a_popup_is_as_wide_as_the_card_it_holds() {
        let mut harness = Harness::new(SectionPopupApp {
            meta: sqyre_domain::MacroMeta::default(),
            open: true,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        // The popup's width, and its entry box's.
        let widths = |harness: &Harness<SectionPopupApp>| {
            let popup = harness.inner.ctx.memory(|m| {
                m.layer_ids()
                    .filter(|layer| layer.order == egui::Order::Foreground)
                    .find_map(|layer| m.area_rect(layer.id))
                    .expect("the popup shows")
            });
            let entry = harness
                .inner
                .query_all_by_role(egui::accesskit::Role::TextInput)
                .next()
                .expect("the entry box shows")
                .rect();
            (popup.width(), entry.width())
        };
        harness.run_steps(4);
        let (empty, empty_box) = widths(&harness);
        // The field's icon and separator, and the frames' padding.
        let around = empty - empty_box;
        assert!(
            around < 80.0,
            "slack around the box: {empty} vs {empty_box}"
        );

        harness.type_into_text_box("Tags", "Game Inventory Slots");
        harness.run_steps(4);
        audit_shot(&mut harness, "section-popup");
        let (long, long_box) = widths(&harness);
        assert!(long_box > empty_box, "the box grew: {long_box}");
        assert!(
            (long - long_box - around).abs() < 1.0,
            "{long} vs {long_box}"
        );

        harness.press_test_key(TestKey::Enter);
        harness.run_steps(4);
        harness.click_label("Remove Game Inventory Slots");
        harness.run_steps(4);
        assert_eq!(widths(&harness), (empty, empty_box), "it shrank back");
    }

    struct TooltipRoot;

    impl View for TooltipRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let response = cx.ui().label("Hover me");
            crate::surface::Surface::tooltip(&response).show(cx.ui(), |ui| {
                ui.label("Tip text");
            });
            cx.ui().label("Elsewhere");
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
            let theme = *cx.theme();
            crate::widgets::pill::Pill::new("Sample pill", sqyre_theme::BRAND_GOLD)
                .show(cx.ui(), &theme);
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
        audit_shot(&mut harness, "pill");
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
        audit_shot(&mut harness, "spinner");
    }

    /// Keep this fixture's screenshot as an audit scene when asked
    /// (`SQYRE_AUDIT=1`; rendering needs a GPU adapter, so it
    /// is opt-in like the old layout audit). The scene list is the
    /// fixtures named for the maps: macros-page,
    /// prompt/popup/window/tooltip surfaces, pill, spinner,
    /// search-row, form-image-search.
    fn audit_shot<A: App>(harness: &mut Harness<A>, name: &str) {
        if crate::env::audit_requested() {
            let kept =
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/audit");
            std::fs::create_dir_all(&kept).expect("audit dir");
            harness
                .screenshot(&kept.join(format!("{name}.png")))
                .expect("scene renders");
        }
    }

    /// A form over one saved value (the walk's `cx.form`).
    struct FormRoot<'a>(&'a mut dyn sqyre_domain::Visit);

    impl View for FormRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.form(self.0);
        }
    }

    struct FormApp<T: sqyre_domain::Visit + 'static> {
        value: T,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl<T: sqyre_domain::Visit + 'static> FormApp<T> {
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

    impl<T: sqyre_domain::Visit + 'static> App for FormApp<T> {
        type Root<'a> = FormRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: FormRoot(&mut self.value),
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
        value: &dyn sqyre_domain::Visit,
    ) -> std::collections::HashMap<String, usize> {
        use sqyre_domain::FieldRef;

        fn collect(
            value: &dyn sqyre_domain::Visit,
            out: &mut std::collections::HashMap<String, usize>,
        ) {
            let mut sections = std::collections::HashSet::new();
            value.visit(&mut |spec, field| {
                if value.ignores(spec) {
                    return;
                }
                // A list of actions is the action tree's; a section
                // shows once per value that has it.
                let shown = !matches!(field, FieldRef::Actions(_));
                *out.entry(spec.label.to_string()).or_default() += usize::from(shown);
                if shown && !spec.section.is_empty() {
                    sections.insert((spec.section, spec.advanced));
                }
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
            for (section, _) in sections {
                *out.entry(section.to_string()).or_default() += 1;
            }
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
                "{what}: field {label:?} must be named {count} time(s)"
            );
        }
    }

    /// Every blank action type: the walk shows each visible field's
    /// label exactly as many times as the type has such fields, each
    /// section's title once, and an ignored field's or a list of
    /// actions' label never (I21; 5a's table test).
    #[test]
    fn every_blank_action_type_renders_each_visible_label_once() {
        use sqyre_domain::{ActionKind, ActionType};

        for ty in ActionType::ALL {
            let blank = ActionKind::blank(*ty);
            let expected = visible_label_counts(&blank);
            let mut harness = Harness::new(FormApp::new(blank));
            harness.run_steps(2);
            assert_form_labels(&mut harness, &expected, &format!("{ty:?}"));
            if *ty == ActionType::ImageSearch {
                audit_shot(&mut harness, "form-image-search");
            }
        }
    }

    /// Every action's and every saved entity's fields have icons
    /// that tell them apart (`layout.md`). The Settings types are
    /// checked where they are known, in the app.
    #[test]
    fn every_form_field_has_its_own_icon() {
        use sqyre_domain::{ActionType, Fields};

        for ty in ActionType::ALL {
            super::assert_field_icons(ty.label(), ty.fields());
        }
        for (form, fields) in [
            ("Macro", sqyre_domain::MacroMeta::FIELDS),
            ("Variable", sqyre_domain::VariableDecl::FIELDS),
            ("Program", sqyre_domain::ProgramMeta::FIELDS),
            ("Point", sqyre_domain::Point::FIELDS),
            ("Search area", sqyre_domain::SearchArea::FIELDS),
            ("Item", sqyre_domain::Item::FIELDS),
            ("Mask", sqyre_domain::Mask::FIELDS),
            ("Atlas", sqyre_domain::Atlas::FIELDS),
            ("Overlay button", sqyre_domain::OverlayButton::FIELDS),
        ] {
            super::assert_field_icons(form, fields);
        }
    }

    /// The other saved kinds the walk already renders: a macro's
    /// meta and a program point, each label once, ignored never.
    /// Settings groups use the persist settings types.
    #[test]
    fn macro_meta_and_point_forms_render_each_visible_label_once() {
        use sqyre_domain::{MacroMeta, Point};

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

    struct SearchRoot<'a> {
        query: &'a mut String,
        sort: &'a mut crate::SortDir,
    }

    impl View for SearchRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.search_row(
                "things",
                Some(Command::New),
                self.query,
                Some(self.sort),
                None,
            );
        }
    }

    /// A fixture app whose sort choice persists the way settings
    /// will: `apply` saves it when the search row reports a change,
    /// and a fresh app loads it back.
    struct SearchApp {
        query: String,
        sort: crate::SortDir,
        persisted: Option<crate::SortDir>,
        saved_queries: Vec<String>,
        intents: Vec<Intent>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl SearchApp {
        fn new(persisted: Option<crate::SortDir>) -> Self {
            Self {
                query: String::new(),
                sort: persisted.unwrap_or_default(),
                persisted,
                saved_queries: Vec::new(),
                intents: Vec::new(),
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for SearchApp {
        type Root<'a> = SearchRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: SearchRoot {
                    query: &mut self.query,
                    sort: &mut self.sort,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            for intent in &intents {
                if matches!(
                    intent,
                    Intent::Edited(path)
                        if path.segments().iter().any(|s| matches!(s, crate::path::Segment::Field("search")))
                ) {
                    self.persisted = Some(self.sort);
                    self.saved_queries.push(self.query.clone());
                }
            }
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn search_row_sorts_queries_and_saves_the_choice() {
        let mut harness = Harness::new(SearchApp::new(None));
        harness.run_steps(2);
        assert!(harness.has_label("Search things"), "search field renders");
        assert!(
            harness.has_label("Sorted things A to Z"),
            "sort starts A to Z"
        );
        assert!(
            harness.has_label("New things"),
            "New sits in the search row"
        );
        audit_shot(&mut harness, "search-row");

        harness.click_label("Sorted things A to Z");
        harness.run_steps(2);
        assert_eq!(harness.state().sort, crate::SortDir::Descending);
        assert_eq!(
            harness.state().persisted,
            Some(crate::SortDir::Descending),
            "the toggle saved the choice (as settings will)"
        );
        assert!(harness.has_label("Sorted things Z to A"));

        harness.type_into_label("Search things", "ab");
        harness.run_steps(2);
        assert_eq!(harness.state().query, "ab");
        assert_eq!(
            harness.state().saved_queries.last().map(String::as_str),
            Some("ab"),
            "typing reports the search edit"
        );

        harness.click_label("Clear search");
        harness.run_steps(1);
        assert_eq!(
            harness.state().query,
            "",
            "the clear button empties the query"
        );

        harness.type_into_label("Search things", "ab");
        harness.run_steps(2);
        assert_eq!(harness.state().query, "ab");
        assert!(
            harness.label_is_focused("Search things"),
            "the search field holds focus before Esc"
        );
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(1);
        assert_eq!(
            harness.state().query,
            "",
            "Esc in the focused search field clears the query"
        );
        assert_eq!(
            harness.state().saved_queries.last().map(String::as_str),
            Some(""),
            "the clear reports the search edit"
        );

        harness.click_label("New things");
        harness.run_steps(1);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Run(_, Command::New))),
            "New emits its command"
        );

        // Restart: the saved choice comes back.
        let saved = harness.state().persisted;
        let mut restarted = Harness::new(SearchApp::new(saved));
        restarted.run_steps(1);
        assert!(
            restarted.has_label("Sorted things Z to A"),
            "the choice survived"
        );
    }

    /// The search field is one bordered pair (`layout.md`): its
    /// width never changes when Clear appears, and Clear sits
    /// inside the field's row at its right edge.
    #[test]
    fn search_field_width_is_stable_and_clear_sits_inside() {
        let mut harness = Harness::new(SearchApp::new(None));
        harness.run_steps(2);
        let before = harness
            .label_rect("Search things")
            .expect("the search field renders");
        harness.type_into_label("Search things", "ab");
        harness.run_steps(2);
        let after = harness
            .label_rect("Search things")
            .expect("the search field renders");
        assert_eq!(
            (before[0], before[2] - before[0]),
            (after[0], after[2] - after[0]),
            "typing (and Clear appearing) never resizes the field: {before:?} vs {after:?}"
        );
        let clear = harness
            .label_rect("Clear search")
            .expect("clear shows with a query");
        assert!(
            clear[0] >= after[2] - 1.0,
            "clear sits after the editor, inside the pair: {clear:?} vs {after:?}"
        );
        assert!(
            clear[1] >= after[1] - 4.0 && clear[3] <= after[3] + 4.0,
            "clear shares the field's row band: {clear:?} vs {after:?}"
        );
    }

    /// A search field's editor and Clear share one vertical
    /// centre, and the gap between them is the theme's small
    /// space step (`layout.md`).
    #[test]
    fn search_field_centres_its_row_and_uses_the_small_gap() {
        let mut harness = Harness::new(HintApp {
            query: String::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(2);
        harness.type_into_label("Search things", "some text");
        harness.run_steps(2);
        let editor = harness
            .label_rect("Search things")
            .expect("the search field renders");
        let clear = harness
            .label_rect("Clear search")
            .expect("clear shows with a query");
        let editor_centre = (editor[1] + editor[3]) / 2.0;
        let clear_centre = (clear[1] + clear[3]) / 2.0;
        assert!(
            (editor_centre - clear_centre).abs() < 1.0,
            "the editor and Clear share one vertical centre: {editor:?} vs {clear:?}"
        );
        let gap = clear[0] - editor[2];
        let small = sqyre_theme::Theme::brand().space(sqyre_theme::Space::Sm);
        assert!(
            (gap - small).abs() < 1.0,
            "the gap inside the pair is the density gap: {gap} vs {small}"
        );
    }

    /// The search row is only as tall as its pair, and that
    /// height stays put (`layout.md`).
    #[test]
    fn search_row_stays_as_tall_as_its_pair() {
        let mut harness = Harness::new(SearchApp::new(None));
        harness.run_steps(2);
        let early = harness
            .label_rect("Search things")
            .expect("the search field renders");
        let sort = harness
            .label_rect("Sorted things A to Z")
            .expect("the sort button renders");
        harness.run_steps(8);
        let later = harness
            .label_rect("Search things")
            .expect("the search field still renders");
        let sort_later = harness
            .label_rect("Sorted things A to Z")
            .expect("the sort button still renders");
        assert_eq!(
            (early[1], early[3] - early[1]),
            (later[1], later[3] - later[1]),
            "the search field stays where it settled: {early:?} vs {later:?}"
        );
        let row_top = early[1].min(sort[1]);
        let row_bottom = early[3].max(sort[3]);
        let later_top = later[1].min(sort_later[1]);
        let later_bottom = later[3].max(sort_later[3]);
        assert!(
            (row_bottom - row_top - (later_bottom - later_top)).abs() < 1.0,
            "the search row stays as tall as its pair: {row_top}..{row_bottom} vs {later_top}..{later_bottom}"
        );
        assert!(
            later[1] < 24.0,
            "the search row sits at the panel top: {later:?}"
        );
    }

    /// Form rows align on the field pair (`layout.md`):
    /// a short-named field's pair and a longer one's start at
    /// the same x, and the field icon shares its editor's centre.
    #[test]
    fn form_rows_align_on_the_field_icon() {
        use sqyre_domain::{ActionKind, ActionType};

        let blank = ActionKind::blank(ActionType::ImageSearch);
        let mut harness = Harness::new(FormApp::new(blank));
        harness.run_steps(2);
        if harness.has_label("Advanced") {
            harness.click_label("Advanced");
            harness.run_steps(2);
        }
        let by_role = |role: egui::accesskit::Role, label: &str| {
            let node = harness
                .inner
                .query_all_by_role_and_label(role, label)
                .next()
                .unwrap_or_else(|| panic!("{label} renders"));
            let r = node.rect();
            [r.min.x, r.min.y, r.max.x, r.max.y]
        };
        let stepper = by_role(egui::accesskit::Role::SpinButton, "Blur");
        let blur_icon = by_role(egui::accesskit::Role::Label, "Blur");
        let sort_icon = by_role(egui::accesskit::Role::Label, "Sort by");
        assert!(
            (blur_icon[0] - sort_icon[0]).abs() < 1.0,
            "field pairs start at one x: {blur_icon:?} vs {sort_icon:?}"
        );
        assert!(
            stepper[0] > blur_icon[2],
            "the editor sits after its field icon: {stepper:?} vs {blur_icon:?}"
        );
        let icon_centre = (blur_icon[1] + blur_icon[3]) / 2.0;
        let editor_centre = (stepper[1] + stepper[3]) / 2.0;
        assert!(
            (icon_centre - editor_centre).abs() < 1.0,
            "the field icon shares its editor's vertical centre: {blur_icon:?} vs {stepper:?}"
        );
    }

    /// A separator stands between a pair's leading icon and its
    /// editor, one density gap from each, in a form field's pair
    /// and in the search field alike (`layout.md`).
    #[test]
    fn a_separator_stands_between_a_pairs_icon_and_its_editor() {
        use sqyre_domain::{ActionKind, ActionType};

        /// The x of each vertical line crossing `row`'s centre.
        fn lines_across(output: &egui::FullOutput, row: [f32; 4]) -> Vec<f32> {
            let centre = (row[1] + row[3]) / 2.0;
            output
                .shapes
                .iter()
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::LineSegment { points: [a, b], .. }
                        if a.x == b.x && a.y < centre && centre < b.y =>
                    {
                        Some(a.x)
                    }
                    _ => None,
                })
                .collect()
        }
        let gap = sqyre_theme::Theme::brand().space(sqyre_theme::Space::Sm);

        let blank = ActionKind::blank(ActionType::ImageSearch);
        let mut form = Harness::new(FormApp::new(blank));
        form.run_steps(2);
        if form.has_label("Advanced") {
            form.click_label("Advanced");
            form.run_steps(2);
        }
        let icon = form
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::Label, "Blur")
            .next()
            .expect("the blur icon renders")
            .rect();
        let stepper = form
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::SpinButton, "Blur")
            .next()
            .expect("the blur stepper renders")
            .rect();
        let stepper = [stepper.min.x, stepper.min.y, stepper.max.x, stepper.max.y];
        let lines = lines_across(form.inner.output(), stepper);
        let between: Vec<f32> = lines
            .into_iter()
            .filter(|x| (icon.max.x..stepper[0]).contains(x))
            .collect();
        let [line] = between[..] else {
            panic!("one separator between icon and editor: {between:?}");
        };
        assert!(
            (line - icon.max.x - gap).abs() <= 1.0 && (stepper[0] - line - gap).abs() <= 1.0,
            "one gap each side: {icon:?} | {line} | {stepper:?}"
        );

        let mut search = Harness::new(SearchApp::new(None));
        search.run_steps(2);
        let editor = search
            .label_rect("Search things")
            .expect("the search field renders");
        let lines = lines_across(search.inner.output(), editor);
        assert!(
            lines.iter().any(|x| (editor[0] - x - gap).abs() <= 1.0),
            "a separator leads the search editor: {lines:?} vs {editor:?}"
        );
    }

    /// A number entry ends in the split S (`fields.md`): the upper
    /// stroke increases, the lower one right below it decreases.
    #[test]
    fn a_number_entry_steps_by_the_split_s() {
        use sqyre_domain::{ActionKind, ActionType};

        let blank = ActionKind::blank(ActionType::ImageSearch);
        let mut harness = Harness::new(FormApp::new(blank));
        harness.run_steps(2);
        if harness.has_label("Advanced") {
            harness.click_label("Advanced");
            harness.run_steps(2);
        }
        let blur = |harness: &Harness<FormApp<ActionKind>>| match &harness.state().value {
            ActionKind::ImageSearch(search) => search.blur,
            other => panic!("unexpected {other:?}"),
        };
        let before = blur(&harness);
        let up = harness.label_rect("Increase Blur").expect("upper stroke");
        let down = harness.label_rect("Decrease Blur").expect("lower stroke");
        assert_eq!((up[0], up[2]), (down[0], down[2]), "one column");
        assert!((up[3] - down[1]).abs() < 0.5, "stacked: {up:?} {down:?}");
        harness.click_label("Increase Blur");
        harness.run_steps(2);
        assert_eq!(blur(&harness), before + 1);
        harness.click_label("Decrease Blur");
        harness.run_steps(2);
        assert_eq!(blur(&harness), before);
    }

    struct MenuRoot {
        id: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
    }

    impl View for MenuRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let path = Path::macro_(self.id);
            let outcome = cx.menu_row(&path, "Farm", false, sqyre_domain::EntityKind::Macro);
            if outcome.clicked {
                cx.intent(Intent::Select(path));
            }
        }
    }

    struct MenuApp {
        id: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
        intents: Vec<Intent>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for MenuApp {
        type Root<'a> = MenuRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: MenuRoot { id: self.id },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn row_menu_opens_on_secondary_click_and_picks_a_command() {
        let mut harness = Harness::new(MenuApp {
            id: sqyre_domain::EntityId::new(),
            intents: Vec::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(1);
        assert!(harness.has_label("Farm"), "the row renders");
        assert!(!harness.has_label("Delete"), "the menu starts closed");
        // Shift+F10 on the focused row opens it beside the row.
        harness.inner.get_by_label("Farm").focus();
        harness.inner.run_steps(1);
        assert!(
            harness.inner.get_by_label("Farm").is_focused(),
            "the row holds focus for Shift+F10"
        );
        harness.inner.input_mut().events.push(egui::Event::Key {
            key: egui::Key::F10,
            physical_key: Some(egui::Key::F10),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        });
        // egui 0.38 menus size invisibly on their first frame.
        harness.run_steps(2);
        assert!(harness.has_label("Delete"), "Shift+F10 opens the menu");
        harness.click_label("Duplicate");
        harness.run_steps(1);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Run(_, Command::Duplicate))),
            "the keyboard-opened pick lands: {:?}",
            harness.state().intents
        );
        harness.secondary_click_label("Farm");
        harness.run_steps(2);
        assert!(harness.has_label("Duplicate"), "the menu opens on the row");
        assert!(harness.has_label("Delete"));
        harness.click_label("Delete");
        harness.run_steps(1);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Run(_, Command::Delete))),
            "the pick emits its command: {:?}",
            harness.state().intents
        );
    }

    struct StripRoot {
        dirty: bool,
    }

    impl View for StripRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.update_strip(&Path::root(), "action", self.dirty);
        }
    }

    struct StripApp {
        dirty: bool,
        intents: Vec<Intent>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for StripApp {
        type Root<'a> = StripRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: StripRoot { dirty: self.dirty },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    #[test]
    fn update_strip_saves_only_while_dirty_and_names_its_target() {
        let mut harness = Harness::new(StripApp {
            dirty: false,
            intents: Vec::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(1);
        assert!(harness.has_label("Save action"), "strip renders named");
        harness.click_label("Save action");
        harness.run_steps(1);
        assert!(
            harness.state().intents.is_empty(),
            "a clean draft's Save does nothing"
        );
        harness.state_mut().dirty = true;
        harness.run_steps(1);
        harness.click_label("Save action");
        harness.run_steps(1);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Run(_, Command::Save))),
            "a dirty draft saves: {:?}",
            harness.state().intents
        );
    }

    struct MarkRoot<'a> {
        mark: Option<crate::ProblemMark>,
        text: &'a mut String,
    }

    impl View for MarkRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mark = self.mark.as_ref();
            cx.marked_row(mark, |cx| cx.selectable_row(&"Long row ".repeat(40), false));
            let theme = cx.theme();
            crate::widgets::form_pair_frame(cx.ui(), theme, mark, |ui| {
                crate::widgets::singleline_bounded_frameless(ui, "Entry", self.text, 0.0)
            });
        }
    }

    struct MarkApp {
        mark: Option<crate::ProblemMark>,
        text: String,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for MarkApp {
        type Root<'a> = MarkRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: MarkRoot {
                    mark: self.mark.clone(),
                    text: &mut self.text,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A mark stands after a row and after a field, in the same row
    /// and inside the window; one that appears while the field is
    /// typed in leaves it the keyboard.
    #[test]
    fn a_problem_mark_stands_beside_its_row_and_field_and_keeps_focus() {
        let mut harness = Harness::with_size(
            MarkApp {
                mark: None,
                text: String::new(),
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            },
            [240.0, 200.0],
        );
        harness.run_steps(2);
        harness.focus_label("Entry");
        harness.run_steps(2);
        assert!(harness.label_is_focused("Entry"));
        for (mark, text) in [
            (crate::ProblemMark::warning("careful"), "Warning: careful"),
            (crate::ProblemMark::error("bad blur"), "Error: bad blur"),
        ] {
            harness.state_mut().mark = Some(mark);
            harness.run_steps(2);
            assert!(harness.label_is_focused("Entry"), "{text} took the focus");
            let entry = harness.label_rect("Entry").expect("the field");
            let row = harness.rects_containing("Long row")[0];
            let marks = harness.label_rects(text);
            assert_eq!(marks.len(), 2, "one for the row, one for the field");
            for (mark, beside) in marks.iter().zip([row, entry]) {
                assert!(mark[0] >= beside[2], "{mark:?} is after {beside:?}");
                assert!(mark[2] <= 240.0, "{mark:?} is in the window");
                let centre = (mark[1] + mark[3]) / 2.0;
                let middle = (beside[1] + beside[3]) / 2.0;
                assert!((centre - middle).abs() < 1.5, "{mark:?} beside {beside:?}");
            }
        }
    }

    struct PopRoot<'a> {
        newest: u64,
        seen: &'a mut u64,
    }

    impl View for PopRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.show_problem_once(self.newest, self.seen, "Boom");
            cx.text("Status");
        }
    }

    struct PopApp {
        newest: u64,
        seen: u64,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for PopApp {
        type Root<'a> = PopRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: PopRoot {
                    newest: self.newest,
                    seen: &mut self.seen,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A new problem pops its tooltip once (I17): the frame it
    /// appears, and not the next, and the watermark moves with it.
    #[test]
    fn problem_pops_once_when_it_is_new() {
        let mut harness = Harness::new(PopApp {
            newest: 0,
            seen: 0,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(1);
        assert!(!harness.has_label("Boom"), "nothing to pop yet");
        harness.state_mut().newest = 1;
        // egui 0.38 popups size invisibly on their first frame; the
        // pop is visible on the next.
        harness.run_steps(2);
        assert!(harness.has_label("Boom"), "the new problem pops");
        assert_eq!(harness.state().seen, 1, "the watermark moved");
        harness.run_steps(1);
        assert!(
            !harness.has_label("Boom"),
            "it popped once, not every frame"
        );
    }

    fn png_bytes(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut bytes = Vec::new();
        let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
        use image::ImageEncoder;
        encoder
            .write_image(rgba, w, h, image::ExtendedColorType::Rgba8)
            .expect("encode test png");
        bytes
    }

    struct MaskApp {
        mask: sqyre_domain::Mask,
        has_image: bool,
        image_bytes: Option<Vec<u8>>,
        preview_bytes: Option<Vec<u8>>,
        zoom: crate::ImageViewState,
        scrim: crate::MaskScrimState,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for MaskApp {
        type Root<'a> = crate::MaskEditor<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: crate::MaskEditor {
                    mask: &mut self.mask,
                    has_image: self.has_image,
                    image_bytes: self.image_bytes.as_deref(),
                    preview_bytes: self.preview_bytes.as_deref(),
                    zoom: &mut self.zoom,
                    scrim_state: &mut self.scrim,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    fn mask_app(has_image: bool) -> MaskApp {
        let png = png_bytes(16, 16, &vec![200u8; 16 * 16 * 4]);
        MaskApp {
            mask: sqyre_domain::Mask::default(),
            has_image,
            image_bytes: has_image.then(|| png.clone()),
            preview_bytes: Some(png),
            zoom: crate::ImageViewState::default(),
            scrim: Default::default(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        }
    }

    #[test]
    fn mask_editor_without_image_shows_geometry_and_preview() {
        let mut harness = Harness::new(mask_app(false));
        harness.run_steps(2);
        assert!(
            !harness.rects_containing("Inverse").is_empty(),
            "shape fields render"
        );
        assert_eq!(
            label_node_count(&harness, "Centre x"),
            1,
            "geometry fields render"
        );
        audit_shot(&mut harness, "mask-editor");
    }

    #[test]
    fn mask_editor_with_image_hides_geometry_but_keeps_inverse() {
        let mut harness = Harness::new(mask_app(true));
        harness.run_steps(2);
        assert!(
            harness.rects_containing("Centre x").is_empty(),
            "geometry is hidden while the image is the mask"
        );
        assert!(
            !harness.rects_containing("Inverse").is_empty(),
            "inverse still edits"
        );
        assert!(harness.has_label_contains("kept but not used"));
    }

    struct ImageViewRoot<'a> {
        bytes: &'a [u8],
        state: &'a mut crate::ImageViewState,
    }

    impl View for ImageViewRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (ui, _view_cx, _intents, theme, _place, textures) = cx.parts();
            crate::widgets::image_view::image_view(
                ui,
                textures,
                self.state,
                self.bytes,
                egui::vec2(200.0, 150.0),
                "Preview",
                theme,
            );
        }
    }

    struct ImageViewApp {
        bytes: Vec<u8>,
        state: crate::ImageViewState,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for ImageViewApp {
        type Root<'a> = ImageViewRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: ImageViewRoot {
                    bytes: &self.bytes,
                    state: &mut self.state,
                },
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
    fn image_view_renders_its_alt_name() {
        let png = png_bytes(32, 32, &vec![120u8; 32 * 32 * 4]);
        let mut harness = Harness::new(ImageViewApp {
            bytes: png,
            state: crate::ImageViewState::default(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(1);
        assert!(harness.has_label("Preview"), "the preview renders named");
        // Wheel zoom itself is unit-tested against a raw context in
        // image_view.rs (the harness input plumbing does not carry
        // a synthetic wheel through); here the widget renders.
        audit_shot(&mut harness, "image-view");
    }

    struct MatchCheckApp {
        map: sqyre_domain::MatchMap,
        hits: Vec<sqyre_ports::Hit>,
        underlay: sqyre_ports::ImageBuf,
        zoom: crate::ImageViewState,
        state: crate::MatchCheckState,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for MatchCheckApp {
        type Root<'a> = crate::MatchCheckView<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: crate::MatchCheckView {
                    map: &self.map,
                    hits: &self.hits,
                    template_size: (4, 4),
                    scoring: crate::Scoring {
                        method: sqyre_domain::MatchMethod::CcoeffNormed,
                        tolerance: 0.9,
                    },
                    stamp: crate::HeatmapStampMap::display_space(8, 8),
                    underlay: Some(&self.underlay),
                    zoom: &mut self.zoom,
                    state: &mut self.state,
                },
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
    fn match_check_preview_shows_legend_and_hover() {
        let mut scores = vec![0.1f32; 64];
        scores[3 * 8 + 3] = 0.99;
        let mut harness = Harness::new(MatchCheckApp {
            map: sqyre_domain::MatchMap {
                width: 8,
                height: 8,
                scores,
            },
            hits: vec![sqyre_ports::Hit {
                x: 3,
                y: 3,
                score: 0.99,
            }],
            underlay: sqyre_ports::ImageBuf::new(8, 8, vec![180u8; 8 * 8 * 3]).expect("image"),
            zoom: crate::ImageViewState::default(),
            state: Default::default(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(2);
        assert!(
            harness.has_label("Match check"),
            "the preview renders named"
        );
        assert!(
            harness.has_label_contains("Best 99.0%"),
            "the legend shows the best match"
        );
        let rect = harness.label_rect("Match check").expect("preview box");
        let centre = egui::pos2((rect[0] + rect[2]) * 0.5, (rect[1] + rect[3]) * 0.5);
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(centre));
        harness.run_steps(1);
        let hover = harness.state().state.hover().expect("hover probes a score");
        assert!(hover.passes, "the centre pools the passing peak");
        audit_shot(&mut harness, "match-check");
    }

    /// Canvas-point for recorded `(x, y)` inside a labelled canvas
    /// rect (the same fit the widget paints).
    fn canvas_point(rect: [f32; 4], monitor: (u32, u32), x: i32, y: i32) -> egui::Pos2 {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        let scale = crate::widgets::image_view::fit_scale(monitor.0 as f32, monitor.1 as f32, w, h);
        let ox = rect[0] + (w - monitor.0 as f32 * scale) * 0.5;
        let oy = rect[1] + (h - monitor.1 as f32 * scale) * 0.5;
        egui::pos2(ox + x as f32 * scale, oy + y as f32 * scale)
    }

    fn pointer_drag<A: App>(harness: &mut Harness<A>, from: egui::Pos2, to: egui::Pos2) {
        // Press, move and release land in separate frames, as a
        // real drag's do (egui only reports drag_started across them).
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(from));
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerButton {
                pos: from,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
        harness.run_steps(1);
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(to));
        harness.run_steps(1);
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerButton {
                pos: to,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            });
        harness.run_steps(1);
    }

    struct SearchAreaApp {
        area: sqyre_domain::SearchArea,
        monitor_size: (u32, u32),
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for SearchAreaApp {
        type Root<'a> = crate::SearchAreaEditor<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: crate::SearchAreaEditor {
                    area: &mut self.area,
                    monitor_size: self.monitor_size,
                    scale: 1.0,
                    image: None,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The editor of an area on a monitor of `monitor_size`, and where
    /// its canvas is.
    fn area_harness(
        (left, top, right, bottom): (i64, i64, i64, i64),
        monitor_size: (u32, u32),
    ) -> (Harness<SearchAreaApp>, [f32; 4]) {
        use sqyre_domain::ScalarValue;
        let mut harness = Harness::new(SearchAreaApp {
            area: sqyre_domain::SearchArea {
                left_x: ScalarValue::Int(left),
                top_y: ScalarValue::Int(top),
                right_x: ScalarValue::Int(right),
                bottom_y: ScalarValue::Int(bottom),
                ..Default::default()
            },
            monitor_size,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(1);
        let rect = harness.label_rect("Search area").expect("canvas renders");
        (harness, rect)
    }

    /// A look at a monitor whose colours tell where on it a pixel is.
    fn patterned_look((width, height): (u32, u32)) -> crate::MonitorLook {
        let pixel = |x: u32, y: u32| {
            let lit = (x / 80 + y / 80).is_multiple_of(2);
            let blue = if lit { 160 } else { 60 };
            [(x * 200 / width) as u8, (y * 200 / height) as u8, blue]
        };
        let rows = (0..height).flat_map(|y| (0..width).flat_map(move |x| pixel(x, y)));
        let image = sqyre_ports::ImageBuf::new(width, height, rows.collect::<Vec<u8>>());
        crate::MonitorLook {
            picture: Some(crate::MonitorPicture {
                id: 1,
                image: image.expect("its size"),
                scale: 1.0,
            }),
            error: None,
        }
    }

    /// The outlines drawn in the accent colour in the last frame.
    fn accent_outlines<A: App>(harness: &Harness<A>) -> Vec<egui::epaint::RectShape> {
        let accent = crate::shell::to_egui_color(Theme::brand().palette().accent);
        let shapes = harness.inner.output().shapes.iter();
        shapes
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) if rect.stroke.color == accent => Some(rect.clone()),
                _ => None,
            })
            .collect()
    }

    /// The box is a hairline around the area alone, over the screen
    /// around it; the view stands still while the box is dragged and
    /// follows it afterwards (data-editor-forms.md).
    #[test]
    fn a_search_area_is_shown_close_up_and_holds_still_in_a_drag() {
        use sqyre_domain::ScalarValue;
        let monitor = (1920, 1080);
        let (mut harness, _) = area_harness((800, 400, 1200, 600), monitor);
        let first = sqyre_domain::MonitorSlot::FIRST;
        let looks = vec![(first, patterned_look(monitor))];
        harness.state().cx.set_monitor_looks(looks);
        harness.run_steps(2);
        let canvas = harness.label_rect("Search area").expect("canvas renders");
        // A quarter of 400 on either side, and at least 320 down.
        let shown = (600, 320);
        let at = |x: i32, y: i32| canvas_point(canvas, shown, x - 700, y - 340);
        let outline = |harness: &Harness<SearchAreaApp>| {
            let outlines = accent_outlines(harness);
            let [outline] = outlines.as_slice() else {
                panic!("one box, got {}", outlines.len());
            };
            assert_eq!(outline.stroke.width, sqyre_theme::Line::Hairline.width());
            outline.rect
        };
        let near = |a: egui::Rect, b: egui::Rect| {
            assert!(
                a.min.distance(b.min) < 1.0 && a.max.distance(b.max) < 1.0,
                "{a:?} {b:?}"
            );
        };
        let start = egui::Rect::from_two_pos(at(800, 400), at(1200, 600));
        near(outline(&harness), start);
        audit_shot(&mut harness, "search-area-close-up");

        let event = |harness: &mut Harness<SearchAreaApp>, event: egui::Event| {
            harness.inner.input_mut().events.push(event);
            harness.run_steps(1);
        };
        let press = |pressed: bool, pos: egui::Pos2| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (from, to) = (at(1000, 500), at(1050, 500));
        event(&mut harness, egui::Event::PointerMoved(from));
        event(&mut harness, press(true, from));
        event(&mut harness, egui::Event::PointerMoved(to));
        assert_eq!(harness.state().area.left_x, ScalarValue::Int(850));
        harness.run_steps(1);
        let moved = egui::Rect::from_two_pos(at(850, 400), at(1250, 600));
        near(outline(&harness), moved);
        event(&mut harness, press(false, to));
        harness.run_steps(1);
        near(outline(&harness), start);
    }

    /// A drag that starts beside the box moves nothing, even after one
    /// that did.
    #[test]
    fn a_drag_from_beside_the_search_area_moves_nothing() {
        let (mut harness, _) = area_harness((20, 20, 80, 80), (200, 100));
        let canvas = harness.label_rect("Search area").expect("canvas renders");
        let at = |x: i32, y: i32| canvas_point(canvas, (200, 100), x, y);
        pointer_drag(&mut harness, at(50, 50), at(60, 50));
        let moved = harness.state().area.clone();
        pointer_drag(&mut harness, at(150, 50), at(170, 70));
        assert_eq!(harness.state().area, moved);
    }

    #[test]
    fn search_area_canvas_drags_the_rect() {
        use sqyre_domain::ScalarValue;
        let (mut harness, rect) = area_harness((20, 20, 80, 80), (200, 100));
        let from = canvas_point(rect, (200, 100), 50, 50);
        let to = canvas_point(rect, (200, 100), 60, 50);
        pointer_drag(&mut harness, from, to);
        let area = &harness.state().area;
        assert_eq!(area.left_x, ScalarValue::Int(30), "body drag moved right");
        assert_eq!(area.right_x, ScalarValue::Int(90));
        assert_eq!(area.top_y, ScalarValue::Int(20), "no vertical move");
        audit_shot(&mut harness, "search-area-editor");
    }

    struct PointApp {
        point: sqyre_domain::Point,
        monitor_size: (u32, u32),
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for PointApp {
        type Root<'a> = crate::PointEditor<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: crate::PointEditor {
                    point: &mut self.point,
                    monitor_size: self.monitor_size,
                    scale: 1.0,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// The editor of the point `(x, y)` on a monitor of
    /// `monitor_size`, and where its canvas is.
    fn point_harness(
        (x, y): (i64, i64),
        monitor_size: (u32, u32),
    ) -> (Harness<PointApp>, [f32; 4]) {
        use sqyre_domain::ScalarValue;
        let app = PointApp {
            point: sqyre_domain::Point {
                x: ScalarValue::Int(x),
                y: ScalarValue::Int(y),
                ..Default::default()
            },
            monitor_size,
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        };
        let looks = vec![(
            sqyre_domain::MonitorSlot::FIRST,
            patterned_look(monitor_size),
        )];
        app.cx.set_monitor_looks(looks);
        let mut harness = Harness::new(app);
        harness.run_steps(1);
        let rect = harness.label_rect("Point").expect("canvas renders");
        (harness, rect)
    }

    /// A point is shown close up over the screen, and a place clicked
    /// there is the pixel seen under the pointer (data-editor-forms.md).
    #[test]
    fn a_point_is_placed_on_the_screen_shown_close_up() {
        use sqyre_domain::ScalarValue;
        let (mut harness, rect) = point_harness((1000, 500), (1920, 1080));
        audit_shot(&mut harness, "point-close-up");
        let screens = |harness: &Harness<PointApp>| {
            let shapes = harness.inner.output().shapes.iter();
            shapes
                .filter_map(|clipped| match &clipped.shape {
                    egui::Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        // 320 pixels each way around it: 840..1160 by 340..660.
        let at = |x: i32, y: i32| canvas_point(rect, (320, 320), x - 840, y - 340);
        let whole = egui::Rect::from_two_pos(at(0, 0), at(1920, 1080));
        let lies =
            |a: &egui::Rect| a.min.distance(whole.min) < 1.0 && a.max.distance(whole.max) < 1.0;
        assert!(
            screens(&harness).iter().any(lies),
            "the screen lies under it"
        );
        pointer_drag(&mut harness, at(1100, 400), at(1100, 400));
        let point = &harness.state().point;
        assert_eq!(point.x, ScalarValue::Int(1100));
        assert_eq!(point.y, ScalarValue::Int(400));
    }

    /// The view stands still while a point is dragged.
    #[test]
    fn a_dragged_point_follows_the_pointer() {
        use sqyre_domain::ScalarValue;
        let (mut harness, rect) = point_harness((1000, 500), (1920, 1080));
        let at = |x: i32, y: i32| canvas_point(rect, (320, 320), x - 840, y - 340);
        let press = |pressed: bool, pos: egui::Pos2| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let events = [
            egui::Event::PointerMoved(at(1000, 500)),
            press(true, at(1000, 500)),
            egui::Event::PointerMoved(at(1050, 520)),
            egui::Event::PointerMoved(at(1100, 540)),
            egui::Event::PointerMoved(at(1150, 560)),
            press(false, at(1150, 560)),
        ];
        for event in events {
            harness.inner.input_mut().events.push(event);
            harness.run_steps(1);
        }
        let point = &harness.state().point;
        assert_eq!(point.x, ScalarValue::Int(1150));
        assert_eq!(point.y, ScalarValue::Int(560));
    }

    #[test]
    fn point_canvas_click_places_the_point() {
        use sqyre_domain::ScalarValue;
        let (mut harness, rect) = point_harness((0, 0), (200, 100));
        let at = canvas_point(rect, (200, 100), 60, 30);
        pointer_drag(&mut harness, at, at);
        let point = &harness.state().point;
        assert_eq!(point.x, ScalarValue::Int(60));
        assert_eq!(point.y, ScalarValue::Int(30));
    }

    /// The walk's cell canvas: a ForEachCell cells reference over a
    /// known grid drags a cell rectangle into the draft.
    #[test]
    fn walk_cells_canvas_drags_a_selection() {
        use sqyre_domain::{
            kind, ActionKind, ActionType, AreaTarget, CellSelection, CoordRef, EntityName,
            EntityRef,
        };

        let mut kind_value = ActionKind::blank(ActionType::ForEachCell);
        if let ActionKind::ForEachCell(f) = &mut kind_value {
            f.cells = CoordRef::Entity(AreaTarget {
                area: EntityRef::new("Game", "Grid"),
                cells: Some(CellSelection::from_range(1, 1, 1, 1)),
            });
        }
        let mut app = FormApp::new(kind_value);
        let mut geometries = crate::CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            crate::AreaGeometry {
                monitor: sqyre_domain::MonitorSlot::FIRST,
                monitor_size: (200, 100),
                scale: 1.0,
                rect: (0, 0, 80, 60),
                grid: (3, 4),
                image: None,
            },
        );
        app.cx = crate::view::FrameCx::with_geometries(
            std::sync::Arc::new(Services::unavailable()),
            std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
            std::sync::Arc::new(RefOptions::default()),
            std::sync::Arc::new(geometries),
        );
        let mut harness = Harness::new(app);
        harness.run_steps(2);
        // The canvas carries its own accessible name, distinct
        // from the field's label and the grid control.
        let rect = harness
            .label_rects("Cell selection canvas")
            .into_iter()
            .max_by(|a, b| {
                ((a[2] - a[0]) * (a[3] - a[1])).total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
            })
            .expect("cell canvas renders");
        let from = canvas_point(rect, (200, 100), 10, 10);
        let to = canvas_point(rect, (200, 100), 50, 30);
        pointer_drag(&mut harness, from, to);
        let selected = match &harness.state().value {
            ActionKind::ForEachCell(f) => match &f.cells {
                CoordRef::Entity(target) => target.cells.as_ref().map(|c| c.len()),
                _ => None,
            },
            _ => None,
        };
        assert_eq!(selected, Some(6), "drag unioned rows 1-2, cols 1-3");
        audit_shot(&mut harness, "cells-canvas");
    }

    /// A ForEachCell form over Game~Grid (3x4 at 200x100) with the
    /// given cells selected (`None` = the whole area), plus the
    /// canvas rect when the picker is open.
    fn cells_harness(
        initial: Option<sqyre_domain::CellSelection>,
    ) -> (Harness<FormApp<sqyre_domain::ActionKind>>, Option<[f32; 4]>) {
        use sqyre_domain::{
            kind, ActionKind, ActionType, AreaTarget, CoordRef, EntityName, EntityRef,
        };
        let mut kind_value = ActionKind::blank(ActionType::ForEachCell);
        if let ActionKind::ForEachCell(f) = &mut kind_value {
            f.cells = CoordRef::Entity(AreaTarget {
                area: EntityRef::new("Game", "Grid"),
                cells: initial,
            });
        }
        let mut app = FormApp::new(kind_value);
        let mut geometries = crate::CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            crate::AreaGeometry {
                monitor: sqyre_domain::MonitorSlot::FIRST,
                monitor_size: (200, 100),
                scale: 1.0,
                rect: (0, 0, 80, 60),
                grid: (3, 4),
                image: None,
            },
        );
        app.cx = crate::view::FrameCx::with_geometries(
            std::sync::Arc::new(Services::unavailable()),
            std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
            std::sync::Arc::new(RefOptions::default()),
            std::sync::Arc::new(geometries),
        );
        let mut harness = Harness::new(app);
        harness.run_steps(2);
        let rect = harness
            .label_rects("Cell selection canvas")
            .into_iter()
            .max_by(|a, b| {
                ((a[2] - a[0]) * (a[3] - a[1])).total_cmp(&((b[2] - b[0]) * (b[3] - b[1])))
            });
        (harness, rect)
    }

    /// Press `button` at the first point, move through the rest in
    /// separate frames, and release at the last.
    fn cell_pointer_drag<A: App>(
        harness: &mut Harness<A>,
        path: &[egui::Pos2],
        button: egui::PointerButton,
    ) {
        let press = |pos: egui::Pos2, pressed: bool| egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness
            .inner
            .input_mut()
            .events
            .push(egui::Event::PointerMoved(path[0]));
        harness.inner.input_mut().events.push(press(path[0], true));
        harness.run_steps(1);
        for pos in &path[1..] {
            harness
                .inner
                .input_mut()
                .events
                .push(egui::Event::PointerMoved(*pos));
            harness.run_steps(1);
        }
        harness
            .inner
            .input_mut()
            .events
            .push(press(*path.last().expect("path"), false));
        harness.run_steps(1);
    }

    fn selected_cells(
        harness: &Harness<FormApp<sqyre_domain::ActionKind>>,
    ) -> sqyre_domain::CellSelection {
        use sqyre_domain::{ActionKind, CoordRef};
        match &harness.state().value {
            ActionKind::ForEachCell(f) => match &f.cells {
                CoordRef::Entity(target) => target.cells.clone().unwrap_or_default(),
                _ => sqyre_domain::CellSelection::default(),
            },
            _ => sqyre_domain::CellSelection::default(),
        }
    }

    /// Right-drag subtracts its rectangle from the selection and
    /// right-click removes one cell (data-editor-forms.md).
    #[test]
    fn cell_canvas_right_drag_subtracts_and_right_click_removes() {
        use sqyre_domain::CellSelection;
        let (mut harness, rect) = cells_harness(Some(CellSelection::from_range(1, 1, 3, 4)));
        let rect = rect.expect("cell canvas renders");
        cell_pointer_drag(
            &mut harness,
            &[
                canvas_point(rect, (200, 100), 10, 10),
                canvas_point(rect, (200, 100), 50, 30),
            ],
            egui::PointerButton::Secondary,
        );
        let selected = selected_cells(&harness);
        assert_eq!(selected.len(), 6, "the drag subtracted rows 1-2, cols 1-3");
        assert!(!selected.contains(1, 1), "the dragged corner is removed");
        assert!(
            !selected.contains(2, 3),
            "the dragged far corner is removed"
        );
        assert!(selected.contains(3, 4), "cells outside the drag stay");
        cell_pointer_drag(
            &mut harness,
            &[canvas_point(rect, (200, 100), 70, 50)],
            egui::PointerButton::Secondary,
        );
        let selected = selected_cells(&harness);
        assert_eq!(selected.len(), 5, "right-click removed one more cell");
        assert!(!selected.contains(3, 4), "the clicked cell is removed");
        assert!(selected.contains(3, 3), "its neighbour stays");
    }

    /// Left-click adds its cell to the selection, keeping the rest
    /// (data-editor-forms.md).
    #[test]
    fn cell_canvas_left_click_adds_its_cell() {
        use sqyre_domain::CellSelection;
        let (mut harness, rect) = cells_harness(Some(CellSelection::from_range(1, 1, 1, 1)));
        let rect = rect.expect("cell canvas renders");
        cell_pointer_drag(
            &mut harness,
            &[canvas_point(rect, (200, 100), 50, 30)],
            egui::PointerButton::Primary,
        );
        let selected = selected_cells(&harness);
        assert!(selected.contains(1, 1), "the selected cell stays");
        assert!(selected.contains(2, 3), "the clicked cell was added");
        assert_eq!(selected.len(), 2, "exactly one cell was added");
    }

    /// Cells the grid does not have (it was made smaller since) are not
    /// drawn beside the search area, and that is said.
    #[test]
    fn cells_outside_the_grid_are_not_drawn() {
        use sqyre_domain::CellSelection;
        let (harness, rect) = cells_harness(Some(CellSelection::from_range(1, 1, 1, 10)));
        let rect = rect.expect("cell canvas renders");
        let at = |x: i32, y: i32| canvas_point(rect, (200, 100), x, y);
        let area = egui::Rect::from_two_pos(at(0, 0), at(80, 60)).expand(0.5);
        let outlines = accent_outlines(&harness);
        assert_eq!(outlines.len(), 5, "the area and its row of four cells");
        for outline in outlines {
            assert!(area.contains_rect(outline.rect), "{:?}", outline.rect);
            assert_eq!(outline.stroke.width, sqyre_theme::Line::Hairline.width());
        }
        let said = "Some selected cells are outside this search area's 3 × 4 grid";
        assert!(harness.has_label(said));
    }

    /// A cell drag that starts beside the grid selects nothing and
    /// keeps what was selected.
    #[test]
    fn a_drag_from_beside_the_grid_keeps_the_selection() {
        use sqyre_domain::CellSelection;
        let kept = CellSelection::from_range(3, 4, 3, 4);
        let (mut harness, rect) = cells_harness(Some(kept.clone()));
        let rect = rect.expect("cell canvas renders");
        let at = |x: i32, y: i32| canvas_point(rect, (200, 100), x, y);
        cell_pointer_drag(
            &mut harness,
            &[at(150, 80), at(50, 30)],
            egui::PointerButton::Primary,
        );
        assert_eq!(selected_cells(&harness), kept);
    }

    /// A drag previews from the selection at pointer-down, so
    /// shrinking the rectangle drops only the preview's cells
    /// (data-editor-forms.md).
    #[test]
    fn cell_canvas_shrinking_a_drag_drops_only_its_preview() {
        use sqyre_domain::CellSelection;
        let (mut harness, rect) = cells_harness(Some(CellSelection::from_range(3, 4, 3, 4)));
        let rect = rect.expect("cell canvas renders");
        cell_pointer_drag(
            &mut harness,
            &[
                canvas_point(rect, (200, 100), 10, 10),
                canvas_point(rect, (200, 100), 50, 30),
                canvas_point(rect, (200, 100), 10, 10),
            ],
            egui::PointerButton::Primary,
        );
        let selected = selected_cells(&harness);
        assert!(selected.contains(1, 1), "the shrunk-to cell is selected");
        assert!(
            !selected.contains(2, 3),
            "the cell the preview grew to is dropped again"
        );
        assert!(
            selected.contains(3, 4),
            "the pre-existing selection outside the drag survives"
        );
    }

    /// The grid control (data-editor-forms.md): a whole-area
    /// reference shows it without a canvas; clicking it opens
    /// the cell picker on the whole grid, and clicking again
    /// returns the reference to the whole area.
    #[test]
    fn grid_control_opens_and_closes_the_cell_picker() {
        use sqyre_domain::{ActionKind, CoordRef};
        let (mut harness, rect) = cells_harness(None);
        assert!(rect.is_none(), "no canvas while the reference is whole");
        assert!(harness.has_label("Cells grid"), "the grid control shows");
        harness.click_label("Cells grid");
        harness.run_steps(2);
        let selected = selected_cells(&harness);
        assert_eq!(
            selected.len(),
            12,
            "opening the picker selects the whole 3x4 grid: {selected:?}"
        );
        harness.click_label("Cells grid");
        harness.run_steps(2);
        match &harness.state().value {
            ActionKind::ForEachCell(f) => match &f.cells {
                CoordRef::Entity(target) => {
                    assert!(target.cells.is_none(), "closing returns to the whole area");
                }
                other => panic!("expected an entity reference, got {other:?}"),
            },
            other => panic!("expected ForEachCell, got {other:?}"),
        }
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
        audit_shot(&mut harness, "tooltip-surface");

        // A tooltip never pins (surfaces.md): clicking the anchor does
        // not latch it open once the pointer leaves.
        harness.click_label("Hover me");
        harness.run();
        harness.inner.get_by_label("Elsewhere").hover();
        harness.run();
        assert!(
            !harness.has_label("Tip text"),
            "clicking the anchor does not pin its tooltip"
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
            let mut text = String::from("value");
            cx.text_edit(self.0, "", &mut text, 0, |_, _| {});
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
                    list: LeafList("Tags"),
                    form: LeafList("Value"),
                    center: LeafList("Text"),
                },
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
        assert!(harness.has_label("Value"));
        if crate::env::audit_requested() {
            let kept =
                std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/audit");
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
                    center: LeafList("Text"),
                    form: LeafList("Value"),
                    list: LeafList("Tags"),
                },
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
        let list = harness
            .label_rects("Tags")
            .first()
            .copied()
            .expect("left panel label");
        let centre = harness
            .label_rects("Text")
            .first()
            .copied()
            .expect("centre panel label");
        let form = harness
            .label_rects("Value")
            .first()
            .copied()
            .expect("right panel label");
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

    struct SlashRoot<'a> {
        name: &'a mut String,
        query: &'a mut String,
        sort: &'a mut crate::SortDir,
    }

    impl View for SlashRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text_edit("Name", "", self.name, 0, |_, _| {});
            cx.icon_button(crate::ButtonIcon::Glyph(crate::glyph::PLUS), "Other");
            cx.search_row("things", None, self.query, Some(self.sort), None);
        }
    }

    struct SlashApp {
        name: String,
        query: String,
        sort: crate::SortDir,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl SlashApp {
        fn new() -> Self {
            Self {
                name: String::new(),
                query: String::new(),
                sort: crate::SortDir::default(),
                jobs: Jobs::new(),
                cx: crate::view::FrameCx::new(
                    std::sync::Arc::new(Services::unavailable()),
                    std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                    std::sync::Arc::new(RefOptions::default()),
                ),
            }
        }
    }

    impl App for SlashApp {
        type Root<'a> = SlashRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: SlashRoot {
                    name: &mut self.name,
                    query: &mut self.query,
                    sort: &mut self.sort,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// `/` focuses the search, unless another field holds focus
    /// (surfaces.md).
    #[test]
    fn slash_focuses_the_search_unless_a_field_holds_focus() {
        let mut harness = Harness::new(SlashApp::new());
        harness.run_steps(2);
        assert!(!harness.label_is_focused("Search things"));
        harness.press_test_key(TestKey::Slash);
        harness.run_steps(2);
        assert!(
            harness.label_is_focused("Search things"),
            "`/` focused the search"
        );

        let mut harness = Harness::new(SlashApp::new());
        harness.run_steps(2);
        harness.inner.get_by_label("Other").focus();
        harness.run_steps(1);
        harness.press_test_key(TestKey::Slash);
        harness.run_steps(2);
        assert!(
            harness.label_is_focused("Search things"),
            "a focused button takes no text"
        );

        let mut harness = Harness::new(SlashApp::new());
        harness.run_steps(2);
        let name = (egui::accesskit::Role::TextInput, "Name");
        harness.inner.get_by_role_and_label(name.0, name.1).focus();
        harness.run_steps(1);
        harness.press_test_key(TestKey::Slash);
        harness.run_steps(2);
        assert!(
            harness
                .inner
                .get_by_role_and_label(name.0, name.1)
                .is_focused(),
            "the field keeps focus"
        );
        assert!(
            !harness.label_is_focused("Search things"),
            "the search does not take it"
        );
    }

    /// A form value with one rarely-needed field, for the walk's
    /// Advanced group (no shipped action type marks a field
    /// advanced today; the Settings types render theirs in the
    /// right panel instead).
    #[derive(Debug, Default, sqyre_domain::Fields)]
    struct AdvancedFixture {
        /// The common name.
        pub name: String,
        /// A rarely needed knob.
        #[field(advanced)]
        pub knob: String,
        /// Another common switch.
        pub enabled: bool,
    }

    impl sqyre_domain::Unused for AdvancedFixture {}

    /// Common fields come first; the rarely needed ones sit in one
    /// Advanced group, collapsed until opened, below them
    /// (layout.md).
    #[test]
    fn advanced_group_is_collapsed_until_opened_and_sits_last() {
        let mut harness = Harness::new(FormApp::new(AdvancedFixture::default()));
        harness.run_steps(2);
        assert!(
            label_node_count(&harness, "Name") > 0,
            "common field shows first"
        );
        assert!(
            label_node_count(&harness, "Enabled") > 0,
            "common field shows first"
        );
        assert!(
            label_node_count(&harness, "Knob") == 0,
            "the rarely needed field is collapsed away"
        );
        assert!(
            harness.has_label("Advanced"),
            "the Advanced group is headed"
        );
        let advanced_rect = harness
            .label_rect("Advanced")
            .expect("Advanced header renders");
        for label in ["Name", "Enabled"] {
            let rect = harness
                .label_rects(label)
                .into_iter()
                .min_by(|a, b| a[1].total_cmp(&b[1]))
                .expect("common label renders");
            assert!(
                rect[3] <= advanced_rect[1] + 1.0,
                "common field {label} sits above Advanced"
            );
        }
        harness.click_label("Advanced");
        harness.run_steps(2);
        assert!(
            label_node_count(&harness, "Knob") == 1,
            "opening Advanced shows the rarely needed field once"
        );
        let knob_rect = harness
            .label_rects("Knob")
            .into_iter()
            .min_by(|a, b| a[1].total_cmp(&b[1]))
            .expect("Knob renders after opening");
        assert!(
            knob_rect[1] >= advanced_rect[1],
            "the advanced field sits below its header"
        );
    }

    struct HeadingRoot;

    impl View for HeadingRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.section_heading("Attempts", Some(3), "Every try, in order", |cx| {
                if cx.icon_button(
                    crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::PLUS),
                    "New attempt",
                ) {
                    cx.intent(Intent::Run(Path::root(), Command::New));
                }
            });
            cx.group_heading("Details");
        }
    }

    struct HeadingApp {
        intents: Vec<Intent>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for HeadingApp {
        type Root<'a> = HeadingRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: HeadingRoot,
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A section heading carries its count, its help tooltip and
    /// its actions at the row's right end; a group heading is a
    /// bold small title (layout.md).
    #[test]
    fn section_heading_shows_count_help_and_actions() {
        let mut harness = Harness::new(HeadingApp {
            intents: Vec::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(harness.has_label("Attempts"), "the section title shows");
        assert!(harness.has_label("(3)"), "its count shows weak after it");
        assert!(harness.has_label("Details"), "the group title shows");
        let title = harness.label_rects("Attempts")[0];
        let action = harness.label_rects("New attempt")[0];
        assert!(
            action[0] > title[2],
            "its actions sit at the right end of the title row ({action:?} vs {title:?})"
        );
        assert!(
            !harness.has_label("Every try, in order"),
            "the help waits for hover"
        );
        harness.hover_label("Attempts");
        harness.run();
        assert!(
            harness.has_label("Every try, in order"),
            "hovering the title shows its help"
        );
        harness.click_label("New attempt");
        harness.run();
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|i| matches!(i, Intent::Run(_, Command::New))),
            "the heading action still dispatches: {:?}",
            harness.state().intents
        );
    }

    struct HintRoot<'a> {
        query: &'a mut String,
    }

    impl View for HintRoot<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (ui, _cx, _intents, theme, _place, _textures) = cx.parts();
            crate::widgets::list::search_field(ui, theme, "Search things", self.query);
        }
    }

    struct HintApp {
        query: String,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for HintApp {
        type Root<'a> = HintRoot<'a>;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: HintRoot {
                    query: &mut self.query,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A text field with a hint has the hint as its accessible
    /// name, empty or typed (surfaces.md).
    #[test]
    fn a_hinted_field_is_named_by_its_hint() {
        let mut harness = Harness::new(HintApp {
            query: String::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run();
        assert!(
            harness.has_label("Search things"),
            "the empty field is named by its hint"
        );
        assert_eq!(
            harness.value_of_label("Search things"),
            Some(String::new()),
            "and holds nothing yet"
        );
        harness.type_into_label("Search things", "abc");
        harness.run();
        assert_eq!(
            harness.value_of_label("Search things"),
            Some("abc".to_string()),
            "typed text lands in the field"
        );
        assert!(
            harness.has_label("Search things"),
            "the hint stays its accessible name once typed into"
        );
    }

    /// While the window hides for an armed capture, the shell
    /// shows no panels (but keeps framing); unhiding brings
    /// them back (`recording-input.md`).
    #[test]
    fn a_hidden_shell_shows_no_panels() {
        let mut harness = Harness::new(CounterApp::new());
        harness.run();
        assert!(harness.has_label("Press me"), "the panel shows");
        harness.state_mut().cx.set_hidden_for_recording(true);
        harness.run_steps(3);
        assert!(!harness.has_label("Press me"), "hidden: no panels show");
        harness.state_mut().cx.set_hidden_for_recording(false);
        harness.run_steps(2);
        assert!(harness.has_label("Press me"), "unhidden: panels return");
    }

    /// An icon-only button's tooltip says the words its glyph
    /// replaces, wherever the button appears (surfaces.md).
    #[test]
    fn icon_button_hover_tooltip_says_the_controls_own_words() {
        let mut harness = Harness::new(CounterApp::new());
        harness.run();
        let stop_before = label_node_count(&harness, "Stop here");
        let grid_before = label_node_count(&harness, "Grid icon");
        harness.hover_label("Stop here");
        harness.run();
        assert_eq!(
            label_node_count(&harness, "Stop here"),
            stop_before + 1,
            "hovering the glyph button shows its words"
        );
        harness.hover_label("Grid icon");
        harness.run();
        assert_eq!(
            label_node_count(&harness, "Grid icon"),
            grid_before + 1,
            "hovering the painted button shows its words"
        );
        assert_eq!(
            label_node_count(&harness, "Stop here"),
            stop_before,
            "the first button's tip does not follow the pointer"
        );
    }

    struct SelectedRowRoot {
        farm: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
        mine: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
    }

    impl View for SelectedRowRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            // The ids are only there to keep the fixture shaped like
            // a row list; the tabs are the self-painted controls
            // whose naming carries the selection.
            let _ = (self.farm, self.mine);
            cx.tab_button(
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::PLAY),
                "Farm",
                true,
            );
            cx.tab_button(
                crate::widgets::icon::ButtonIcon::Glyph(crate::widgets::icon::glyph::STOP),
                "Mine",
                false,
            );
        }
    }

    struct SelectedRowApp {
        farm: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
        mine: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
        jobs: Jobs,
        cx: crate::view::FrameCx,
    }

    impl App for SelectedRowApp {
        type Root<'a> = SelectedRowRoot;

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            Frame {
                root: SelectedRowRoot {
                    farm: self.farm,
                    mine: self.mine,
                },
                cx: &self.cx,
                theme: Theme::brand(),
            }
        }

        fn apply(&mut self, _intents: Vec<Intent>) {}

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    /// A row Sqyre paints itself carries its kind's role, its
    /// label, and whether it is selected (surfaces.md).
    #[test]
    fn self_painted_row_names_its_kind_label_and_selection() {
        let mut harness = Harness::new(SelectedRowApp {
            farm: sqyre_domain::EntityId::new(),
            mine: sqyre_domain::EntityId::new(),
            jobs: Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(Problems::new())),
                std::sync::Arc::new(RefOptions::default()),
            ),
        });
        harness.run_steps(2);
        use egui_kittest::kittest::NodeT as _;
        let farm_node = harness.inner.get_by_label("Farm").accesskit_node();
        let mine_node = harness.inner.get_by_label("Mine").accesskit_node();
        assert_eq!(
            farm_node.role(),
            mine_node.role(),
            "both rows name the same kind (role)"
        );
        // egui says a selected Button as its toggled property.
        assert_eq!(
            farm_node.toggled(),
            Some(egui::accesskit::Toggled::True),
            "the selected row says it is selected"
        );
        assert_eq!(
            mine_node.toggled(),
            Some(egui::accesskit::Toggled::False),
            "the other row says it is not"
        );
    }

    /// Type two tags into `value`'s tags field `label` a key at a
    /// time, the first ended by a comma and typed twice, then leave
    /// the field; the value as `spell` reads it, then again once
    /// the first tag's pill is clicked.
    fn typed_tags<T: sqyre_domain::Visit + 'static>(
        value: T,
        label: &str,
        spell: impl Fn(&T) -> Vec<String>,
    ) -> [Vec<String>; 2] {
        let mut harness = Harness::with_size(FormApp::new(value), [900.0, 1600.0]);
        harness.run_steps(3);
        for key in "+Big Farm,+Big Farm, -raid night".chars() {
            harness.type_into_text_box(label, &key.to_string());
            harness.run_steps(2);
        }
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(3);
        audit_shot(&mut harness, &format!("tags-{label}"));
        let typed = spell(&harness.state().value);
        harness.click_label("Remove +Big Farm");
        harness.run_steps(2);
        [typed, spell(&harness.state().value)]
    }

    /// Every field that holds tags takes several, with spaces in
    /// them, and shows each as a pill that removes it (`fields.md`).
    #[test]
    fn every_tags_field_takes_several_tags_as_pills() {
        use sqyre_domain::{ImageSearch, Item, ItemSortBy, MacroMeta, TagFilter, TagName};

        let tags = |tags: &[TagName]| -> Vec<String> {
            tags.iter().map(|tag| tag.as_str().to_string()).collect()
        };
        let want = [
            vec!["+Big Farm".to_string(), "-raid night".to_string()],
            vec!["-raid night".to_string()],
        ];
        let by_tags = ImageSearch {
            sort_by: ItemSortBy::Tags,
            ..Default::default()
        };
        assert_eq!(
            typed_tags(MacroMeta::default(), "Tags", |meta| tags(&meta.tags)),
            want,
            "macro tags"
        );
        assert_eq!(
            typed_tags(Item::default(), "Tags", |item| tags(&item.tags)),
            want,
            "item tags"
        );
        assert_eq!(
            typed_tags(by_tags, "Tag priority", |search| tags(&search.tag_priority)),
            want,
            "tag priority"
        );
        assert_eq!(
            typed_tags(ImageSearch::default(), "Tags", |search| {
                let filters = search.target_tags.iter();
                filters.map(TagFilter::as_str).map(String::from).collect()
            }),
            want,
            "tag filters"
        );
    }

    /// A keys field's pairs, add picker and record share one
    /// vertical centre (`fields.md`).
    #[test]
    fn hotkey_keys_share_one_centre() {
        let meta = sqyre_domain::MacroMeta {
            hotkey: vec![
                sqyre_domain::Key::Ctrl,
                sqyre_domain::Key::Shift,
                sqyre_domain::Key::A,
            ],
            ..Default::default()
        };
        let mut harness = Harness::with_size(FormApp::new(meta), [900.0, 500.0]);
        harness.run_steps(3);
        let centre = |label: &str| {
            let rect = harness
                .label_rect(label)
                .unwrap_or_else(|| panic!("{label} renders"));
            (rect[1] + rect[3]) / 2.0
        };
        let first = centre("Remove Hotkey 1");
        for label in [
            "Remove Hotkey 2",
            "Remove Hotkey 3",
            "Hotkey 1: ctrl",
            "Hotkey 2: shift",
            "Hotkey 3: a",
        ] {
            let y = centre(label);
            assert!(
                (y - first).abs() < 1.0,
                "{label} stepped off the hotkey row: {y} vs {first}"
            );
        }
        let pair = harness
            .label_rect("Remove Hotkey 1")
            .expect("first key pair renders");
        let pair_centre = (pair[1] + pair[3]) / 2.0;
        let on_centre = |rect: [f32; 4], what: &str| {
            let centre = (rect[1] + rect[3]) / 2.0;
            assert!(
                (centre - pair_centre).abs() < 1.0,
                "{what} left the hotkey row centre: {rect:?} vs {pair:?}"
            );
        };
        on_centre(
            harness
                .label_rect("Record Hotkey")
                .expect("Record Hotkey renders"),
            "Record Hotkey",
        );
        let picker = harness
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::ComboBox, "Hotkey")
            .next()
            .expect("the add picker renders")
            .rect();
        on_centre(
            [picker.min.x, picker.min.y, picker.max.x, picker.max.y],
            "the add picker",
        );
    }

    /// A key is plain text in a pair only as wide as its name and
    /// its remove (`fields.md`).
    #[test]
    fn a_hotkeys_keys_are_text_as_wide_as_their_names() {
        use sqyre_domain::Key;

        let meta = sqyre_domain::MacroMeta {
            hotkey: vec![Key::Ctrl, Key::Shift, Key::A],
            ..Default::default()
        };
        let mut harness = Harness::with_size(FormApp::new(meta), [900.0, 500.0]);
        harness.run_steps(3);
        audit_shot(&mut harness, "hotkey-keys");
        let entries = harness
            .inner
            .query_all_by_role(egui::accesskit::Role::TextInput)
            .filter_map(|node| {
                use egui_kittest::kittest::NodeT as _;
                node.accesskit_node().label()
            })
            .filter(|label| label.starts_with("Hotkey"))
            .count();
        assert_eq!(entries, 0, "a key has no entry box");
        let gap = sqyre_theme::Theme::brand().space(sqyre_theme::Space::Sm);
        let widths = [("ctrl", 1), ("shift", 2), ("a", 3)].map(|(key, place)| {
            let rect = |label: String| {
                harness
                    .label_rect(&label)
                    .unwrap_or_else(|| panic!("{label} renders"))
            };
            let name = rect(format!("Hotkey {place}: {key}"));
            let remove = rect(format!("Remove Hotkey {place}"));
            assert!(
                (remove[0] - name[2] - gap).abs() < 1.0,
                "{key}'s remove stands right after it: {name:?} vs {remove:?}"
            );
            remove[2] - name[0]
        });
        assert!(
            widths[2] < widths[1],
            "a shorter key takes less room: {widths:?}"
        );
    }

    /// Every field kind's row controls share one vertical centre
    /// (`layout.md`): a trailing remove sits with its editor,
    /// and a keys field's pairs share that centre.
    #[test]
    fn every_field_kinds_row_controls_share_one_centre() {
        use sqyre_domain::{ActionKind, ActionType, ItemRef, Key, MacroMeta, WaitMode};

        let chord = vec![Key::Ctrl, Key::Shift, Key::A];
        let mut kinds = Vec::new();
        for ty in ActionType::ALL {
            let mut kind = ActionKind::blank(*ty);
            match &mut kind {
                ActionKind::ImageSearch(search) => {
                    search.targets = vec![
                        ItemRef::parse("Game~Alpha"),
                        ItemRef::parse("Game~Beta"),
                        ItemRef::parse("Game~Gamma"),
                    ];
                }
                ActionKind::Wait(wait) => {
                    wait.mode = WaitMode::ContinueKey;
                    wait.continue_key = chord.clone();
                }
                ActionKind::NavigateSelect(nav) => {
                    nav.chords.up = chord.clone();
                    nav.chords.down = chord.clone();
                    nav.chords.left = chord.clone();
                    nav.chords.right = chord.clone();
                    nav.chords.select = chord.clone();
                    nav.chords.back = chord.clone();
                }
                _ => {}
            }
            kinds.push(kind);
        }
        for kind in kinds {
            assert_row_controls_share_a_centre(FormApp::new(kind));
        }
        let meta = MacroMeta {
            hotkey: chord,
            ..Default::default()
        };
        assert_row_controls_share_a_centre(FormApp::new(meta));
    }

    fn share_a_centre(a: [f32; 4], b: [f32; 4]) -> bool {
        let a_centre = (a[1] + a[3]) / 2.0;
        let b_centre = (b[1] + b[3]) / 2.0;
        (a_centre - b_centre).abs() < 1.0
    }

    fn first_rect(
        harness: &Harness<FormApp<impl sqyre_domain::Visit + 'static>>,
        label: &str,
    ) -> Option<[f32; 4]> {
        harness.label_rects(label).into_iter().next()
    }

    /// What a remove removes: the editor named `label`, or the
    /// key's text, whose name goes on with the key.
    fn named_rect(
        harness: &Harness<FormApp<impl sqyre_domain::Visit + 'static>>,
        label: &str,
    ) -> Option<[f32; 4]> {
        first_rect(harness, label).or_else(|| {
            let keys = harness.rects_containing(&format!("{label}: "));
            keys.into_iter().next()
        })
    }

    fn assert_row_controls_share_a_centre<T: sqyre_domain::Visit + 'static>(app: FormApp<T>) {
        let mut harness = Harness::with_size(app, [1100.0, 900.0]);
        harness.run_steps(3);
        if harness.has_label("Advanced") {
            harness.click_label("Advanced");
            harness.run_steps(2);
        }
        use egui_kittest::kittest::NodeT as _;
        let removes: Vec<(String, [f32; 4])> = harness
            .inner
            .query_all_by_role(egui::accesskit::Role::Button)
            .filter_map(|node| {
                let label = node.accesskit_node().label()?.to_string();
                if !label.starts_with("Remove ") {
                    return None;
                }
                let r = node.rect();
                Some((label, [r.min.x, r.min.y, r.max.x, r.max.y]))
            })
            .collect();
        for (label, remove) in &removes {
            let editor = label
                .strip_prefix("Remove ")
                .expect("remove labels start with Remove");
            // A list row's remove has no editor of the same name;
            // a pair's remove sits beside the editor it names.
            let Some(field) = named_rect(&harness, editor) else {
                continue;
            };
            assert!(
                share_a_centre(*remove, field),
                "{label} left its editor's centre: {remove:?} vs {field:?}"
            );
        }
        let mut by_field: std::collections::BTreeMap<String, Vec<[f32; 4]>> =
            std::collections::BTreeMap::new();
        for (label, rect) in &removes {
            let editor = label.strip_prefix("Remove ").unwrap_or(label);
            if named_rect(&harness, editor).is_none() {
                continue;
            }
            let field = editor
                .rsplit_once(' ')
                .map(|(name, _)| name.to_string())
                .unwrap_or_else(|| editor.to_string());
            by_field.entry(field).or_default().push(*rect);
        }
        for (field, rects) in &by_field {
            if rects.len() < 2 {
                continue;
            }
            let icon = first_rect(&harness, field).expect("the field's icon");
            assert!(
                share_a_centre(icon, rects[0]),
                "{field}'s icon left its first pair: {icon:?} vs {rects:?}"
            );
            if field == "Items" {
                for pair in rects.windows(2) {
                    assert!(
                        pair[1][1] > pair[0][3] - 1.0,
                        "Items pairs did not stack: {rects:?}"
                    );
                }
                continue;
            }
            for pair in rects.windows(2) {
                let same_centre = share_a_centre(pair[0], pair[1]);
                let wrapped = pair[1][1] >= pair[0][3] - 1.0;
                assert!(
                    same_centre || wrapped,
                    "{field} pair stepped off the row: {rects:?}"
                );
            }
        }
    }
}
